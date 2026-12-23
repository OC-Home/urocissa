use super::{AppError, AppResult, ErrorKind};
use crate::{
    public::{constant::storage::get_data_path, error::ResultExt},
    storage::accounts::Identity,
};
use rocket::{
    Data, Request, Route, State,
    data::ToByteUnit,
    fs::NamedFile,
    http::{ContentType, Status},
    listener::{Endpoint, tcp::TcpListener},
    request::{FromRequest, Outcome},
    response::{self, Responder, status},
    serde::json::Json,
};
use serde::{Deserialize, Serialize};
use std::{
    io::{ErrorKind as IoErrorKind, Read},
    net::Ipv4Addr,
    path::{Path, PathBuf},
    sync::Arc,
};
use tokio::{fs, io::AsyncWriteExt, sync::Mutex};
use uuid::Uuid;

const MAX_APK_BYTES: u64 = 512 * 1024 * 1024;
const LOCAL_PORT: u16 = 5674;
const LOCAL_PORT_ENV: &str = "UROCISSA_LOCAL_APK_UPLOAD_PORT";
const APK: &str = "package.apk";
const METADATA: &str = "release.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Release {
    version_code: u32,
    version_name: String,
    notes: String,
    size: u64,
    created_at: i64,
    published_at: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Update {
    notes: String,
    published: bool,
}

pub(super) struct AndroidReleases {
    root: PathBuf,
    changes: Mutex<()>,
    upload: Mutex<()>,
    initialized: tokio::sync::OnceCell<()>,
}

impl AndroidReleases {
    fn new(root: PathBuf) -> Self {
        Self {
            root,
            changes: Mutex::new(()),
            upload: Mutex::new(()),
            initialized: tokio::sync::OnceCell::new(),
        }
    }

    pub(super) fn for_data_root(root: &Path) -> Self {
        Self::new(root.join("android-releases"))
    }

    async fn prepare(&self) -> AppResult<()> {
        self.initialized
            .get_or_try_init(|| async {
                fs::create_dir_all(&self.root)
                    .await
                    .or_raise(storage_error)?;
                let mut entries = fs::read_dir(&self.root).await.or_raise(storage_error)?;
                while let Some(entry) = entries.next_entry().await.or_raise(storage_error)? {
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    let state = name
                        .strip_prefix(".upload-")
                        .or_else(|| name.strip_prefix(".deleted-"));
                    if state.is_some_and(|id| Uuid::parse_str(id).is_ok()) {
                        fs::remove_dir_all(entry.path())
                            .await
                            .or_raise(storage_error)?;
                    }
                }
                Ok::<(), AppError>(())
            })
            .await?;
        Ok(())
    }

    fn directory(&self, code: u32) -> PathBuf {
        self.root.join(code.to_string())
    }

    async fn release(&self, code: u32) -> AppResult<Release> {
        let bytes = fs::read(self.directory(code).join(METADATA))
            .await
            .map_err(|error| {
                if error.kind() == IoErrorKind::NotFound {
                    not_found()
                } else {
                    AppError::from_err(ErrorKind::IO, error.into())
                        .context("Could not read APK release")
                }
            })?;
        serde_json::from_slice(&bytes).or_raise(storage_error)
    }

    async fn list(&self) -> AppResult<Vec<Release>> {
        let mut directories = match fs::read_dir(&self.root).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == IoErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(AppError::from_err(ErrorKind::IO, error.into())),
        };
        let mut releases = Vec::new();
        while let Some(entry) = directories.next_entry().await.or_raise(storage_error)? {
            if let Some(code) = entry.file_name().to_str().and_then(version_code) {
                releases.push(self.release(code).await?);
            }
        }
        releases.sort_unstable_by_key(|release| std::cmp::Reverse(release.version_code));
        Ok(releases)
    }
}

impl Default for AndroidReleases {
    fn default() -> Self {
        Self::for_data_root(get_data_path())
    }
}

fn version_code(value: &str) -> Option<u32> {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value
        .parse()
        .ok()
        .filter(|&code| code > 0 && i32::try_from(code).is_ok())
}

pub(super) fn is_public_path(path: &str) -> bool {
    let path = path.trim_end_matches('/');
    matches!(path, "/android" | "/api/android/releases")
        || path
            .strip_prefix("/android/")
            .and_then(version_code)
            .is_some()
        || path
            .strip_prefix("/api/android/releases/")
            .and_then(|part| part.strip_suffix("/apk"))
            .is_some_and(|version| version == "latest" || version_code(version).is_some())
}

