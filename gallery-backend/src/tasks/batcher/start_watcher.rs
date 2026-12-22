use crate::public::constant::runtime::INDEX_RUNTIME;
use crate::public::media::is_valid_media_file;
use crate::public::structure::config::APP_CONFIG;
use crate::tasks::queue;
use crate::{public::error_data::handle_error, workflow::index_for_watch};
use anyhow::Result;
use futures::StreamExt;
use log::{error, info};
use mini_executor::BatchTask;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use tokio::time::{Duration, sleep};
use walkdir::WalkDir;

static IS_WATCHING: AtomicBool = AtomicBool::new(false);

static WATCHER_HANDLE: LazyLock<Mutex<Option<RecommendedWatcher>>> =
    LazyLock::new(|| Mutex::new(None));

/// The last trigger time for each path
static DEBOUNCE_POOL: LazyLock<Mutex<HashMap<PathBuf, Instant>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub struct StartWatcherTask;

impl BatchTask for StartWatcherTask {
    async fn batch_run(_: Vec<Self>) {
        if let Err(e) = start_watcher_task_internal() {
            handle_error(e);
        }
    }
}

/// Reload watcher with new paths from config
pub fn reload_watcher() {
    info!("Reloading watcher...");

    {
        let mut guard = WATCHER_HANDLE.lock().unwrap();
        *guard = None; // Drop old watcher
    }

    // Reset the flag so we can start again
    IS_WATCHING.store(false, Ordering::SeqCst);

    if let Err(e) = start_watcher_task_internal() {
        error!("Failed to reload watcher: {e}");
    }
}

/// Resolve relative paths in the config file to absolute paths
/// If `UROCISSA_PATH` is set, use it as the base, otherwise use the current working directory as the base
fn resolve_sync_paths(paths: HashSet<PathBuf>) -> HashSet<PathBuf> {
    let (base_path, append_subdir) = match std::env::var("UROCISSA_PATH") {
        Ok(p) => (PathBuf::from(p), true),
        Err(_) => (std::env::current_dir().unwrap_or_default(), false),
    };

    paths
        .into_iter()
        .map(|p| {
            if p.is_relative() {
                let mut resolved = base_path.clone();
                if append_subdir {
                    resolved.push("gallery-backend");
                }
                resolved.push(&p);
                // Try to canonicalize (normalize . and ..), fall back to resolved path
                resolved.canonicalize().unwrap_or(resolved)
            } else {
                p
            }
        })
        .collect()
}

fn start_watcher_task_internal() -> Result<()> {
    // Fast-path: already running.
    if IS_WATCHING.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    // Get raw paths from config system
    let raw_sync_paths = APP_CONFIG
        .get()
        .unwrap()
        .read()
        .unwrap()
        .public
        .sync_paths
        .clone();

    if raw_sync_paths.is_empty() {
        info!("No paths to watch");
        return Ok(());
    }

    // Resolve paths to absolute paths before watching
    let sync_paths = resolve_sync_paths(raw_sync_paths);

    // Build the watcher.
    let mut watcher = new_watcher()?;
    for path in &sync_paths {
        if path.exists() {
            watcher
                .watch(path, RecursiveMode::Recursive)
                .map_err(|e| anyhow::anyhow!("Failed to watch path {}: {e}", path.display()))?;
            info!("Watching path {}", path.display());
        } else {
            error!("Path not found, skipped: {}", path.display());
        }
    }

    // Store it globally to keep it alive.
    *WATCHER_HANDLE.lock().unwrap() = Some(watcher);
    Ok(())
}

// notify invokes the callback on a dedicated OS thread. Backpressure there
// bounds the map as well: a path occupies one slot until its quiet period ends.
static WATCH_QUEUE: LazyLock<tokio::sync::mpsc::Sender<PathBuf>> = LazyLock::new(|| {
    let (tx, paths) = queue::channel(256);
    INDEX_RUNTIME.spawn(async move {
        let mut jobs = queue::ordered(paths, *queue::CONCURRENCY, process_event);
        while jobs.next().await.is_some() {}
    });
    tx
});

async fn process_event(path: PathBuf) {
    let quiet = Duration::from_secs(1);
    loop {
        let delay = {
            let mut pool = DEBOUNCE_POOL.lock().unwrap();
            let Some(last) = pool.get(&path) else { return };
            let delay = quiet.saturating_sub(last.elapsed());
            if delay.is_zero() {
                pool.remove(&path);
            }
            delay
        };
        if delay.is_zero() {
            break;
        }
        sleep(delay).await;
    }
    if let Err(e) = index_for_watch(path, None).await {
        handle_error(e);
    }
}

fn submit_to_debounce_pool(path: PathBuf) {
    if !is_valid_media_file(&path) {
        return;
    }
    let previous = DEBOUNCE_POOL
        .lock()
        .unwrap()
        .insert(path.clone(), Instant::now());
    if previous.is_none() && WATCH_QUEUE.blocking_send(path.clone()).is_err() {
        DEBOUNCE_POOL.lock().unwrap().remove(&path);
        error!("Media watcher queue unavailable");
    }
}

fn new_watcher() -> Result<RecommendedWatcher> {
    notify::recommended_watcher(move |result: Result<Event, notify::Error>| match result {
        Ok(event) if matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_)) => {
            for path in event.paths {
                if path.is_file() {
                    submit_to_debounce_pool(path);
                } else if matches!(event.kind, EventKind::Create(_)) && path.is_dir() {
                    for entry in WalkDir::new(path)
                        .sort_by_file_name()
                        .into_iter()
                        .filter_map(Result::ok)
                    {
                        if entry.file_type().is_file() {
                            submit_to_debounce_pool(entry.into_path());
                        }
                    }
                }
            }
        }
        Ok(_) => {}
        Err(err) => {
            handle_error(anyhow::anyhow!("Watch error: {err:#?}"));
        }
    })
    .map_err(|e| anyhow::anyhow!("Failed to create watcher: {e}"))
}
