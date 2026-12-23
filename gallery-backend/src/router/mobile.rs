use super::{
    AppError, AppResult, ErrorKind, GuardResult,
    fairing::guard_read_only_mode::GuardReadOnlyMode,
    uploads::{UploadSlots, db_call},
};
use crate::{
    process::{artifact_publisher::ArtifactPublisher, media_publish::publish_media_mutation},
    public::{
        constant::{VALID_IMAGE_EXTENSIONS, VALID_VIDEO_EXTENSIONS, storage::get_data_path},
        db::tree::TREE,
        error::ResultExt,
    },
    router::post::post_upload::presigned_metadata,
    storage::accounts::{
        Accounts, Identity,
        uploads::{NewUploadTask, ResumeUpload, UploadFile},
    },
    workflow::{ImportOutcome, SyncBlock, publish, read_hash, sync_blocks},
};
use rocket::{
    Data, Request, Route, State,
    data::ToByteUnit,
    http::Status,
    request::{FromRequest, Outcome},
    response::status,
    serde::json::Json,
};
use serde::{Deserialize, Serialize};
use std::{
    io::SeekFrom,
    path::{Path, PathBuf},
};
use tokio::{
    fs,
    io::{AsyncSeekExt, AsyncWriteExt},
};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const CHUNK_LIMIT: u64 = 8 * 1024 * 1024;
const MAX_FILE: u64 = 10 * 1024 * 1024 * 1024;
const STAGING_TTL: i64 = 7 * 86400;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Capabilities {
    resumable_upload: bool,
    ranged_original: bool,
    device_sessions: bool,
    deletion_filter: bool,
    chunk_limit: u64,
}

#[get("/mobile/capabilities")]
fn capabilities(_actor: Identity) -> Json<Capabilities> {
    Json(Capabilities {
        resumable_upload: true,
        ranged_original: true,
        device_sessions: true,
        deletion_filter: true,
        chunk_limit: CHUNK_LIMIT,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct InitUpload {
    id: Uuid,
    name: String,
    size: u64,
    last_modified: u64,
    source_revision: String,
    #[serde(default)]
    album_ids: Vec<String>,
}

pub(super) fn content_hash(value: &str) -> AppResult<arrayvec::ArrayString<64>> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Invalid media content ID",
        ));
    }
    arrayvec::ArrayString::from(value)
        .map_err(|_| AppError::new(ErrorKind::InvalidInput, "Invalid media content ID"))
}

struct UploadContentId(Option<String>);

#[rocket::async_trait]
impl<'r> FromRequest<'r> for UploadContentId {
    type Error = ();

    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        Outcome::Success(Self(
            req.headers()
                .get_one("X-Urocissa-Content-Id")
                .map(str::to_owned),
        ))
    }
}

fn prepare_existing(
    hash: arrayvec::ArrayString<64>,
    size: u64,
    albums: std::collections::HashSet<arrayvec::ArrayString<64>>,
) -> AppResult<Option<Result<(), SyncBlock>>> {
    let status = || {
        sync_blocks(&[hash.as_str()])
            .map(|items| items[0])
            .or_raise(io_error)
    };
    if let Some(reason) = status()? {
        return Ok(Some(Err(reason)));
    }
    let (slot, linked) = {
        let state = TREE
            .state
            .read()
            .map_err(|_| AppError::new(ErrorKind::Internal, "tree state lock poisoned"))?;
        if albums.iter().any(|id| {
            !state.albums.contains_key(id)
                || state
                    .find(id.as_str())
                    .is_some_and(|slot| state.query.trashed.contains(slot.index()))
        }) {
            return Err(AppError::new(
                ErrorKind::InvalidInput,
                "A target album no longer exists or is in the trash",
            ));
        }
        let Some(slot) = state.find(hash.as_str()) else {
            return Ok(None);
        };
        if !state.get(slot).is_some_and(|record| {
            record.object_type != crate::public::structure::object::ObjectType::Album
                && record.size == size
        }) {
            return Ok(None);
        }
        let linked = albums.iter().all(|id| {
            state
                .query
                .albums
                .get(id)
                .is_some_and(|members| members.contains(slot.index()))
        });
        (slot, linked)
    };
    if !linked {
        let publisher = ArtifactPublisher::new(format!("sync-albums-{}", Uuid::new_v4()));
        if let Err(error) = publish_media_mutation(slot, hash, publisher, move |latest| {
            anyhow::ensure!(!latest.is_trashed(), "media was moved to trash");
            anyhow::ensure!(
                TREE.store.blocked_media([hash.as_str()])?.is_empty(),
                "media has a deletion record"
            );
            latest
                .albums_mut()
                .ok_or_else(|| anyhow::anyhow!("target is not media"))?
                .extend(albums);
            Ok(())
        }) {
            if let Some(reason) = status()? {
                return Ok(Some(Err(reason)));
            }
            return Err(AppError::from_err(ErrorKind::Internal, error));
        }
    }
    Ok(Some(Ok(())))
}