fn storage_error() -> (ErrorKind, &'static str) {
    (ErrorKind::IO, "Could not store Android APK release")
}

fn not_found() -> AppError {
    AppError::new(ErrorKind::NotFound, "APK version not found")
}

struct StagingDirectory(PathBuf);

impl Drop for StagingDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn write_release(path: &Path, release: &Release) -> AppResult<()> {
    let private = path.join(format!(".metadata-{}", Uuid::new_v4()));
    let write = async {
        let bytes = serde_json::to_vec(release).or_raise(storage_error)?;
        let mut file = fs::File::create(&private).await.or_raise(storage_error)?;
        file.write_all(&bytes).await.or_raise(storage_error)?;
        file.sync_all().await.or_raise(storage_error)?;
        drop(file);
        fs::rename(&private, path.join(METADATA))
            .await
            .or_raise(storage_error)
    };
    let result = write.await;
    if result.is_err() {
        let _ = fs::remove_file(private).await;
    }
    result
}

fn validate_apk(file: &Path) -> AppResult<()> {
    let file = std::fs::File::open(file).or_raise(storage_error)?;
    let valid = (|| {
        let mut archive = zip::ZipArchive::new(file).ok()?;
        let mut manifest = archive.by_name("AndroidManifest.xml").ok()?;
        let mut header = [0; 8];
        manifest.read_exact(&mut header).ok()?;
        let size = u32::from_le_bytes(header[4..8].try_into().ok()?);
        Some(
            manifest.is_file() && header[..4] == [3, 0, 8, 0] && u64::from(size) == manifest.size(),
        )
    })()
    .unwrap_or(false);
    if !valid {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "The uploaded file is not an Android APK",
        ));
    }
    Ok(())
}

#[get("/api/android/releases")]
async fn public_list(store: &State<Arc<AndroidReleases>>) -> AppResult<Json<Vec<Release>>> {
    let _guard = store.changes.lock().await;
    let mut releases = store.list().await?;
    releases.retain(|release| release.published_at.is_some());
    Ok(Json(releases))
}

#[get("/api/admin/android/releases")]
async fn admin_list(
    _actor: Identity,
    store: &State<Arc<AndroidReleases>>,
) -> AppResult<Json<Vec<Release>>> {
    let _guard = store.changes.lock().await;
    store.list().await.map(Json)
}

#[derive(Serialize)]
struct UploadConflict {
    message: &'static str,
}

#[derive(Responder)]
enum UploadReply {
    Created(status::Custom<Json<Release>>),
    Conflict(status::Custom<Json<UploadConflict>>),
}

impl UploadReply {
    fn conflict(message: &'static str) -> Self {
        Self::Conflict(status::Custom(
            Status::Conflict,
            Json(UploadConflict { message }),
        ))
    }
}

#[post("/api/admin/android/releases?<code>&<name>", data = "<data>")]
async fn upload(
    _actor: Identity,
    store: &State<Arc<AndroidReleases>>,
    code: &str,
    name: &str,
    data: Data<'_>,
) -> AppResult<UploadReply> {
    store_upload(store, code, name, data).await
}

struct LoopbackUpload;

#[rocket::async_trait]
impl<'r> FromRequest<'r> for LoopbackUpload {
    type Error = ();

    async fn from_request(request: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        let local_peer = request
            .remote()
            .and_then(Endpoint::tcp)
            .is_some_and(|address| address.ip().is_loopback());
        let local_host = request.host().is_some_and(|host| {
            matches!(host.domain().as_str(), "localhost" | "127.0.0.1" | "[::1]")
        });
        let forwarded_or_browser = [
            "Origin",
            "Sec-Fetch-Site",
            "Forwarded",
            "X-Forwarded-For",
            "X-Forwarded-Host",
            "X-Forwarded-Proto",
            "X-Real-IP",
            "Via",
        ]
        .iter()
        .any(|header| request.headers().contains(header));

        if local_peer && local_host && !forwarded_or_browser {
            Outcome::Success(Self)
        } else {
            Outcome::Error((Status::Forbidden, ()))
        }
    }
}

#[post(
    "/api/android/releases?<code>&<name>",
    format = "application/vnd.android.package-archive",
    data = "<data>"
)]
async fn upload_loopback(
    _source: LoopbackUpload,
    store: &State<Arc<AndroidReleases>>,
    code: &str,
    name: &str,
    data: Data<'_>,
) -> AppResult<UploadReply> {
    store_upload(store, code, name, data).await
}

