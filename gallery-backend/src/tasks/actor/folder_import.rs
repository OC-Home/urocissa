use crate::process::artifact_publisher::ArtifactPublisher;
use chrono::Utc;
use futures::{FutureExt, StreamExt};
use log::{info, warn};
use serde::{Deserialize, Serialize};
use std::io::{BufReader, BufWriter, Write};
use std::{
    fs,
    panic::AssertUnwindSafe,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use walkdir::{DirEntry, WalkDir};

use crate::{
    public::{
        constant::{runtime::INDEX_RUNTIME, storage::get_data_path},
        error::{AppError, ErrorKind},
        media::is_valid_media_file,
    },
    router::AppResult,
    tasks::queue::{self, CONCURRENCY},
    workflow::{self, ImportOutcome},
};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum FolderImportState {
    #[default]
    Idle,
    Running,
    Completed,
    Canceled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportFailure {
    path: PathBuf,
    reason: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderImportStatus {
    job_id: u64,
    state: FolderImportState,
    root: Option<PathBuf>,
    scanned: u64,
    matched: u64,
    scan_complete: bool,
    queued: u64,
    processing: u64,
    processed: u64,
    duplicates: u64,
    #[serde(default)]
    skipped: u64,
    failed: u64,
    canceled: u64,
    scan_errors: u64,
    last_scan_error: Option<String>,
    current_file: Option<PathBuf>,
    started_at: Option<i64>,
    finished_at: Option<i64>,
    cancel_requested: bool,
    concurrency: usize,
    retryable: usize,
    errors: Vec<ImportFailure>,
}

#[derive(Default, Serialize, Deserialize)]
struct Job {
    status: FolderImportStatus,
    #[serde(skip)]
    cancel: CancellationToken,
    failures: Vec<ImportFailure>,
}

fn report_path() -> PathBuf {
    get_data_path().join("db").join("folder-import-last.json")
}

static JOB: LazyLock<Mutex<Job>> = LazyLock::new(|| {
    let path = report_path();
    let job = if path.exists() {
        Job::load_report(&path).unwrap_or_else(|e| {
            warn!("Cannot restore previous import report: {e:#}");
            Job::default()
        })
    } else {
        Job::default()
    };
    Mutex::new(job)
});

impl Job {
    // Only terminal jobs are persisted. Restoring a report never starts I/O
    // on the source tree or resumes an interrupted job automatically.
    fn load_report(path: &Path) -> anyhow::Result<Self> {
        let job: Self = serde_json::from_reader(BufReader::new(fs::File::open(path)?))?;
        anyhow::ensure!(
            job.status.state != FolderImportState::Running,
            "Unexpected active report"
        );
        if let Some(root) = &job.status.root {
            anyhow::ensure!(
                root.is_absolute()
                    && job
                        .failures
                        .iter()
                        .all(|e| e.path.starts_with(root) && is_valid_media_file(&e.path)),
                "Invalid import report paths"
            );
        }
        Ok(job)
    }

    fn save_report(&self, path: PathBuf) -> anyhow::Result<()> {
        let mut publisher =
            ArtifactPublisher::new(format!("import-report-{}", uuid::Uuid::new_v4()));
        let temp = publisher.stage_path(&path)?;
        publisher.replace(temp.clone(), path);
        {
            let mut writer = BufWriter::new(fs::File::create_new(temp)?);
            serde_json::to_writer(&mut writer, self)?;
            writer.flush()?;
        }
        publisher.publish(|| Ok(()))
    }

    fn snapshot(&self, offset: usize) -> FolderImportStatus {
        let mut status = self.status.clone();
        status.retryable = self.failures.len();
        status.errors = self.failures.iter().skip(offset).take(5).cloned().collect();
        let remaining = status
            .matched
            .saturating_sub(status.processed + status.failed + status.processing);
        if status.cancel_requested {
            status.canceled = remaining;
        } else if status.state == FolderImportState::Running {
            status.queued = remaining;
        }
        status
    }

    fn finish(&mut self, fatal: Option<String>) {
        let s = &mut self.status;
        s.current_file = None;
        s.processing = 0;
        s.finished_at = Some(Utc::now().timestamp_millis());
        s.state = if let Some(error) = fatal {
            s.last_scan_error = Some(error);
            FolderImportState::Failed
        } else if s.cancel_requested {
            FolderImportState::Canceled
        } else if s.processed == 0 && (s.failed > 0 || s.scan_errors > 0) {
            FolderImportState::Failed
        } else {
            FolderImportState::Completed
        };
        let result = self.snapshot(0);
        info!(
            "Folder import {} {:?}, matched {}, processed {} ({} duplicates), failed {}, canceled {}, scan errors {}",
            result.job_id,
            result.state,
            result.matched,
            result.processed,
            result.duplicates,
            result.failed,
            result.canceled,
            result.scan_errors
        );
    }
}

pub fn folder_import_status(offset: usize) -> FolderImportStatus {
    JOB.lock().unwrap().snapshot(offset)
}

pub fn start_folder_import(path: &str) -> AppResult<()> {
    let root = canonicalize_import_root(path)?;
    begin(root, None)
}

pub fn retry_folder_import(job_id: u64) -> AppResult<()> {
    let root = JOB
        .lock()
        .unwrap()
        .status
        .root
        .clone()
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "No import to retry"))?;
    begin(root, Some(job_id))
}

fn begin(root: PathBuf, retry: Option<u64>) -> AppResult<()> {
    let internal = internal_subtree_roots();
    if is_inside_internal_subtree(&root, &internal) {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Cannot import Urocissa internal data directories",
        ));
    }
    let mut job = JOB.lock().unwrap();
    if job.status.state == FolderImportState::Running {
        return Err(AppError::new(
            ErrorKind::Conflict,
            "A folder import job is already running",
        ));
    }
    let previous = if let Some(id) = retry {
        if id != job.status.job_id || job.failures.is_empty() {
            return Err(AppError::new(
                ErrorKind::Conflict,
                "No matching failures to retry",
            ));
        }
        Some(std::mem::take(&mut job.failures))
    } else {
        None
    };
    let job_id = Utc::now()
        .timestamp_millis()
        .unsigned_abs()
        .max(job.status.job_id.saturating_add(1));
    let cancel = CancellationToken::new();
    *job = Job {
        status: FolderImportStatus {
            job_id,
            state: FolderImportState::Running,
            root: Some(root.clone()),
            started_at: Some(Utc::now().timestamp_millis()),
            concurrency: *CONCURRENCY,
            ..Default::default()
        },
        cancel: cancel.clone(),
        failures: Vec::new(),
    };
    drop(job);
    INDEX_RUNTIME.spawn(async move {
        info!(
            "Starting folder import {job_id} with {} workers: {}",
            *CONCURRENCY,
            root.display()
        );
        let result = AssertUnwindSafe(run(root, internal, previous, cancel))
            .catch_unwind()
            .await;
        let fatal = match result {
            Ok(Ok(())) => None,
            Ok(Err(e)) => Some(format!("{e:#}")),
            Err(_) => Some("Folder import worker panicked".into()),
        };
        tokio::task::spawn_blocking(move || {
            let mut job = JOB.lock().unwrap();
            job.finish(fatal);
            if let Err(err) = job.save_report(report_path()) {
                warn!("Cannot persist import report: {err:#}");
            }
        })
        .await
        .expect("finishing folder import failed");
    });
    Ok(())
}

