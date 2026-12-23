use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use reqwest::header::{
    ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_RANGE, ETAG, HeaderMap, IF_RANGE,
    LAST_MODIFIED, RANGE,
};
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use tokio::{fs, io::AsyncWriteExt};
use tokio_util::sync::CancellationToken;

#[derive(Debug, PartialEq, Eq)]
pub enum DownloadOutcome {
    Complete,
    Paused,
}

#[derive(Debug, Deserialize, Serialize)]
struct Checkpoint {
    url: String,
    resolved_url: String,
    validator: String,
    total: u64,
}

fn validator(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(ETAG)
        .and_then(|value| value.to_str().ok())
        .filter(|value| value.starts_with('"'))
        .or_else(|| headers.get(LAST_MODIFIED)?.to_str().ok())
}

fn content_range(headers: &HeaderMap) -> Option<(u64, u64, u64)> {
    let value = headers.get(CONTENT_RANGE)?.to_str().ok()?;
    let (range, total) = value.strip_prefix("bytes ")?.split_once('/')?;
    let (start, end) = range.split_once('-')?;
    Some((start.parse().ok()?, end.parse().ok()?, total.parse().ok()?))
}

/// Fetch to a partial file. Resume only with a matching representation validator
/// and a complete, consistent range response. The caller owns validation and installation.
pub async fn download(
    client: &Client,
    url: &str,
    partial: &Path,
    max_bytes: u64,
    cancel: &CancellationToken,
    report: impl Fn(u64, Option<u64>),
) -> Result<DownloadOutcome> {
    let metadata_path = partial.with_extension("checkpoint");
    let file_length = match fs::metadata(partial).await {
        Ok(metadata) => metadata.len(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => 0,
        Err(error) => return Err(error.into()),
    };
    let source = reqwest::Url::parse(url)?;
    let mut checkpoint = fs::read(&metadata_path)
        .await
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Checkpoint>(&bytes).ok())
        .filter(|saved| {
            saved.url == url
                && file_length > 0
                && file_length <= saved.total
                && saved.total <= max_bytes
                && reqwest::Url::parse(&saved.resolved_url)
                    .is_ok_and(|resolved| resolved.origin() == source.origin())
        });
    let mut offset = checkpoint.as_ref().map_or(0, |_| file_length);
    report(offset, checkpoint.as_ref().map(|saved| saved.total));
    let mut request = client
        .get(checkpoint.as_ref().map_or(url, |saved| &saved.resolved_url))
        .header(ACCEPT_ENCODING, "identity");
    if let Some(saved) = &checkpoint {
        // A complete transfer was interrupted before installation.
        if offset == saved.total {
            return Ok(DownloadOutcome::Complete);
        }
        request = request
            .header(RANGE, format!("bytes={offset}-"))
            .header(IF_RANGE, &saved.validator);
    }
    let mut response = tokio::select! {
        () = cancel.cancelled() => return Ok(DownloadOutcome::Paused),
        response = request.send() => response?,
    };
    if checkpoint.is_some()
        && matches!(
            response.status(),
            StatusCode::NOT_FOUND | StatusCode::GONE | StatusCode::RANGE_NOT_SATISFIABLE
        )
    {
        checkpoint = None;
        offset = 0;
        response = tokio::select! {
            () = cancel.cancelled() => return Ok(DownloadOutcome::Paused),
            response = client.get(source).header(ACCEPT_ENCODING, "identity").send() => response?,
        };
    }
    let mut response = response.error_for_status()?;
    let headers = response.headers();
    ensure!(
        headers
            .get(CONTENT_ENCODING)
            .is_none_or(|value| value == "identity"),
        "下载源返回了不支持的内容编码"
    );
    let length = headers
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
    let (mut written, total) = match response.status() {
        StatusCode::PARTIAL_CONTENT => {
            let saved = checkpoint
                .as_ref()
                .context("未请求分段，下载源却返回了部分内容")?;
            let (start, end, total) =
                content_range(headers).context("下载源返回了无效的 Content-Range")?;
            ensure!(
                start == offset
                    && start <= end
                    && end.checked_add(1) == Some(total)
                    && total == saved.total
                    && length.is_none_or(|length| length == total - start)
                    && validator(headers) == Some(&saved.validator),
                "续传数据与已保存的文件不匹配"
            );
            (offset, Some(total))
        }
        StatusCode::OK => (0, length),
        status => anyhow::bail!("下载源返回了意外状态 {status}"),
    };
    ensure!(
        total.is_none_or(|n| n > 0 && n <= max_bytes),
        "资源大小超出允许范围"
    );
    let mut file = if written > 0 {
        fs::OpenOptions::new().append(true).open(partial).await?
    } else {
        // Truncate first so an interrupted checkpoint write cannot attach new metadata to old bytes.
        let file = fs::File::create(partial).await?;
        match (validator(headers), total) {
            (Some(validator), Some(total)) => {
                fs::write(
                    &metadata_path,
                    serde_json::to_vec(&Checkpoint {
                        url: url.to_owned(),
                        resolved_url: response.url().to_string(),
                        validator: validator.to_owned(),
                        total,
                    })?,
                )
                .await?;
            }
            _ => discard_checkpoint(partial).await?,
        }
        file
    };
    report(written, total);
    loop {
        let chunk = tokio::select! {
            () = cancel.cancelled() => {
                file.sync_data().await?;
                return Ok(DownloadOutcome::Paused);
            }
            chunk = response.chunk() => chunk?,
        };
        let Some(chunk) = chunk else { break };
        let next = written + chunk.len() as u64;
        ensure!(next <= total.unwrap_or(max_bytes), "下载内容超过预期大小");
        file.write_all(&chunk).await?;
        written = next;
        report(written, total);
    }
    ensure!(
        written > 0 && total.is_none_or(|expected| expected == written),
        "下载内容不完整"
    );
    file.sync_data().await?;
    Ok(DownloadOutcome::Complete)
}