fn extension(name: &str) -> AppResult<String> {
    let extension = Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !VALID_IMAGE_EXTENSIONS.contains(&extension.as_str())
        && !VALID_VIDEO_EXTENSIONS.contains(&extension.as_str())
    {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Unsupported media extension",
        ));
    }
    Ok(extension)
}

fn current_time() -> i64 {
    chrono::Utc::now().timestamp()
}

fn owner_device(actor: &Identity) -> AppResult<Uuid> {
    actor
        .device_id
        .ok_or_else(|| AppError::new(ErrorKind::Auth, "Register this device first"))
}

#[post("/mobile/uploads", format = "json", data = "<form>")]
async fn init(
    actor: Identity,
    writable: GuardResult<GuardReadOnlyMode>,
    db: &State<Accounts>,
    content_id: UploadContentId,
    form: Json<InitUpload>,
) -> AppResult<Json<ResumeUpload>> {
    writable?;
    let device_id = owner_device(&actor)?;
    let request = form.into_inner();
    extension(&request.name)?;
    if request.id.is_nil()
        || request.name.len() > 255
        || request.name.contains(['/', '\\', '\0'])
        || request.size == 0
        || request.size > MAX_FILE
        || request.source_revision.is_empty()
        || request.source_revision.len() > 512
        || request.last_modified > i64::MAX as u64
        || request.album_ids.len() > 100
    {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Invalid resumable upload",
        ));
    }
    let metadata = presigned_metadata(&request.album_ids, &[])?;
    let mut resume = ResumeUpload {
        offset: 0,
        updated_at: current_time(),
        device_id,
        source_revision: request.source_revision,
        media_id: None,
        duplicate: false,
        cancelled: false,
        skip_reason: None,
    };
    if let Some(content_id) = content_id.0 {
        let hash = content_hash(&content_id)?;
        let size = request.size;
        let decision =
            tokio::task::spawn_blocking(move || prepare_existing(hash, size, metadata.album_ids))
                .await
                .or_raise(io_error)??;
        if let Some(decision) = decision {
            match decision {
                Ok(()) => {
                    resume.offset = request.size;
                    resume.media_id = Some(content_id);
                    resume.duplicate = true;
                }
                Err(reason) => resume.skip_reason = Some(reason),
            }
            return Ok(Json(resume));
        }
    }
    let owner = actor.profile.id;
    db_call(db, move |db| {
        db.create_resumable_upload(
            &owner,
            NewUploadTask {
                id: request.id,
                album_ids: request.album_ids,
                tags: Vec::new(),
                files: vec![UploadFile {
                    name: request.name,
                    size: request.size,
                    last_modified: request.last_modified,
                    completed: false,
                    error: None,
                    resume: Some(resume),
                }],
            },
        )?;
        let (_, file) = db.get_upload_file(&owner, request.id, 0)?;
        Ok(Json(file.resume.expect("resumable file")))
    })
    .await
}

fn parse_id(id: &str) -> AppResult<Uuid> {
    Uuid::parse_str(id).or_raise(|| (ErrorKind::InvalidInput, "Invalid upload session"))
}

pub(super) struct Staging(PathBuf);