pub fn cancel_folder_import(job_id: Option<u64>) -> AppResult<()> {
    let mut job = JOB.lock().unwrap();
    if job.status.state != FolderImportState::Running
        || job_id.is_some_and(|id| id != job.status.job_id)
    {
        return Err(AppError::new(
            ErrorKind::NotFound,
            "No matching active folder import job",
        ));
    }
    job.status.cancel_requested = true;
    job.cancel.cancel();
    Ok(())
}

fn canonicalize_import_root(path: &str) -> AppResult<PathBuf> {
    let trimmed = path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Import path cannot be empty",
        ));
    }

    let root = fs::canonicalize(PathBuf::from(trimmed)).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::new(ErrorKind::NotFound, "Directory not found")
        } else {
            AppError::from_err(ErrorKind::IO, e.into())
        }
    })?;

    if !root.is_dir() {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "Import path must be a directory",
        ));
    }

    Ok(root)
}

fn internal_subtree_roots() -> Vec<PathBuf> {
    let data_path = get_data_path();
    let data_root = fs::canonicalize(data_path).unwrap_or_else(|_| {
        if data_path.is_absolute() {
            data_path.clone()
        } else {
            std::env::current_dir().unwrap_or_default().join(data_path)
        }
    });

    ["object", "db", "upload"]
        .into_iter()
        .map(|name| {
            let path = data_root.join(name);
            fs::canonicalize(&path).unwrap_or(path)
        })
        .collect()
}

