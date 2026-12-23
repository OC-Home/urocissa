use rocket::{Route, serde::json::Json};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

use crate::{
    process::media_lock::lock_media,
    public::{
        db::tree::{
            TREE,
            state::{FlagPatch, TargetSet},
        },
        error::ResultExt,
        structure::object::ObjectType,
    },
    workflow::{SyncBlock, sync_blocks},
};

use super::{
    AppError, AppResult, ErrorKind, GuardResult,
    fairing::{guard_auth::GuardAuth, guard_read_only_mode::GuardReadOnlyMode},
    mobile::content_hash,
    put::edit_flags::apply_flags,
    selection::ResolvedSelection,
};

const BATCH: usize = 256;

#[derive(Deserialize)]
struct Hashes {
    hashes: Vec<String>,
}

fn database() -> (ErrorKind, &'static str) {
    (
        ErrorKind::Database,
        "Could not query media deletion records",
    )
}

fn validate(hashes: &[String]) -> AppResult<()> {
    if hashes.len() > BATCH {
        return Err(AppError::new(ErrorKind::InvalidInput, "Too many media IDs"));
    }
    for hash in hashes {
        content_hash(hash)?;
    }
    Ok(())
}

#[post("/mobile/sync/blocked", format = "json", data = "<body>")]
async fn blocked(
    auth: GuardResult<GuardAuth>,
    body: Json<Hashes>,
) -> AppResult<Json<Vec<Option<SyncBlock>>>> {
    auth?;
    let hashes = body.into_inner().hashes;
    validate(&hashes)?;
    tokio::task::spawn_blocking(move || {
        let keys: Vec<_> = hashes.iter().map(String::as_str).collect();
        sync_blocks(&keys).map(Json).or_raise(database)
    })
    .await
    .or_raise(database)?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryPage {
    items: Vec<HistoryItem>,
    scanned: usize,
    next: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryItem {
    hash: String,
    deleted_at: i64,
    blocked: bool,
    present: bool,
    name: Option<String>,
}

#[get("/api/admin/media-deletions?<after>&<reappeared>")]
async fn history(
    auth: GuardResult<GuardAuth>,
    after: Option<String>,
    reappeared: Option<bool>,
) -> AppResult<Json<HistoryPage>> {
    auth?;
    if let Some(hash) = &after {
        content_hash(hash)?;
    }
    tokio::task::spawn_blocking(move || {
        let mut records = TREE
            .store
            .media_deletion_page(after.as_deref(), BATCH + 1)
            .or_raise(database)?;
        let next = if records.len() > BATCH {
            records.truncate(BATCH);
            records.last().map(|record| record.hash.clone())
        } else {
            None
        };
        let scanned = records.len();
        let state = TREE
            .state
            .read()
            .map_err(|_| AppError::new(ErrorKind::Internal, "tree state lock poisoned"))?;
        let items = records
            .into_iter()
            .filter_map(|record| {
                let media = state
                    .find(&record.hash)
                    .filter(|slot| !state.query.trashed.contains(slot.index()))
                    .and_then(|slot| state.get(slot))
                    .filter(|media| media.object_type != ObjectType::Album);
                if reappeared == Some(true) && media.is_none() {
                    return None;
                }
                let name = media
                    .and_then(|media| media.path_aliases.last())
                    .and_then(|path| path.rsplit(['/', '\\']).next())
                    .map(str::to_owned);
                Some(HistoryItem {
                    hash: record.hash,
                    deleted_at: record.deleted_at,
                    blocked: record.blocked,
                    present: media.is_some(),
                    name,
                })
            })
            .collect();
        Ok(Json(HistoryPage {
            items,
            scanned,
            next,
        }))
    })
    .await
    .or_raise(database)?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Allow {
    deleted_at: i64,
}

#[put(
    "/api/admin/media-deletions/<hash>/allow",
    format = "json",
    data = "<body>"
)]
async fn allow(
    auth: GuardResult<GuardAuth>,
    writable: GuardResult<GuardReadOnlyMode>,
    hash: String,
    body: Json<Allow>,
) -> AppResult<()> {
    auth?;
    writable?;
    let _guard = lock_media(content_hash(&hash)?).await;
    tokio::task::spawn_blocking(move || {
        if TREE
            .store
            .write(|writer| writer.allow_deleted_media(&hash, body.deleted_at))
            .or_raise(database)?
        {
            Ok(())
        } else {
            Err(AppError::new(
                ErrorKind::Conflict,
                "The deletion record has changed",
            ))
        }
    })
    .await
    .or_raise(database)?
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryImport {
    hashes: Vec<String>,
    deleted_at: i64,
}

#[post("/api/admin/media-deletions/import", format = "json", data = "<body>")]
async fn import(
    auth: GuardResult<GuardAuth>,
    writable: GuardResult<GuardReadOnlyMode>,
    body: Json<HistoryImport>,
) -> AppResult<Json<usize>> {
    auth?;
    writable?;
    let body = body.into_inner();
    validate(&body.hashes)?;
    if !(1..=chrono::Utc::now().timestamp_millis()).contains(&body.deleted_at) {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Invalid historical deletion date",
        ));
    }
    let mut guards = Vec::new();
    for hash in body.hashes.iter().collect::<BTreeSet<_>>() {
        guards.push(lock_media(content_hash(hash)?).await);
    }
    let count = tokio::task::spawn_blocking(move || {
        let _guards = guards;
        let _persistence = TREE
            .persistence_lock
            .lock()
            .map_err(|_| AppError::new(ErrorKind::Internal, "tree persistence lock poisoned"))?;
        TREE.store
            .write(|writer| {
                let mut count = 0;
                for hash in body.hashes {
                    count += usize::from(writer.import_media_deletion(&hash, body.deleted_at)?);
                }
                Ok::<_, anyhow::Error>(count)
            })
            .or_raise(database)
    })
    .await
    .or_raise(database)??;
    Ok(Json(count))
}

#[post("/api/admin/media-deletions/trash", format = "json", data = "<body>")]
async fn trash(
    auth: GuardResult<GuardAuth>,
    writable: GuardResult<GuardReadOnlyMode>,
    body: Json<Hashes>,
) -> AppResult<Json<()>> {
    auth?;
    writable?;
    validate(&body.hashes)?;
    let resolved = {
        let state = TREE
            .state
            .read()
            .map_err(|_| AppError::new(ErrorKind::Internal, "tree state lock poisoned"))?;
        let slots = body
            .hashes
            .iter()
            .filter_map(|hash| state.find(hash))
            .filter(|slot| {
                state
                    .get(*slot)
                    .is_some_and(|record| record.object_type != ObjectType::Album)
            });
        let targets = TargetSet::from_slot_refs(slots, state.arena.capacity());
        ResolvedSelection {
            len: targets.len(),
            targets,
            identity_epoch: state.identity_epoch(),
            selection_epoch: state.selection_epoch(),
        }
    };
    if resolved.len == 0 {
        return Ok(Json(()));
    }
    apply_flags(
        resolved,
        FlagPatch {
            trashed: Some(true),
            ..FlagPatch::default()
        },
    )
    .await
}

pub fn routes() -> Vec<Route> {
    routes![blocked, history, allow, import, trash]
}
