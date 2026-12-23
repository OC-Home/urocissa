use crate::public::constant::storage::get_data_path;
use crate::public::db::tree::TREE;
use crate::public::error::{AppError, ErrorKind, ResultExt};
use crate::public::structure::abstract_data::{parse_thumbnail_stem, thumbnail_file_name};
use crate::public::structure::object::ObjectType;
use crate::router::{
    AppResult, GuardResult,
    fairing::{
        guard_auth::GuardAuth,
        guard_hash::{GuardHash, GuardHashOriginal},
        guard_share::GuardShare,
    },
};
use rocket::fs::NamedFile;
use rocket::response::Responder;
use std::path::PathBuf;

mod mp4;

#[derive(Responder)]
pub enum CompressedFileResponse {
    Video(mp4::Video),
    NamedFile(NamedFile),
}

#[get("/get/thumbnail/<hash>/<version>")]
pub async fn thumbnail_preview(_auth: GuardAuth, hash: &str, version: u32) -> AppResult<NamedFile> {
    if hash.len() != 64 || parse_thumbnail_stem(hash).is_none() {
        return Err(AppError::new(ErrorKind::InvalidInput, "Invalid media ID"));
    }
    let is_available = {
        let state = TREE
            .state
            .read()
            .map_err(|_| AppError::new(ErrorKind::Internal, "Gallery index unavailable"))?;
        state
            .find(hash)
            .filter(|slot| !state.query.trashed.contains(slot.index()))
            .and_then(|slot| state.get(slot))
            .is_some_and(|record| {
                record.object_type != ObjectType::Album && record.cache_version == version
            })
    };
    if !is_available {
        return Err(AppError::new(ErrorKind::NotFound, "Thumbnail not found"));
    }

    let path = get_data_path()
        .join("object/compressed")
        .join(&hash[..2])
        .join(thumbnail_file_name(hash, version));
    NamedFile::open(path).await.map_err(|error| {
        let kind = if error.kind() == std::io::ErrorKind::NotFound {
            ErrorKind::NotFound
        } else {
            ErrorKind::IO
        };
        AppError::from_err(kind, error.into()).context("Failed to open thumbnail")
    })
}

// Native video requests carry the administrator session cookie, including seeks.
// Keep the URL extensionless so existing service workers leave it alone.
#[get("/get/video-preview/<hash>")]
pub async fn video_preview(_auth: GuardAuth, hash: &str) -> AppResult<mp4::Video> {
    if hash.len() != 64 || parse_thumbnail_stem(hash).is_none() {
        return Err(AppError::new(ErrorKind::InvalidInput, "Invalid video ID"));
    }

    let path = get_data_path()
        .join("object/compressed")
        .join(&hash[..2])
        .join(format!("{hash}.mp4"));
    mp4::Video::open(&path).await.map_err(|error| {
        let kind = if error.kind() == std::io::ErrorKind::NotFound {
            ErrorKind::NotFound
        } else {
            ErrorKind::IO
        };
        AppError::from_err(kind, error.into()).context("Failed to open compressed video preview")
    })
}

#[get("/object/private/compressed/<file_path..>")]
pub async fn compressed_file(
    auth_guard: GuardResult<GuardShare>,
    hash_guard: GuardResult<GuardHash>,
    file_path: PathBuf,
) -> AppResult<CompressedFileResponse> {
    let _ = auth_guard?;
    let _ = hash_guard?;
    let root = get_data_path();
    let compressed_file_path = root.join("object/compressed").join(&file_path);

    let result = match compressed_file_path
        .extension()
        .and_then(std::ffi::OsStr::to_str)
    {
        Some("mp4") => mp4::Video::open(&compressed_file_path)
            .await
            .map(CompressedFileResponse::Video)
            .or_raise(|| {
                (
                    ErrorKind::IO,
                    format!(
                        "Failed to open MP4 file: {}",
                        compressed_file_path.display()
                    ),
                )
            })?,
        Some("jpg") => {
            let named_file = NamedFile::open(&compressed_file_path).await.or_raise(|| {
                (
                    ErrorKind::IO,
                    format!(
                        "Failed to open JPG file: {}",
                        compressed_file_path.display()
                    ),
                )
            })?;
            CompressedFileResponse::NamedFile(named_file)
        }
        Some(ext) => {
            return Err(AppError::new(
                ErrorKind::InvalidInput,
                format!("Unsupported file extension: {ext}"),
            )
            .context(format!("File path: {}", compressed_file_path.display())));
        }
        None => {
            return Err(
                AppError::new(ErrorKind::InvalidInput, "File has no extension")
                    .context(format!("File path: {}", compressed_file_path.display())),
            );
        }
    };

    Ok(result)
}

#[get("/object/private/imported/<file_path..>")]
pub async fn imported_file(
    auth: GuardResult<GuardShare>,
    hash_guard: GuardResult<GuardHashOriginal>,
    file_path: PathBuf,
) -> AppResult<CompressedFileResponse> {
    let _ = auth?;
    let _ = hash_guard?;
    let root = get_data_path();
    let imported_file_path = root.join("object/imported").join(&file_path);
    mp4::Video::open_original(&imported_file_path)
        .await
        .map(CompressedFileResponse::Video)
        .or_raise(|| {
            (
                ErrorKind::IO,
                format!(
                    "Error opening imported file: {}",
                    imported_file_path.display()
                ),
            )
        })
}

#[head("/get/video-preview/<hash>")]
pub async fn video_preview_head(auth: GuardAuth, hash: &str) -> AppResult<mp4::Video> {
    video_preview(auth, hash).await
}

#[head("/object/private/imported/<file_path..>")]
pub async fn imported_file_head(
    auth: GuardResult<GuardShare>,
    hash_guard: GuardResult<GuardHashOriginal>,
    file_path: PathBuf,
) -> AppResult<CompressedFileResponse> {
    imported_file(auth, hash_guard, file_path).await
}