async fn store_upload(
    store: &AndroidReleases,
    code: &str,
    name: &str,
    data: Data<'_>,
) -> AppResult<UploadReply> {
    let code = version_code(code).ok_or_else(|| {
        AppError::new(
            ErrorKind::InvalidInput,
            "Version code must be a positive integer",
        )
    })?;
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Version name must contain 1 to 80 characters",
        ));
    }

    let Ok(_upload) = store.upload.try_lock() else {
        return Ok(UploadReply::conflict("Another APK is being uploaded"));
    };
    store.prepare().await?;
    let destination = store.directory(code);
    if fs::try_exists(&destination).await.or_raise(storage_error)? {
        return Ok(UploadReply::conflict("This version code already exists"));
    }

    let temp = StagingDirectory(store.root.join(format!(".upload-{}", Uuid::new_v4())));
    fs::create_dir(&temp.0).await.or_raise(storage_error)?;
    let apk = temp.0.join(APK);
    let mut file = fs::File::create(&apk).await.or_raise(storage_error)?;
    let mut body = data.open((MAX_APK_BYTES + 1).bytes());
    let size = tokio::io::copy(&mut body, &mut file)
        .await
        .or_raise(storage_error)?;
    if size == 0 || size > MAX_APK_BYTES {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "APK files must be between 1 byte and 512 MiB",
        ));
    }
    file.sync_all().await.or_raise(storage_error)?;
    drop(file);
    tokio::task::spawn_blocking(move || validate_apk(&apk))
        .await
        .or_raise(storage_error)??;

    let release = Release {
        version_code: code,
        version_name: name.to_owned(),
        notes: String::new(),
        size,
        created_at: chrono::Utc::now().timestamp_millis(),
        published_at: None,
    };
    write_release(&temp.0, &release).await?;
    let _guard = store.changes.lock().await;
    fs::rename(&temp.0, destination)
        .await
        .or_raise(storage_error)?;
    Ok(UploadReply::Created(status::Custom(
        Status::Created,
        Json(release),
    )))
}

#[put(
    "/api/admin/android/releases/<code>",
    format = "json",
    data = "<update>"
)]
async fn change(
    _actor: Identity,
    store: &State<Arc<AndroidReleases>>,
    code: u32,
    update: Json<Update>,
) -> AppResult<Json<Release>> {
    let notes = update.notes.trim();
    if notes.chars().count() > 4000 {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Release notes must contain at most 4000 characters",
        ));
    }
    let _guard = store.changes.lock().await;
    let mut release = store.release(code).await?;
    release.notes = notes.to_owned();
    release.published_at = update.published.then(|| {
        release
            .published_at
            .unwrap_or_else(|| chrono::Utc::now().timestamp_millis())
    });
    write_release(&store.directory(code), &release).await?;
    Ok(Json(release))
}

#[delete("/api/admin/android/releases/<code>")]
async fn remove(
    _actor: Identity,
    store: &State<Arc<AndroidReleases>>,
    code: u32,
) -> AppResult<Status> {
    store.prepare().await?;
    let deleted = {
        let _guard = store.changes.lock().await;
        store.release(code).await?;
        let deleted = store.root.join(format!(".deleted-{}", Uuid::new_v4()));
        fs::rename(store.directory(code), &deleted)
            .await
            .or_raise(storage_error)?;
        deleted
    };
    if let Err(error) = fs::remove_dir_all(&deleted).await {
        log::warn!(
            "APK release {code} was removed from the catalog but its files need cleanup: {error}"
        );
    }
    Ok(Status::NoContent)
}

struct Download(NamedFile, u32);

impl<'r> Responder<'r, 'static> for Download {
    fn respond_to(self, request: &'r Request<'_>) -> response::Result<'static> {
        let mut response = self.0.respond_to(request)?;
        response.set_header(ContentType::new(
            "application",
            "vnd.android.package-archive",
        ));
        response.set_raw_header(
            "Content-Disposition",
            format!("attachment; filename=\"Urocissa-Android-{}.apk\"", self.1),
        );
        Ok(response)
    }
}

#[get("/api/android/releases/<version>/apk")]
async fn apk(store: &State<Arc<AndroidReleases>>, version: &str) -> AppResult<Download> {
    let _guard = store.changes.lock().await;
    let release = if version == "latest" {
        store
            .list()
            .await?
            .into_iter()
            .find(|release| release.published_at.is_some())
            .ok_or_else(not_found)?
    } else {
        store
            .release(version_code(version).ok_or_else(not_found)?)
            .await?
    };
    if release.published_at.is_none() {
        return Err(not_found());
    }
    NamedFile::open(store.directory(release.version_code).join(APK))
        .await
        .map(|file| Download(file, release.version_code))
        .or_raise(storage_error)
}

