use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::process::artifact_publisher::ArtifactPublisher;
use crate::process::resource_download::{self, DownloadOutcome};
use crate::public::constant::storage::get_data_path;

use super::boundaries::build_index;

const SOURCE: &str = "https://download.geofabrik.de/asia/china";
const MAX_ARCHIVE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const REGIONS: &[(&str, &str)] = &[
    ("anhui", "安徽"),
    ("beijing", "北京"),
    ("chongqing", "重庆"),
    ("fujian", "福建"),
    ("gansu", "甘肃"),
    ("guangdong", "广东（含港澳）"),
    ("guangxi", "广西"),
    ("guizhou", "贵州"),
    ("hainan", "海南"),
    ("hebei", "河北（含京津）"),
    ("heilongjiang", "黑龙江"),
    ("henan", "河南"),
    ("hubei", "湖北"),
    ("hunan", "湖南"),
    ("inner-mongolia", "内蒙古"),
    ("jiangsu", "江苏"),
    ("jiangxi", "江西"),
    ("jilin", "吉林"),
    ("liaoning", "辽宁"),
    ("ningxia", "宁夏"),
    ("qinghai", "青海"),
    ("shaanxi", "陕西"),
    ("shandong", "山东"),
    ("shanghai", "上海"),
    ("shanxi", "山西"),
    ("sichuan", "四川"),
    ("tianjin", "天津"),
    ("tibet", "西藏"),
    ("xinjiang", "新疆"),
    ("yunnan", "云南"),
    ("zhejiang", "浙江"),
    ("taiwan", "台湾"),
];

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ResourceState {
    Available,
    Queued,
    Downloading,
    Installing,
    Paused,
    Ready,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResourceStatus {
    pub id: &'static str,
    pub name: &'static str,
    pub state: ResourceState,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub cache_bytes: u64,
    pub error: Option<String>,
}

struct Transfer {
    status: ResourceStatus,
    cancel: CancellationToken,
}

static TRANSFERS: LazyLock<Mutex<HashMap<&'static str, Arc<Mutex<Transfer>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
static DOWNLOAD_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

fn resource_dir() -> PathBuf {
    get_data_path().join("resources").join("china-boundaries")
}

fn partial_path(directory: &Path, id: &str) -> PathBuf {
    directory.join(format!("{id}.part"))
}

fn archive_path(directory: &Path, id: &str) -> PathBuf {
    directory.join(format!("{id}.zip"))
}

fn install_error_path(directory: &Path, id: &str) -> PathBuf {
    directory.join(format!("{id}.install-error"))
}

fn index_path(directory: &Path, id: &str) -> PathBuf {
    directory.join(format!("{id}.v1.bin"))
}

pub fn installed_paths() -> Vec<PathBuf> {
    let directory = resource_dir();
    REGIONS
        .iter()
        .map(|(id, _)| index_path(&directory, id))
        .filter(|path| path.is_file())
        .collect()
}

fn disk_status(directory: &Path, id: &'static str, name: &'static str) -> ResourceStatus {
    let archive_size = std::fs::metadata(archive_path(directory, id))
        .ok()
        .map(|metadata| metadata.len());
    let downloaded_bytes = archive_size.unwrap_or_else(|| {
        std::fs::metadata(partial_path(directory, id)).map_or(0, |metadata| metadata.len())
    });
    let ready = index_path(directory, id).is_file();
    let error = if !ready && archive_size.is_some() {
        std::fs::read_to_string(install_error_path(directory, id)).ok()
    } else {
        None
    };
    let state = if ready {
        ResourceState::Ready
    } else if error.is_some() {
        ResourceState::Failed
    } else if downloaded_bytes > 0 {
        ResourceState::Paused
    } else {
        ResourceState::Available
    };
    ResourceStatus {
        id,
        name,
        state,
        downloaded_bytes,
        total_bytes: archive_size,
        cache_bytes: archive_size.unwrap_or(0),
        error,
    }
}

pub fn statuses() -> Vec<ResourceStatus> {
    let directory = resource_dir();
    let transfers = TRANSFERS.lock().unwrap();
    REGIONS
        .iter()
        .map(|&(id, name)| {
            transfers.get(id).map_or_else(
                || disk_status(&directory, id, name),
                |transfer| transfer.lock().unwrap().status.clone(),
            )
        })
        .collect()
}

pub fn has_region(id: &str) -> bool {
    REGIONS.iter().any(|(key, _)| *key == id)
}

pub fn start(id: &str, cache_only: bool) -> Result<ResourceStatus> {
    let &(id, name) = REGIONS
        .iter()
        .find(|(key, _)| *key == id)
        .context("资源不存在")?;
    let mut transfers = TRANSFERS.lock().unwrap();
    let mut status = disk_status(&resource_dir(), id, name);
    if let Some(existing) = transfers.get(id) {
        let existing = existing.lock().unwrap();
        ensure!(
            !matches!(
                existing.status.state,
                ResourceState::Queued | ResourceState::Downloading | ResourceState::Installing
            ),
            "资源任务已在运行"
        );
    }
    ensure!(status.state != ResourceState::Ready, "资源已安装");
    ensure!(!cache_only || status.cache_bytes > 0, "本地压缩包不存在");
    status.state = ResourceState::Queued;
    status.error = None;
    let transfer = Arc::new(Mutex::new(Transfer {
        status: status.clone(),
        cancel: CancellationToken::new(),
    }));
    transfers.insert(id, Arc::clone(&transfer));
    tokio::spawn(run(id, transfer, cache_only));
    Ok(status)
}

pub fn pause(id: &str) -> Result<ResourceStatus> {
    let transfers = TRANSFERS.lock().unwrap();
    let transfer = transfers
        .get(id)
        .context("资源当前没有下载任务")?
        .lock()
        .unwrap();
    ensure!(
        matches!(
            transfer.status.state,
            ResourceState::Queued | ResourceState::Downloading
        ),
        "资源当前无法暂停"
    );
    transfer.cancel.cancel();
    Ok(transfer.status.clone())
}

pub fn clear_cache(id: &str) -> Result<ResourceStatus> {
    let &(id, name) = REGIONS
        .iter()
        .find(|(key, _)| *key == id)
        .context("资源不存在")?;
    let mut transfers = TRANSFERS.lock().unwrap();
    if let Some(existing) = transfers.get(id) {
        let transfer = existing.lock().unwrap();
        ensure!(
            !matches!(
                transfer.status.state,
                ResourceState::Queued | ResourceState::Downloading | ResourceState::Installing
            ),
            "请等待资源任务结束后再清理缓存"
        );
    }
    let directory = resource_dir();
    match std::fs::remove_file(archive_path(&directory, id)) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    remove_install_error(&directory, id);
    transfers.remove(id);
    Ok(disk_status(&directory, id, name))
}

fn remove_install_error(directory: &Path, id: &str) {
    if let Err(error) = std::fs::remove_file(install_error_path(directory, id))
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("无法清理地点资源安装记录 {id}: {error}");
    }
}

