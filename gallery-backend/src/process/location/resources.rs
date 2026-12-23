use std::collections::HashMap;
use std::path::PathBuf;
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

fn archive_path(id: &str) -> PathBuf {
    resource_dir().join(format!("{id}.part"))
}

fn index_path(id: &str) -> PathBuf {
    resource_dir().join(format!("{id}.v1.bin"))
}

pub fn installed_paths() -> Vec<PathBuf> {
    REGIONS
        .iter()
        .map(|(id, _)| index_path(id))
        .filter(|path| path.is_file())
        .collect()
}

fn disk_status(id: &'static str, name: &'static str) -> ResourceStatus {
    let downloaded_bytes = std::fs::metadata(archive_path(id)).map_or(0, |metadata| metadata.len());
    let state = if index_path(id).is_file() {
        ResourceState::Ready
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
        total_bytes: None,
        error: None,
    }
}

pub fn statuses() -> Vec<ResourceStatus> {
    let transfers = TRANSFERS.lock().unwrap();
    REGIONS
        .iter()
        .map(|&(id, name)| {
            transfers.get(id).map_or_else(
                || disk_status(id, name),
                |transfer| transfer.lock().unwrap().status.clone(),
            )
        })
        .collect()
}

pub fn has_region(id: &str) -> bool {
    REGIONS.iter().any(|(key, _)| *key == id)
}

pub fn start(id: &str) -> Result<ResourceStatus> {
    let &(id, name) = REGIONS
        .iter()
        .find(|(key, _)| *key == id)
        .context("资源不存在")?;
    let mut transfers = TRANSFERS.lock().unwrap();
    let mut status = disk_status(id, name);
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
    status.state = ResourceState::Queued;
    let transfer = Arc::new(Mutex::new(Transfer {
        status: status.clone(),
        cancel: CancellationToken::new(),
    }));
    transfers.insert(id, Arc::clone(&transfer));
    tokio::spawn(run(id, transfer));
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

async fn run(id: &'static str, transfer: Arc<Mutex<Transfer>>) {
    let cancel = transfer.lock().unwrap().cancel.clone();
    let result = run_transfer(id, &transfer, &cancel).await;
    let mut transfer = transfer.lock().unwrap();
    match result {
        Ok(state) => transfer.status.state = state,
        Err(error) => {
            transfer.status.state = ResourceState::Failed;
            transfer.status.error = Some(format!("{error:#}"));
            transfer.status.downloaded_bytes =
                std::fs::metadata(archive_path(id)).map_or(0, |m| m.len());
        }
    }
}

async fn run_transfer(
    id: &'static str,
    transfer: &Mutex<Transfer>,
    cancel: &CancellationToken,
) -> Result<ResourceState> {
    let _slot = tokio::select! {
        () = cancel.cancelled() => return Ok(ResourceState::Paused),
        slot = DOWNLOAD_SLOTS.acquire() => slot?,
    };
    transfer.lock().unwrap().status.state = ResourceState::Downloading;
    tokio::fs::create_dir_all(resource_dir()).await?;
    let client = resource_download::client()?;
    let archive = archive_path(id);
    let base = if id == "taiwan" {
        "https://download.geofabrik.de/asia"
    } else {
        SOURCE
    };
    let outcome = resource_download::download(
        &client,
        &format!("{base}/{id}/{id}-latest-free.shp.zip"),
        &archive,
        MAX_ARCHIVE_BYTES,
        cancel,
        |downloaded, total| {
            let mut transfer = transfer.lock().unwrap();
            transfer.status.downloaded_bytes = downloaded;
            transfer.status.total_bytes = total;
        },
    )
    .await?;
    {
        let mut transfer = transfer.lock().unwrap();
        if outcome == DownloadOutcome::Paused || cancel.is_cancelled() {
            return Ok(ResourceState::Paused);
        }
        transfer.status.state = ResourceState::Installing;
    }
    let path = archive.clone();
    let installed = tokio::task::spawn_blocking(move || {
        let destination = index_path(id);
        let token = format!("location-{}", uuid::Uuid::new_v4());
        let mut publisher = ArtifactPublisher::new(token);
        let staged = publisher.stage_path(&destination)?;
        publisher.replace(staged.clone(), destination);
        build_index(&path, &staged)?;
        publisher.publish(|| Ok(()))
    })
    .await?;
    if installed.is_err() {
        // A failed archive or index must be fetched again instead of reusing the same bytes.
        resource_download::discard_checkpoint(&archive).await?;
        tokio::fs::remove_file(archive).await?;
        installed?;
    } else {
        if let Err(error) = tokio::fs::remove_file(&archive).await {
            log::warn!("无法清理地点数据下载文件 {id}: {error}");
        }
        if let Err(error) = resource_download::discard_checkpoint(&archive).await {
            log::warn!("无法清理地点数据续传记录 {id}: {error}");
        }
    }
    Ok(ResourceState::Ready)
}