impl Default for Staging {
    fn default() -> Self {
        Self(get_data_path().join("mobile-upload"))
    }
}

impl Staging {
    fn directory(&self, owner: &str, id: Uuid) -> PathBuf {
        self.0.join(owner).join(id.to_string())
    }

    async fn collect(&self, accounts: &Accounts, slots: &UploadSlots) -> std::io::Result<()> {
        let mut owners = match fs::read_dir(&self.0).await {
            Ok(owners) => owners,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(error),
        };
        while let Some(owner) = owners.next_entry().await? {
            let owner_name = owner.file_name().to_string_lossy().into_owned();
            if Uuid::parse_str(&owner_name).is_err() || !owner.file_type().await?.is_dir() {
                continue;
            }
            let mut files = fs::read_dir(owner.path()).await?;
            while let Some(file) = files.next_entry().await? {
                let Ok(id) = Uuid::parse_str(&file.file_name().to_string_lossy()) else {
                    continue;
                };
                let Some(_permit) = slots.acquire(&owner_name, (id, 0), 20) else {
                    continue;
                };
                let lookup = owner_name.clone();
                let saved = db_call(accounts, move |accounts| {
                    accounts.get_upload_file(&lookup, id, 0)
                })
                .await;
                match saved {
                    Ok((_, file_state))
                        if file_state.resume.as_ref().is_some_and(|resume| {
                            resume.cancelled
                                || resume.finished()
                                || resume.updated_at + STAGING_TTL < current_time()
                        }) =>
                    {
                        let _ = fs::remove_dir_all(file.path()).await;
                    }
                    Err(error) if error.kind == ErrorKind::NotFound => {
                        let _ = fs::remove_dir_all(file.path()).await;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

pub(super) fn staging_cleanup() -> rocket::fairing::AdHoc {
    rocket::fairing::AdHoc::on_liftoff("Expire mobile upload staging", |rocket| {
        Box::pin(async move {
            let shutdown = rocket.shutdown();
            let Some(staging) = rocket.state::<Staging>() else {
                return;
            };
            let path = staging.0.clone();
            let Some(accounts) = rocket.state::<Accounts>().cloned() else {
                return;
            };
            let Some(slots) = rocket.state::<UploadSlots>().cloned() else {
                return;
            };
            tokio::spawn(async move {
                let staging = Staging(path);
                let mut shutdown = std::pin::pin!(shutdown);
                let mut timer = tokio::time::interval(std::time::Duration::from_secs(3600));
                loop {
                    tokio::select! {
                        () = &mut shutdown => break,
                        _ = timer.tick() => if let Err(error) = staging.collect(&accounts, &slots).await {
                            log::warn!("Could not expire mobile upload staging: {error}");
                        },
                    }
                }
            });
        })
    })
}

async fn session(
    db: &Accounts,
    actor: &Identity,
    id: Uuid,
) -> AppResult<(
    crate::storage::accounts::uploads::UploadTask,
    UploadFile,
    ResumeUpload,
)> {
    let device = owner_device(actor)?;
    let owner = actor.profile.id.clone();
    let (task, file) = db_call(db, move |db| db.get_upload_file(&owner, id, 0)).await?;
    let resume = file
        .resume
        .as_ref()
        .filter(|resume| resume.device_id == device)
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "Upload session not found"))?
        .clone();
    Ok((task, file, resume))
}

#[get("/mobile/uploads/<id>")]
async fn inspect(actor: Identity, db: &State<Accounts>, id: &str) -> AppResult<Json<ResumeUpload>> {
    let (_, _, resume) = session(db, &actor, parse_id(id)?).await?;
    Ok(Json(resume))
}

struct ChunkHeaders {
    offset: u64,
    length: u64,
}

#[rocket::async_trait]
impl<'r> FromRequest<'r> for ChunkHeaders {
    type Error = ();
    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        let parse = |name| {
            req.headers()
                .get_one(name)
                .and_then(|n| n.parse::<u64>().ok())
        };
        match (parse("Upload-Offset"), parse("Content-Length")) {
            (Some(offset), Some(length)) if length > 0 && length <= CHUNK_LIMIT => {
                Outcome::Success(Self { offset, length })
            }
            _ => Outcome::Error((Status::BadRequest, ())),
        }
    }
}

async fn claim<'a>(
    db: &Accounts,
    slots: &'a UploadSlots,
    owner: &'a str,
    id: Uuid,
) -> AppResult<super::uploads::Permit<'a>> {
    let lookup = owner.to_owned();
    let limit = db_call(db, move |db| db.upload_concurrency(&lookup)).await?;
    slots
        .acquire(owner, (id, 0), limit)
        .ok_or_else(|| AppError::new(ErrorKind::Conflict, "Upload slot busy").temporary())
}

fn io_error() -> (ErrorKind, &'static str) {
    (ErrorKind::IO, "Could not persist upload data")
}

async fn update(
    db: &Accounts,
    owner: String,
    id: Uuid,
    resume: ResumeUpload,
) -> AppResult<Json<ResumeUpload>> {
    db_call(db, move |db| {
        db.update_resume(&owner, id, 0, resume.clone())?;
        Ok(Json(resume))
    })
    .await
}

fn can_write(resume: &ResumeUpload, paused: bool) -> AppResult<()> {
    if resume.cancelled || resume.updated_at + STAGING_TTL < current_time() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            "Upload session expired or cancelled",
        ));
    }
    if paused {
        return Err(AppError::new(ErrorKind::Conflict, "Upload task paused"));
    }
    Ok(())
}