pub(super) fn routes() -> Vec<Route> {
    routes![public_list, admin_list, upload, change, remove, apk]
}

fn loopback_router(store: Arc<AndroidReleases>) -> rocket::Rocket<rocket::Build> {
    rocket::custom(rocket::Config::default())
        .manage(store)
        .mount("/", routes![upload_loopback])
}

pub(super) fn loopback_listener() -> rocket::fairing::AdHoc {
    rocket::fairing::AdHoc::on_liftoff("Local APK uploads", |app| {
        Box::pin(async move {
            let port = match std::env::var(LOCAL_PORT_ENV) {
                Ok(port) => match port.parse::<u16>() {
                    Ok(port) => port,
                    Err(_) => {
                        log::warn!("Local APK upload port must be a number from 0 to 65535");
                        return;
                    }
                },
                Err(_) => LOCAL_PORT,
            };
            if port == 0 {
                return;
            }
            let Some(store) = app.state::<Arc<AndroidReleases>>().cloned() else {
                return;
            };
            let main_shutdown = app.shutdown();

            tokio::spawn(async move {
                let listener = match TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await {
                    Ok(listener) => listener,
                    Err(error) => {
                        log::warn!(
                            "Local APK uploads could not listen on 127.0.0.1:{port}: {error}"
                        );
                        return;
                    }
                };
                let local = match loopback_router(store).ignite().await {
                    Ok(local) => local,
                    Err(error) => {
                        log::warn!("Could not initialize the local APK upload listener: {error}");
                        return;
                    }
                };
                let local_shutdown = local.shutdown();
                let launch = local.launch_on(listener);
                tokio::pin!(launch);
                let result = tokio::select! {
                    result = &mut launch => result,
                    () = main_shutdown => {
                        local_shutdown.notify();
                        launch.await
                    }
                };
                if let Err(error) = result {
                    log::warn!("Local APK upload listener stopped: {error}");
                }
            });
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{router::fairing::session, storage::accounts::Accounts};
    use rocket::{
        http::{Cookie, Header, uri::Host},
        local::asynchronous::Client,
    };
    use std::io::{Cursor, Write};

    fn fixture_apk() -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file(
            "AndroidManifest.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.write_all(&[3, 0, 8, 0, 8, 0, 0, 0]).unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[rocket::async_test]
    async fn unauthenticated_uploads_are_confined_to_the_loopback_listener() {
        let directory = tempfile::tempdir().unwrap();
        let store = Arc::new(AndroidReleases::for_data_root(directory.path()));
        let client = Client::untracked(loopback_router(store.clone()))
            .await
            .unwrap();
        let content_type = ContentType::new("application", "vnd.android.package-archive");
        let file = fixture_apk();
        let path = "/api/android/releases?code=41&name=4.1";
        let upload = |remote: &'static str, host: &'static str| {
            let mut request = client.post(path).remote(remote);
            request.set_host(Host::parse(host).unwrap());
            request.header(content_type.clone()).body(&file)
        };
        assert_eq!(
            upload("192.0.2.20:1234", "localhost")
                .dispatch()
                .await
                .status(),
            Status::Forbidden
        );
        assert_eq!(
            upload("127.0.0.1:1234", "gallery.test")
                .dispatch()
                .await
                .status(),
            Status::Forbidden
        );
        assert_eq!(
            upload("127.0.0.1:1234", "localhost")
                .header(Header::new("X-Forwarded-For", "192.0.2.20"))
                .dispatch()
                .await
                .status(),
            Status::Forbidden
        );
        assert_eq!(
            upload("127.0.0.1:1234", "localhost")
                .header(Header::new("Origin", "https://gallery.test"))
                .dispatch()
                .await
                .status(),
            Status::Forbidden
        );
        assert_eq!(
            upload("127.0.0.1:1234", "localhost")
                .dispatch()
                .await
                .status(),
            Status::Created
        );
        let release = store.release(41).await.unwrap();
        assert_eq!(release.published_at, None);
        assert_eq!(release.size, file.len() as u64);
        assert_eq!(
            client
                .get("/api/android/releases")
                .dispatch()
                .await
                .status(),
            Status::NotFound
        );
    }

    #[rocket::async_test]
    async fn guests_download_only_published_apks_and_managers_can_update_versions() {
        let directory = tempfile::tempdir().unwrap();
        let accounts = Accounts::open(directory.path(), Some("test fixture password")).unwrap();
        let session_time = chrono::Utc::now().timestamp();
        let token = accounts
            .login("admin", "test fixture password", session_time)
            .unwrap();
        let csrf = accounts
            .identify(&token, session_time)
            .unwrap()
            .unwrap()
            .csrf;
        let client = Client::untracked(
            rocket::build()
                .manage(accounts)
                .manage(Arc::new(AndroidReleases::for_data_root(directory.path())))
                .attach(session::gate())
                .mount("/", routes())
                .mount(
                    "/",
                    routes![
                        crate::router::get::get_page::unauthorized,
                        session::forbidden
                    ],
                ),
        )
        .await
        .unwrap();
        let file = fixture_apk();
        let path = "/api/admin/android/releases?code=12&name=1.2";
        let latest = "/api/android/releases/latest/apk";
        let specific = "/api/android/releases/12/apk";
        let write = |method: rocket::http::Method, path: &str| {
            let mut request = client.req(method, path.to_owned());
            request.set_host(Host::parse("gallery.test").unwrap());
            request
                .cookie(Cookie::new(session::COOKIE, token.clone()))
                .header(Header::new("Origin", "https://gallery.test"))
                .header(Header::new("X-CSRF-Token", csrf.clone()))
        };

        assert_eq!(
            client.get(latest).dispatch().await.status(),
            Status::NotFound
        );
        assert_eq!(
            client
                .get("/api/admin/android/releases")
                .dispatch()
                .await
                .status(),
            Status::Unauthorized
        );
        assert_eq!(
            client.post(path).body(&file).dispatch().await.status(),
            Status::Unauthorized
        );
        assert_eq!(
            write(rocket::http::Method::Post, path)
                .body("not an apk")
                .dispatch()
                .await
                .status(),
            Status::BadRequest
        );
        assert_eq!(
            write(rocket::http::Method::Post, path)
                .body(&file)
                .dispatch()
                .await
                .status(),
            Status::Created
        );
        assert_eq!(
            write(rocket::http::Method::Post, path)
                .body(&file)
                .dispatch()
                .await
                .status(),
            Status::Conflict
        );
        assert_eq!(
            client.get(specific).dispatch().await.status(),
            Status::NotFound
        );
        assert_eq!(
            client
                .get("/api/android/releases")
                .dispatch()
                .await
                .into_json::<Vec<Release>>()
                .await
                .unwrap()
                .len(),
            0
        );

        let publish = |code: u32, published: bool| {
            write(
                rocket::http::Method::Put,
                &format!("/api/admin/android/releases/{code}"),
            )
            .json(&serde_json::json!({"published": published, "notes": "版本说明"}))
        };
        assert_eq!(
            client
                .put("/api/admin/android/releases/12")
                .dispatch()
                .await
                .status(),
            Status::Unauthorized
        );
        assert_eq!(publish(12, true).dispatch().await.status(), Status::Ok);
        assert_eq!(
            write(
                rocket::http::Method::Post,
                "/api/admin/android/releases?code=7&name=0.7"
            )
            .body(&file)
            .dispatch()
            .await
            .status(),
            Status::Created
        );
        assert_eq!(publish(7, true).dispatch().await.status(), Status::Ok);
        let listed = client
            .get("/api/android/releases")
            .dispatch()
            .await
            .into_json::<Vec<Release>>()
            .await
            .unwrap();
        assert_eq!(
            listed
                .iter()
                .map(|release| release.version_code)
                .collect::<Vec<_>>(),
            vec![12, 7]
        );
        let download = client.get(latest).dispatch().await;
        assert_eq!(download.status(), Status::Ok);
        assert_eq!(
            download.headers().get_one("Content-Disposition"),
            Some("attachment; filename=\"Urocissa-Android-12.apk\"")
        );
        assert_eq!(download.into_bytes().await.unwrap(), file);
        assert_eq!(client.head(specific).dispatch().await.status(), Status::Ok);
        assert_eq!(publish(12, false).dispatch().await.status(), Status::Ok);
        assert_eq!(
            client.get(specific).dispatch().await.status(),
            Status::NotFound
        );
        assert_eq!(
            client
                .get(latest)
                .dispatch()
                .await
                .headers()
                .get_one("Content-Disposition"),
            Some("attachment; filename=\"Urocissa-Android-7.apk\"")
        );
        assert_eq!(
            write(
                rocket::http::Method::Delete,
                "/api/admin/android/releases/7"
            )
            .dispatch()
            .await
            .status(),
            Status::NoContent
        );
        assert_eq!(
            client.get(latest).dispatch().await.status(),
            Status::NotFound
        );
    }
}