async fn run(id: &'static str, transfer: Arc<Mutex<Transfer>>, cache_only: bool) {
    let directory = resource_dir();
    let cancel = transfer.lock().unwrap().cancel.clone();
    let result = run_transfer(&directory, id, &transfer, &cancel, cache_only).await;
    let mut transfer = transfer.lock().unwrap();
    match result {
        Ok(state) => {
            transfer.status.state = state;
            transfer.status.cache_bytes =
                disk_status(&directory, id, transfer.status.name).cache_bytes;
        }
        Err(error) => {
            log::warn!("地点资源 {id} 处理失败: {error:#}");
            let mut status = disk_status(&directory, id, transfer.status.name);
            status.state = ResourceState::Failed;
            status.error = Some(format!("{error:#}"));
            transfer.status = status;
        }
    }
}

async fn run_transfer(
    directory: &Path,
    id: &'static str,
    transfer: &Mutex<Transfer>,
    cancel: &CancellationToken,
    cache_only: bool,
) -> Result<ResourceState> {
    let _slot = tokio::select! {
        () = cancel.cancelled() => return Ok(ResourceState::Paused),
        slot = DOWNLOAD_SLOTS.acquire() => slot?,
    };
    let archive = archive_path(directory, id);
    if !archive.is_file() {
        ensure!(!cache_only, "本地压缩包不存在");
        let partial = partial_path(directory, id);
        transfer.lock().unwrap().status.state = ResourceState::Downloading;
        tokio::fs::create_dir_all(directory).await?;
        let base = if id == "taiwan" {
            "https://download.geofabrik.de/asia"
        } else {
            SOURCE
        };
        let outcome = resource_download::download(
            &resource_download::client()?,
            &format!("{base}/{id}/{id}-latest-free.shp.zip"),
            &partial,
            MAX_ARCHIVE_BYTES,
            cancel,
            |downloaded, total| {
                let mut transfer = transfer.lock().unwrap();
                transfer.status.downloaded_bytes = downloaded;
                transfer.status.total_bytes = total;
            },
        )
        .await?;
        if outcome == DownloadOutcome::Paused {
            return Ok(ResourceState::Paused);
        }
        // Publish the completed archive before installation. An install error or
        // process restart leaves the ZIP available for a local-only retry.
        tokio::fs::rename(&partial, &archive).await?;
        if let Err(error) = resource_download::discard_checkpoint(&partial).await {
            log::warn!("无法清理地点数据续传记录 {id}: {error}");
        }
    }
    {
        let mut transfer = transfer.lock().unwrap();
        if cancel.is_cancelled() {
            return Ok(ResourceState::Paused);
        }
        transfer.status.state = ResourceState::Installing;
        transfer.status.cache_bytes = std::fs::metadata(&archive)?.len();
        transfer.status.downloaded_bytes = transfer.status.cache_bytes;
        transfer.status.total_bytes = Some(transfer.status.cache_bytes);
    }
    let directory = directory.to_owned();
    tokio::task::spawn_blocking(move || install_archive(&directory, id)).await??;
    Ok(ResourceState::Ready)
}