#[put("/mobile/uploads/<id>", data = "<data>")]
async fn append(
    actor: Identity,
    writable: GuardResult<GuardReadOnlyMode>,
    db: &State<Accounts>,
    slots: &State<UploadSlots>,
    stage: &State<Staging>,
    id: &str,
    headers: ChunkHeaders,
    data: Data<'_>,
) -> AppResult<status::Custom<Json<ResumeUpload>>> {
    writable?;
    let id = parse_id(id)?;
    let owner = &actor.profile.id;
    let _permit = claim(db, slots, owner, id).await?;
    let (task, file, mut resume) = session(db, &actor, id).await?;
    if resume.finished() || headers.offset != resume.offset {
        return Ok(status::Custom(Status::Conflict, Json(resume)));
    }
    can_write(&resume, task.paused)?;
    if headers.length > file.size.saturating_sub(resume.offset) {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Chunk exceeds file length",
        ));
    }
    let directory = stage.directory(owner, id);
    fs::create_dir_all(&directory).await.or_raise(io_error)?;
    let mut part = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(directory.join("upload.part"))
        .await
        .or_raise(io_error)?;
    let current_len = part.metadata().await.or_raise(io_error)?.len();
    if current_len < resume.offset {
        return Err(AppError::new(
            ErrorKind::NotFound,
            "Upload staging data is missing",
        ));
    }
    part.set_len(resume.offset).await.or_raise(io_error)?;
    part.seek(SeekFrom::Start(resume.offset))
        .await
        .or_raise(io_error)?;
    let mut source = data.open((headers.length + 1).bytes());
    let count = tokio::io::copy(&mut source, &mut part)
        .await
        .or_raise(io_error)?;
    if count != headers.length {
        part.set_len(resume.offset).await.or_raise(io_error)?;
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Incomplete upload chunk",
        ));
    }
    part.flush().await.or_raise(io_error)?;
    part.sync_all().await.or_raise(io_error)?;
    resume.offset += count;
    resume.updated_at = current_time();
    update(db, owner.clone(), id, resume)
        .await
        .map(|reply| status::Custom(Status::Ok, reply))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CompleteUpload {
    content_id: String,
}