fn is_inside_internal_subtree(path: &Path, internal_roots: &[PathBuf]) -> bool {
    internal_roots
        .iter()
        .any(|internal| path == internal || path.starts_with(internal))
}

fn should_walk_entry(entry: &DirEntry, internal_roots: &[PathBuf]) -> bool {
    entry.depth() == 0 || !is_inside_internal_subtree(entry.path(), internal_roots)
}

fn walk<'a>(
    root: &'a Path,
    internal: &'a [PathBuf],
) -> impl Iterator<Item = walkdir::Result<DirEntry>> + 'a {
    WalkDir::new(root)
        .follow_links(false)
        .sort_by_file_name()
        .max_open(8)
        .into_iter()
        .filter_entry(|entry| should_walk_entry(entry, internal))
}

// The first pass only counts paths. A second sorted walk feeds the bounded
// channel, so even a large tree needs no in-memory list of pending files.
fn produce(
    root: PathBuf,
    internal: Vec<PathBuf>,
    retry: Option<std::sync::Arc<Vec<ImportFailure>>>,
    cancel: &CancellationToken,
    tx: mpsc::Sender<PathBuf>,
) {
    if let Some(failures) = retry {
        {
            let mut job = JOB.lock().unwrap();
            job.status.scanned = failures.len() as u64;
            job.status.matched = job.status.scanned;
            job.status.scan_complete = true;
        }
        for failure in failures.iter() {
            if cancel.is_cancelled() || tx.blocking_send(failure.path.clone()).is_err() {
                break;
            }
        }
        return;
    }
    for entry in walk(&root, &internal) {
        if cancel.is_cancelled() {
            return;
        }
        if let Ok(entry) = entry
            && entry.file_type().is_file()
        {
            let mut job = JOB.lock().unwrap();
            job.status.scanned += 1;
            if is_valid_media_file(entry.path()) {
                job.status.matched += 1;
            }
        }
    }
    JOB.lock().unwrap().status.scan_complete = true;
    let mut matched = 0;
    for entry in walk(&root, &internal) {
        if cancel.is_cancelled() {
            return;
        }
        match entry {
            Ok(entry) if entry.file_type().is_file() && is_valid_media_file(entry.path()) => {
                matched += 1;
                if tx.blocking_send(entry.into_path()).is_err() {
                    return;
                }
            }
            Err(e) => {
                warn!("Folder scan failed: {e}");
                let mut job = JOB.lock().unwrap();
                job.status.scan_errors += 1;
                job.status.last_scan_error = Some(e.to_string());
            }
            _ => {}
        }
    }
    // A directory can change between the count and the second walk.
    JOB.lock().unwrap().status.matched = matched;
}

