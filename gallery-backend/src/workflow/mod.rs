use crate::tasks::queue::media_slot;
use crate::tasks::{
    INDEX_COORDINATOR,
    actor::{
        copy::CopyTask,
        deduplicate::{DeduplicateTask, PresignedMetadata},
        delete_in_update::DeleteTask,
        hash::HashTask,
        index::IndexTask,
        open_file::OpenFileTask,
        video::VideoTask,
    },
};
use anyhow::Result;
use arrayvec::ArrayString;
use path_clean::PathClean;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

use crate::process::media_lock::lock_media;
use crate::public::db::tree::TREE;

pub async fn index_for_watch(
    path: PathBuf,
    presigned_album_id_opt: Option<ArrayString<64>>,
) -> Result<()> {
    let mut presigned = PresignedMetadata::default();
    if let Some(album_id) = presigned_album_id_opt {
        presigned.album_ids.insert(album_id);
    }
    index_with_presigned_metadata(path, presigned).await
}

pub async fn index_with_presigned_metadata(
    path: PathBuf,
    presigned: PresignedMetadata,
) -> Result<()> {
    index_upload(path, presigned).await?;
    Ok(())
}

pub async fn index_upload(path: PathBuf, presigned: PresignedMetadata) -> Result<ImportOutcome> {
    let path = path.clean();
    let _permit = media_slot().await;
    let cancel = CancellationToken::new();
    if let Some(hash) = read_hash(path.clone(), &cancel).await? {
        return publish(path, hash, presigned, &cancel).await;
    }
    Ok(ImportOutcome::Canceled)
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncBlock {
    Deleted,
    Trashed,
}

pub fn sync_blocks(hashes: &[&str]) -> Result<Vec<Option<SyncBlock>>> {
    let blocked = TREE.store.blocked_media(hashes.iter().copied())?;
    let state = TREE
        .state
        .read()
        .map_err(|_| anyhow::anyhow!("tree state lock poisoned"))?;
    Ok(hashes
        .iter()
        .map(|hash| {
            if blocked.contains(hash) {
                Some(SyncBlock::Deleted)
            } else if state
                .find(hash)
                .is_some_and(|slot| state.query.trashed.contains(slot.index()))
            {
                Some(SyncBlock::Trashed)
            } else {
                None
            }
        })
        .collect())
}

#[derive(Debug, PartialEq)]
pub enum ImportOutcome {
    Imported,
    Duplicate,
    Skipped(SyncBlock),
    Canceled,
}

pub async fn read_hash(
    path: PathBuf,
    cancel: &CancellationToken,
) -> Result<Option<ArrayString<64>>> {
    if cancel.is_cancelled() {
        return Ok(None);
    }
    let file = INDEX_COORDINATOR
        .execute_waiting(OpenFileTask::new(path))
        .await??;
    INDEX_COORDINATOR
        .execute_waiting(HashTask::new(file, cancel.clone()))
        .await?
}

pub async fn publish(
    path: PathBuf,
    hash: ArrayString<64>,
    presigned: PresignedMetadata,
    cancel: &CancellationToken,
) -> Result<ImportOutcome> {
    let _media_guard = tokio::select! {
        biased;
        () = cancel.cancelled() => return Ok(ImportOutcome::Canceled),
        guard = lock_media(hash) => guard,
    };
    let (blocked, exists) = TREE.store.media_import_state(hash.as_str())?;
    let trashed = {
        let state = TREE
            .state
            .read()
            .map_err(|_| anyhow::anyhow!("tree state lock poisoned"))?;
        state
            .find(hash.as_str())
            .is_some_and(|slot| state.query.trashed.contains(slot.index()))
    };
    if let Some(reason) = if blocked {
        Some(SyncBlock::Deleted)
    } else if trashed {
        Some(SyncBlock::Trashed)
    } else {
        None
    } {
        let _ = INDEX_COORDINATOR
            .execute_waiting(DeleteTask::new(path))
            .await;
        return Ok(ImportOutcome::Skipped(reason));
    }
    // Once publication begins, finish this file so a cancel cannot strand
    // a partial copy, a missing thumbnail or a half-published video.
    let abstract_data_opt = INDEX_COORDINATOR
        .execute_waiting(DeduplicateTask::new(path.clone(), hash, presigned, exists))
        .await?;
    let abstract_data_opt = match abstract_data_opt {
        Ok(value) => value,
        Err(error) => {
            if let Some(reason) = sync_blocks(&[hash.as_str()])?[0] {
                let _ = INDEX_COORDINATOR
                    .execute_waiting(DeleteTask::new(path))
                    .await;
                return Ok(ImportOutcome::Skipped(reason));
            }
            return Err(error);
        }
    };

    // If the file is already in the database, we can skip further processing.
    let Some(mut abstract_data) = abstract_data_opt else {
        let _ = INDEX_COORDINATOR
            .execute_waiting(DeleteTask::new(path))
            .await;
        return Ok(ImportOutcome::Duplicate);
    };

    abstract_data = INDEX_COORDINATOR
        .execute_waiting(CopyTask::new(abstract_data))
        .await??;
    abstract_data = INDEX_COORDINATOR
        .execute_waiting(IndexTask::new(abstract_data))
        .await??;

    let _ = INDEX_COORDINATOR
        .execute_waiting(DeleteTask::new(path))
        .await;
    if abstract_data.is_video() {
        INDEX_COORDINATOR
            .execute_waiting(VideoTask::new(abstract_data))
            .await??;
    }

    Ok(ImportOutcome::Imported)
}