#[post("/mobile/uploads/<id>/complete", format = "json", data = "<form>")]
async fn complete(
    actor: Identity,
    writable: GuardResult<GuardReadOnlyMode>,
    db: &State<Accounts>,
    slots: &State<UploadSlots>,
    stage: &State<Staging>,
    id: &str,
    form: Json<CompleteUpload>,
) -> AppResult<Json<ResumeUpload>> {
    writable?;
    let id = parse_id(id)?;
    let owner = &actor.profile.id;
    let _permit = claim(db, slots, owner, id).await?;
    let (task, file, mut resume) = session(db, &actor, id).await?;
    if resume.finished() {
        return Ok(Json(resume));
    }
    can_write(&resume, task.paused)?;
    if resume.offset != file.size {
        return Err(AppError::new(ErrorKind::Conflict, "Upload is incomplete"));
    }
    let directory = stage.directory(owner, id);
    let part = directory.join("upload.part");
    let cancellation = CancellationToken::new();
    let hash = read_hash(part.clone(), &cancellation)
        .await
        .or_raise(io_error)?
        .ok_or_else(|| AppError::new(ErrorKind::IO, "Could not read uploaded file"))?;
    if hash.as_str() != form.content_id {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Uploaded bytes do not match content ID",
        ));
    }
    let block = tokio::task::spawn_blocking(move || {
        sync_blocks(&[hash.as_str()])
            .map(|reasons| reasons[0])
            .or_raise(io_error)
    })
    .await
    .or_raise(io_error)??;
    if let Some(reason) = block {
        resume.skip_reason = Some(reason);
        resume.updated_at = current_time();
        let result = update(db, owner.clone(), id, resume).await?;
        let _ = fs::remove_dir_all(directory).await;
        return Ok(result);
    }
    let ext = extension(&file.name)?;
    let stem = Path::new(&file.name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("media")
        .chars()
        .filter(|c| c.is_alphanumeric() || [' ', '_', '-', '.'].contains(c))
        .take(100)
        .collect::<String>();
    let source = directory.join(format!("{stem}.{ext}"));
    if !source.try_exists().or_raise(io_error)? {
        fs::hard_link(&part, &source).await.or_raise(io_error)?;
    }
    let timestamp = filetime::FileTime::from_unix_time(
        i64::try_from(file.last_modified / 1000).or_raise(io_error)?,
        0,
    );
    filetime::set_file_mtime(&source, timestamp).or_raise(io_error)?;
    let metadata = presigned_metadata(&task.album_ids, &task.tags)?;
    let _index_permit = crate::tasks::queue::media_slot().await;
    let outcome = publish(source, hash, metadata, &cancellation)
        .await
        .or_raise(|| (ErrorKind::Internal, "Could not publish uploaded media"))?;
    match outcome {
        ImportOutcome::Skipped(reason) => resume.skip_reason = Some(reason),
        ImportOutcome::Imported | ImportOutcome::Duplicate => {
            resume.media_id = Some(hash.to_string());
            resume.duplicate = outcome == ImportOutcome::Duplicate;
        }
        ImportOutcome::Canceled => {
            return Err(AppError::new(ErrorKind::Conflict, "Upload was cancelled"));
        }
    }
    resume.updated_at = current_time();
    let result = update(db, owner.clone(), id, resume).await?;
    let _ = fs::remove_dir_all(directory).await;
    Ok(result)
}

#[delete("/mobile/uploads/<id>")]
async fn cancel(
    actor: Identity,
    writable: GuardResult<GuardReadOnlyMode>,
    db: &State<Accounts>,
    slots: &State<UploadSlots>,
    stage: &State<Staging>,
    id: &str,
) -> AppResult<Json<ResumeUpload>> {
    writable?;
    let id = parse_id(id)?;
    let owner = &actor.profile.id;
    let _permit = claim(db, slots, owner, id).await?;
    let (_, _, mut resume) = session(db, &actor, id).await?;
    if !resume.finished() {
        resume.cancelled = true;
    }
    let result = update(db, owner.clone(), id, resume).await?;
    let _ = fs::remove_dir_all(stage.directory(owner, id)).await;
    Ok(result)
}