fn install_archive(directory: &Path, id: &str) -> Result<()> {
    let result = publish_index(&archive_path(directory, id), index_path(directory, id))
        .context("已保留本地压缩包，可重试安装");
    if let Err(error) = &result {
        if let Err(write_error) =
            std::fs::write(install_error_path(directory, id), format!("{error:#}"))
        {
            log::warn!("无法保存地点资源安装记录 {id}: {write_error}");
        }
    } else {
        remove_install_error(directory, id);
    }
    result
}

fn publish_index(archive: &Path, destination: PathBuf) -> Result<()> {
    let token = format!("location-{}", uuid::Uuid::new_v4());
    let mut publisher = ArtifactPublisher::new(token);
    let staged = publisher.stage_path(&destination)?;
    publisher.replace(staged.clone(), destination);
    build_index(archive, &staged)?;
    publisher.publish(|| Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn failed_install_preserves_the_local_archive_for_offline_retry() {
        let root = tempfile::tempdir().unwrap();
        let archive = archive_path(root.path(), "guangdong");
        let bytes = b"not a ZIP";
        std::fs::write(&archive, bytes).unwrap();
        let cancel = CancellationToken::new();

        for _ in 0..2 {
            let transfer = Mutex::new(Transfer {
                status: ResourceStatus {
                    id: "guangdong",
                    name: "广东",
                    state: ResourceState::Queued,
                    downloaded_bytes: bytes.len() as u64,
                    total_bytes: Some(bytes.len() as u64),
                    cache_bytes: bytes.len() as u64,
                    error: None,
                },
                cancel: cancel.clone(),
            });
            let error = run_transfer(root.path(), "guangdong", &transfer, &cancel, true)
                .await
                .unwrap_err();
            assert!(format!("{error:#}").contains("无法打开行政边界压缩包"));
            assert_eq!(std::fs::read(&archive).unwrap(), bytes);
            assert!(!partial_path(root.path(), "guangdong").exists());
            assert!(!index_path(root.path(), "guangdong").exists());
            let status = disk_status(root.path(), "guangdong", "广东");
            assert_eq!(status.state, ResourceState::Failed);
            assert!(status.error.unwrap().contains("无法打开行政边界压缩包"));
        }
        std::fs::remove_file(&archive).unwrap();
        let status = disk_status(root.path(), "guangdong", "广东");
        let transfer = Mutex::new(Transfer {
            status,
            cancel: cancel.clone(),
        });
        let error = run_transfer(root.path(), "guangdong", &transfer, &cancel, true)
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), "本地压缩包不存在");
        assert!(!partial_path(root.path(), "guangdong").exists());
    }
}