pub async fn discard_checkpoint(partial: &Path) -> Result<()> {
    match fs::remove_file(partial.with_extension("checkpoint")).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub fn client() -> Result<Client> {
    Ok(Client::builder()
        .user_agent(concat!("Urocissa/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(45))
        .timeout(Duration::from_hours(2))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() > 5 {
                return attempt.error("too many download redirects");
            }
            if attempt
                .previous()
                .first()
                .is_some_and(|source| source.origin() == attempt.url().origin())
            {
                attempt.follow()
            } else {
                attempt.error("download redirected to a different origin")
            }
        }))
        .build()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncBufReadExt, BufReader},
        net::{TcpListener, TcpStream},
    };

    async fn read_request(socket: &mut TcpStream) -> String {
        let mut reader = BufReader::new(socket);
        let mut headers = String::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                return headers;
            }
            headers.push_str(&line.to_ascii_lowercase());
        }
    }

    #[tokio::test]
    async fn follows_source_redirect_and_resumes_the_same_remote_version() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/latest", listener.local_addr().unwrap());
            let partial_dir = tempfile::tempdir().unwrap();
            let partial = partial_dir.path().join("data.part");
            let writer = CancellationToken::new();
            let first_cancel = writer.clone();
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                assert!(read_request(&mut socket).await.starts_with("get /latest "));
                socket.write_all(b"HTTP/1.1 307 Temporary Redirect\r\nLocation: /dated\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
                drop(socket);

                let (mut socket, _) = listener.accept().await.unwrap();
                assert!(read_request(&mut socket).await.starts_with("get /dated "));
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nETag: \"first\"\r\nConnection: close\r\n\r\nabc").await.unwrap();
                first_cancel.cancelled().await;

                let (mut socket, _) = listener.accept().await.unwrap();
                let headers = read_request(&mut socket).await;
                assert!(headers.starts_with("get /dated "));
                assert!(headers.contains("range: bytes=3-\r\n"));
                assert!(headers.contains("if-range: \"first\"\r\n"));
                socket.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 3-5/6\r\nContent-Length: 3\r\nETag: \"first\"\r\nConnection: close\r\n\r\ndef").await.unwrap();
            });
            assert_eq!(
                download(&client().unwrap(), &url, &partial, 100, &writer, |bytes, _| {
                    if bytes == 3 { writer.cancel(); }
                }).await.unwrap(),
                DownloadOutcome::Paused
            );
            assert_eq!(fs::read(&partial).await.unwrap(), b"abc");
            let resumed = download(&client().unwrap(), &url, &partial, 100, &CancellationToken::new(), |_, _| {})
                .await.unwrap();
            assert_eq!(resumed, DownloadOutcome::Complete);
            assert_eq!(fs::read(&partial).await.unwrap(), b"abcdef");
            server.await.unwrap();
        }).await.unwrap();
    }

    #[tokio::test]
    async fn full_response_replaces_partial_when_remote_representation_changes() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/file", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                assert!(read_request(&mut socket).await.contains("if-range: \"old\"\r\n"));
                socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nETag: \"new\"\r\nConnection: close\r\n\r\nnew!").await.unwrap();
            });
            let temp = tempfile::tempdir().unwrap();
            let partial = temp.path().join("data.part");
            fs::write(&partial, b"old").await.unwrap();
            let checkpoint = Checkpoint {
                url: url.clone(), resolved_url: url.clone(), validator: "\"old\"".to_owned(), total: 6,
            };
            fs::write(partial.with_extension("checkpoint"), serde_json::to_vec(&checkpoint).unwrap()).await.unwrap();
            assert_eq!(
                download(&client().unwrap(), &url, &partial, 100, &CancellationToken::new(), |_, _| {})
                    .await.unwrap(),
                DownloadOutcome::Complete
            );
            assert_eq!(fs::read(partial).await.unwrap(), b"new!");
            server.await.unwrap();
        }).await.unwrap();
    }
}