pub fn routes() -> Vec<Route> {
    routes![capabilities, init, inspect, append, complete, cancel]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        public::structure::config::{APP_CONFIG, AppConfig},
        router::fairing::session::COOKIE,
        storage::accounts::devices::Device,
    };
    use rocket::{
        http::{ContentType, Cookie, Header},
        local::asynchronous::Client,
    };
    use std::io::Write;
    use std::sync::RwLock;

    fn new_client(db: Accounts, staging: PathBuf) -> rocket::Rocket<rocket::Build> {
        APP_CONFIG.get_or_init(|| RwLock::new(AppConfig::default()));
        rocket::build()
            .manage(db)
            .manage(Staging(staging))
            .manage(UploadSlots::default())
            .mount("/", routes())
    }

    #[rocket::async_test]
    async fn mobile_chunk_offset_is_durable_and_scoped_to_the_enrolled_device() {
        let root = tempfile::tempdir().unwrap();
        let staging = root.path().join("staging");
        let password = "fixture password";
        let db = Accounts::open(root.path(), Some(password)).unwrap();
        let cookie = db.login("admin", password, current_time()).unwrap();
        let actor = db.identify(&cookie, current_time()).unwrap().unwrap();
        let device = Device {
            installation_id: Uuid::new_v4(),
            name: "test phone".into(),
            model: "Android".into(),
            android: "36".into(),
            app_version: "1".into(),
        };
        let enrollment = db
            .enroll_device(&actor, password, device, current_time())
            .unwrap();
        let device_cookie = db
            .renew_device(
                &enrollment.owner,
                enrollment.installation_id,
                &enrollment.credential,
                current_time(),
            )
            .unwrap();
        let client = Client::untracked(new_client(db, staging.clone()))
            .await
            .unwrap();
        let id = Uuid::new_v4();
        let request = serde_json::json!({"id":id,"name":"sample.mp4","size":12,"lastModified":0,"sourceRevision":"local/v1"});
        let uri = format!("/mobile/uploads/{id}");
        let response = client
            .post("/mobile/uploads")
            .cookie(Cookie::new(COOKIE, device_cookie.clone()))
            .header(ContentType::JSON)
            .body(request.to_string())
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Ok);
        drop(response);
        let response = client
            .put(&uri)
            .cookie(Cookie::new(COOKIE, device_cookie.clone()))
            .header(Header::new("Upload-Offset", "0"))
            .header(Header::new("Content-Length", "5"))
            .body("abcde")
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Ok);
        assert_eq!(
            response.into_json::<serde_json::Value>().await.unwrap()["offset"],
            5
        );
        let response = client
            .put(&uri)
            .cookie(Cookie::new(COOKIE, device_cookie.clone()))
            .header(Header::new("Upload-Offset", "0"))
            .header(Header::new("Content-Length", "5"))
            .body("abcde")
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Conflict);
        assert_eq!(
            response.into_json::<serde_json::Value>().await.unwrap()["offset"],
            5
        );
        drop(client);
        let path = staging
            .join(&enrollment.owner)
            .join(id.to_string())
            .join("upload.part");
        std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap()
            .write_all(b"uncommitted")
            .unwrap();

        let db = Accounts::open(root.path(), None).unwrap();
        let client = Client::untracked(new_client(db, staging)).await.unwrap();
        let response = client
            .get(&uri)
            .cookie(Cookie::new(COOKIE, cookie))
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Unauthorized);
        let response = client
            .get(&uri)
            .cookie(Cookie::new(COOKIE, device_cookie.clone()))
            .dispatch()
            .await;
        assert_eq!(
            response.into_json::<serde_json::Value>().await.unwrap()["offset"],
            5
        );
        let response = client
            .put(&uri)
            .cookie(Cookie::new(COOKIE, device_cookie.clone()))
            .header(Header::new("Upload-Offset", "5"))
            .header(Header::new("Content-Length", "7"))
            .body("fghijkl")
            .dispatch()
            .await;
        assert_eq!(response.status(), Status::Ok);
        assert_eq!(std::fs::read(&path).unwrap(), b"abcdefghijkl");
        let response = client
            .delete(&uri)
            .cookie(Cookie::new(COOKIE, device_cookie))
            .dispatch()
            .await;
        assert_eq!(
            response.into_json::<serde_json::Value>().await.unwrap()["cancelled"],
            true
        );
        assert!(!path.exists());
    }
}