async fn run(
    root: PathBuf,
    internal: Vec<PathBuf>,
    retry: Option<Vec<ImportFailure>>,
    cancel: CancellationToken,
) -> anyhow::Result<()> {
    let retry = retry.map(std::sync::Arc::new);
    let (tx, paths) = queue::channel(*CONCURRENCY * 2);
    let producer = tokio::task::spawn_blocking({
        let stop = cancel.clone();
        let retry = retry.clone();
        move || produce(root, internal, retry, &stop, tx)
    });
    // Drop the receiver before joining the producer to wake a full channel
    // on cancellation. Await already admitted reads; never detach a writer.
    {
        let input = paths.take_until(cancel.cancelled());
        let prepared = queue::ordered(input, *CONCURRENCY, |path| {
            let token = cancel.clone();
            let source = path.clone();
            let retrying = retry.is_some();
            JOB.lock().unwrap().status.processing += 1;
            let read = tokio::spawn(async move {
                let _slot = tokio::select! {
                    biased;
                    ()=token.cancelled()=>return Ok(None),
                    slot=queue::media_slot()=>slot,
                };
                if retrying
                    && (tokio::fs::canonicalize(&source).await? != source
                        || !tokio::fs::metadata(&source).await?.is_file())
                {
                    anyhow::bail!("Source is no longer a regular file at the original location");
                }
                workflow::read_hash(source, &token).await
            });
            async move {
                (
                    path,
                    read.await
                        .map_err(anyhow::Error::from)
                        .and_then(|result| result),
                )
            }
        });
        futures::pin_mut!(prepared);
        while let Some((path, hash)) = prepared.next().await {
            let result = match hash {
                _ if cancel.is_cancelled() => Ok(ImportOutcome::Canceled),
                Ok(None) => Ok(ImportOutcome::Canceled),
                Err(err) => Err(err),
                Ok(Some(hash)) => {
                    JOB.lock().unwrap().status.current_file = Some(path.clone());
                    tokio::select! {
                        biased;
                        ()=cancel.cancelled()=>Ok(ImportOutcome::Canceled),
                        _slot=queue::media_slot()=>workflow::publish(path.clone(),hash,Default::default(),&cancel).await,
                    }
                }
            };
            let mut job = JOB.lock().unwrap();
            job.status.current_file = None;
            job.status.processing -= 1;
            match result {
                Ok(ImportOutcome::Canceled) => {}
                Ok(outcome) => {
                    job.status.processed += 1;
                    match outcome {
                        ImportOutcome::Duplicate => job.status.duplicates += 1,
                        ImportOutcome::Skipped(_) => job.status.skipped += 1,
                        _ => {}
                    }
                }
                Err(error) => {
                    let reason = error.root_cause().to_string();
                    warn!("Folder import failed for {}: {reason}", path.display());
                    job.status.failed += 1;
                    job.failures.push(ImportFailure { path, reason });
                }
            }
        }
    }
    producer.await?;
    if let Some(previous) = retry
        && cancel.is_cancelled()
    {
        let mut job = JOB.lock().unwrap();
        let settled = job.status.processed + job.status.failed;
        job.failures
            .extend(previous.iter().skip(settled as usize).cloned());
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traversal_uses_stable_depth_first_filename_order_and_excludes_internal_data() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        for name in [
            "z.jpg",
            "c/photo.jpg",
            "a/2.jpg",
            "a/1.jpg",
            "db/internal.jpg",
            "a/ignore.txt",
        ] {
            let file = root.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, b"test").unwrap();
        }
        let names = walk(root, &[root.join("db")])
            .flatten()
            .filter(|e| e.file_type().is_file() && is_valid_media_file(e.path()))
            .map(|e| e.path().strip_prefix(root).unwrap().to_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            ["a/1.jpg", "a/2.jpg", "c/photo.jpg", "z.jpg"].map(PathBuf::from)
        );
    }

    #[test]
    fn counters_balance_while_stopping_and_failures_are_paged() {
        let mut job = Job::default();
        job.status.state = FolderImportState::Running;
        job.status.matched = 100;
        job.status.processing = 8;
        job.status.processed = 25;
        job.status.duplicates = 3;
        job.status.failed = 7;
        job.failures = (0..7)
            .map(|n| ImportFailure {
                path: format!("{n}.jpg").into(),
                reason: "bad".into(),
            })
            .collect();
        assert_eq!(job.snapshot(0).queued, 60);
        assert_eq!(job.snapshot(0).errors.len(), 5);
        assert_eq!(job.snapshot(5).errors.len(), 2);
        job.status.cancel_requested = true;
        assert_eq!(job.snapshot(0).queued, 0);
        assert_eq!(job.snapshot(0).canceled, 60);
        job.finish(None);
        let result = job.snapshot(0);
        assert_eq!(result.state, FolderImportState::Canceled);
        assert_eq!(result.canceled, 68);
        assert_eq!(result.processing, 0);
        assert_eq!(result.retryable, 7);
        assert_eq!(result.current_file, None);
    }

    #[test]
    fn last_failure_report_survives_restart_and_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("report.json");
        let mut job = Job::default();
        job.status.root = Some(dir.path().to_owned());
        job.status.state = FolderImportState::Failed;
        job.failures.push(ImportFailure {
            path: dir.path().join("bad.jpg"),
            reason: "invalid image".into(),
        });
        job.save_report(path.clone()).unwrap();
        let restored = Job::load_report(&path).unwrap();
        assert_eq!(restored.snapshot(0).errors[0].reason, "invalid image");
        job.failures.clear();
        job.save_report(path.clone()).unwrap();
        assert_eq!(Job::load_report(&path).unwrap().snapshot(0).retryable, 0);
    }

    #[tokio::test]
    async fn canceled_read_does_not_open_the_source() {
        let token = CancellationToken::new();
        token.cancel();
        assert!(
            workflow::read_hash(PathBuf::from("missing"), &token)
                .await
                .unwrap()
                .is_none()
        );
    }
}
