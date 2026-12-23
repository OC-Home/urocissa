use rocket::Route;
use rocket::http::Status;
use rocket::response::status::Custom;
use rocket::serde::json::Json;
use serde::{Deserialize, Serialize};

use crate::process::location::catalog::{MapView, MediaLocation, map_view};
use crate::process::location::resources::{self, ResourceStatus};
use crate::public::db::tree::TREE;
use crate::public::error::{AppError, ErrorKind};
use crate::router::fairing::guard_auth::GuardAuth;
use crate::router::fairing::guard_read_only_mode::GuardReadOnlyMode;
use crate::router::{AppResult, GuardResult};
use crate::tasks::actor::reindex::{ReindexJobAccepted, enqueue_location_job, location_results};

const PAGE_SIZE: usize = 24;

pub fn routes() -> Vec<Route> {
    routes![
        resource_list,
        resource_start,
        resource_install,
        resource_pause,
        resource_clear_cache,
        location_start,
        location_preview,
        location_map,
        media_location
    ]
}

#[get("/get/resources/location")]
fn resource_list(auth: GuardResult<GuardAuth>) -> AppResult<Json<Vec<ResourceStatus>>> {
    let _ = auth?;
    Ok(Json(resources::statuses()))
}

#[post("/put/resources/location/<id>/start")]
fn resource_start(
    auth: GuardResult<GuardAuth>,
    read_only: GuardResult<GuardReadOnlyMode>,
    id: &str,
) -> AppResult<Custom<Json<ResourceStatus>>> {
    let _ = auth?;
    let _ = read_only?;
    check_region(id)?;
    let status = resources::start(id, false)
        .map_err(|error| AppError::from_err(ErrorKind::Conflict, error))?;
    Ok(Custom(Status::Accepted, Json(status)))
}

#[post("/put/resources/location/<id>/install")]
fn resource_install(
    auth: GuardResult<GuardAuth>,
    read_only: GuardResult<GuardReadOnlyMode>,
    id: &str,
) -> AppResult<Custom<Json<ResourceStatus>>> {
    let _ = auth?;
    let _ = read_only?;
    check_region(id)?;
    let status = resources::start(id, true)
        .map_err(|error| AppError::from_err(ErrorKind::Conflict, error))?;
    Ok(Custom(Status::Accepted, Json(status)))
}

#[post("/put/resources/location/<id>/pause")]
fn resource_pause(
    auth: GuardResult<GuardAuth>,
    read_only: GuardResult<GuardReadOnlyMode>,
    id: &str,
) -> AppResult<Json<ResourceStatus>> {
    let _ = auth?;
    let _ = read_only?;
    check_region(id)?;
    resources::pause(id)
        .map(Json)
        .map_err(|error| AppError::from_err(ErrorKind::Conflict, error))
}

#[delete("/delete/resources/location/<id>/cache")]
fn resource_clear_cache(
    auth: GuardResult<GuardAuth>,
    read_only: GuardResult<GuardReadOnlyMode>,
    id: &str,
) -> AppResult<Json<ResourceStatus>> {
    let _ = auth?;
    let _ = read_only?;
    check_region(id)?;
    resources::clear_cache(id)
        .map(Json)
        .map_err(|error| AppError::from_err(ErrorKind::Conflict, error))
}

fn check_region(id: &str) -> AppResult<()> {
    if resources::has_region(id) {
        Ok(())
    } else {
        Err(AppError::new(ErrorKind::NotFound, "地点资源不存在"))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LocationRequest {
    radius_meters: u32,
}

#[post("/put/location/jobs", format = "json", data = "<request>")]
async fn location_start(
    auth: GuardResult<GuardAuth>,
    read_only: GuardResult<GuardReadOnlyMode>,
    request: Json<LocationRequest>,
) -> AppResult<Custom<Json<ReindexJobAccepted>>> {
    let _ = auth?;
    let _ = read_only?;
    let radius = request.radius_meters;
    if radius != 0 && !(25..=5_000).contains(&radius) {
        return Err(AppError::new(
            ErrorKind::InvalidInput,
            "聚类距离必须为 0 或 25 至 5000 米",
        ));
    }
    let accepted = tokio::task::spawn_blocking(move || {
        let paths = resources::installed_paths();
        if paths.is_empty() {
            return Err(AppError::new(
                ErrorKind::Conflict,
                "请先下载至少一个地区的行政边界",
            ));
        }
        let state = TREE.state.read().map_err(|_| state_error())?;
        let targets = state.untrashed_media_targets();
        enqueue_location_job(&targets, paths, radius, state.identity_epoch())
            .ok_or_else(|| AppError::new(ErrorKind::Conflict, "已有地点任务在排队或运行"))
    })
    .await
    .map_err(|error| AppError::from_err(ErrorKind::Internal, error.into()))??;
    Ok(Custom(Status::Accepted, Json(accepted)))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LocationPreview {
    total_groups: usize,
    no_coordinates: usize,
    unmatched: usize,
    groups: Vec<ClusterPreview>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ClusterPreview {
    id: usize,
    label: String,
    count: usize,
    latitude: f64,
    longitude: f64,
    samples: Vec<MediaPreview>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaPreview {
    id: String,
    cache_version: u32,
    name: String,
}

#[get("/get/location/jobs/<id>/groups?<page>")]
fn location_preview(
    auth: GuardResult<GuardAuth>,
    id: &str,
    page: Option<usize>,
) -> AppResult<Json<LocationPreview>> {
    let _ = auth?;
    let (epoch, results) = location_results(id).ok_or_else(results_unavailable)?;
    let state = TREE.state.read().map_err(|_| state_error())?;
    if state.identity_epoch() != epoch {
        return Err(results_unavailable());
    }
    let begin = page
        .unwrap_or(1)
        .saturating_sub(1)
        .saturating_mul(PAGE_SIZE);
    let groups = results
        .clusters
        .iter()
        .enumerate()
        .skip(begin)
        .take(PAGE_SIZE)
        .map(|(id, group)| {
            let mut live = group
                .targets
                .iter()
                .filter(|slot| !state.query.trashed.contains(slot.index()))
                .filter_map(|slot| state.get(*slot));
            let samples = live
                .by_ref()
                .take(4)
                .map(|record| MediaPreview {
                    id: record.id.to_string(),
                    cache_version: record.cache_version,
                    name: record
                        .path_aliases
                        .first()
                        .and_then(|path| path.rsplit(['/', '\\']).next())
                        .unwrap_or(record.id.as_str())
                        .to_owned(),
                })
                .collect::<Vec<_>>();
            ClusterPreview {
                id,
                label: group.label.clone(),
                count: samples.len() + live.count(),
                latitude: group.center.latitude,
                longitude: group.center.longitude,
                samples,
            }
        })
        .collect();
    Ok(Json(LocationPreview {
        total_groups: results.clusters.len(),
        no_coordinates: results.no_coordinates,
        unmatched: results.unmatched,
        groups,
    }))
}

#[get("/get/location/map?<area>&<query>&<cluster>&<page>")]
async fn location_map(
    auth: GuardResult<GuardAuth>,
    area: Option<String>,
    query: Option<String>,
    cluster: Option<String>,
    page: Option<usize>,
) -> AppResult<Json<MapView>> {
    let _ = auth?;
    let view = tokio::task::spawn_blocking(move || {
        map_view(
            area.as_deref(),
            query.as_deref(),
            cluster.as_deref(),
            page.unwrap_or(1),
        )
    })
    .await
    .map_err(|error| AppError::from_err(ErrorKind::Internal, error.into()))?
    .map_err(|error| AppError::from_err(ErrorKind::Internal, error))?;
    view.map(Json)
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "未找到有媒体的地点"))
}

#[get("/get/location/media/<id>")]
async fn media_location(
    auth: GuardResult<GuardAuth>,
    id: String,
) -> AppResult<Json<Option<MediaLocation>>> {
    let _ = auth?;
    let location = tokio::task::spawn_blocking(move || TREE.store.media_location(&id))
        .await
        .map_err(|error| AppError::from_err(ErrorKind::Internal, error.into()))?
        .map_err(|error| AppError::from_err(ErrorKind::Internal, error))?;
    Ok(Json(location))
}

fn state_error() -> AppError {
    AppError::new(ErrorKind::Internal, "无法读取图库状态")
}

fn results_unavailable() -> AppError {
    AppError::new(ErrorKind::Conflict, "地点结果尚未生成或已失效，请重新运行")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::location::boundaries::write_fixture_index;
    use crate::public::constant::storage::DATA_PATH;
    use crate::public::db::tree::state::TreeState;
    use crate::public::structure::abstract_data::AbstractData;
    use crate::public::structure::object::{ObjectSchema, ObjectType};
    use crate::public::structure::video::{VideoCombined, VideoMetadata};
    use crate::router::get::get_img::thumbnail_preview;
    use crate::tasks::actor::reindex::{ReindexJobState, reindex_job_statuses};
    use std::time::Duration;

    #[tokio::test]
    async fn location_job_saves_geography_without_editing_tags() {
        const ENV: &str = "UROCISSA_LOCATION_TEST_ROOT";
        let Ok(root) = std::env::var(ENV) else {
            let root = tempfile::tempdir().unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "router::location::tests::location_job_saves_geography_without_editing_tags",
                ])
                .env(ENV, root.path())
                .status()
                .unwrap();
            assert!(status.success());
            return;
        };
        DATA_PATH.set(root.into()).unwrap();
        crate::public::structure::config::AppConfig::init();
        crate::storage::migration::prepare_storage().unwrap();
        assert!(
            location_start(
                Ok(GuardAuth),
                Ok(GuardReadOnlyMode),
                Json(LocationRequest { radius_meters: 0 })
            )
            .await
            .is_err()
        );
        write_fixture_index(
            &crate::public::constant::storage::get_data_path()
                .join("resources/china-boundaries/zhejiang.v1.bin"),
        );

        const FIRST_VIDEO: &str =
            "1111111111111111111111111111111111111111111111111111111111111111";
        const SECOND_VIDEO: &str =
            "2222222222222222222222222222222222222222222222222222222222222222";
        let records = [
            (FIRST_VIDEO, Some("+30.2000+120.2000/"), 0),
            (SECOND_VIDEO, Some("+30.2001+120.2001/"), 2),
            ("location-video-3", Some("+30.7000+120.7000/"), 0),
            ("location-video-4", Some("+32.0000+122.0000/"), 0),
            ("location-video-5", None, 0),
        ]
        .map(|(name, position, version)| {
            let id = arrayvec::ArrayString::<64>::from(name).unwrap();
            let mut metadata = VideoMetadata::new(id, 1, 1, 1, "mov".into());
            metadata.exif_vec.insert("format_name".into(), "mov".into());
            if let Some(position) = position {
                metadata
                    .exif_vec
                    .insert("TAG:location".into(), position.into());
            }
            let mut object = ObjectSchema::new(id, ObjectType::Video);
            object.cache_version = version;
            AbstractData::Video(VideoCombined { object, metadata })
        });
        let thumbnails = [
            records[0].thumbnail_path_for_version(0),
            records[1].thumbnail_path_for_version(2),
        ];
        for path in &thumbnails {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, []).unwrap();
        }
        TREE.store
            .write(|writer| -> anyhow::Result<()> {
                for record in &records {
                    writer.insert(record)?;
                }
                Ok(())
            })
            .unwrap();
        *TREE.state.write().unwrap() = TreeState::from_records(records);
        let id = location_start(
            Ok(GuardAuth),
            Ok(GuardReadOnlyMode),
            Json(LocationRequest { radius_meters: 100 }),
        )
        .await
        .unwrap()
        .1
        .into_inner()
        .job_id;
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let status = reindex_job_statuses()
                    .into_iter()
                    .find(|job| job.job_id == id)
                    .unwrap();
                if status.state.is_terminal() {
                    assert_eq!(
                        status.state,
                        ReindexJobState::Completed,
                        "{:?}",
                        status.errors
                    );
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let preview = location_preview(Ok(GuardAuth), &id, None)
            .unwrap()
            .into_inner();
        assert_eq!(
            (
                preview.total_groups,
                preview.no_coordinates,
                preview.unmatched
            ),
            (2, 1, 1)
        );
        assert_eq!(preview.groups[0].count, 2);
        assert_eq!(preview.groups[0].label, "转塘街道 · 拍摄点 1");
        let location = TREE.store.media_location(FIRST_VIDEO).unwrap().unwrap();
        assert_eq!(location.areas[0].name, "转塘街道");
        assert_eq!(location.cluster, "转塘街道 · 拍摄点 1");
        assert!(
            TREE.store
                .media_location("location-video-4")
                .unwrap()
                .is_none()
        );
        assert!(
            TREE.state
                .read()
                .unwrap()
                .query
                .tags
                .get(&preview.groups[0].label)
                .is_none()
        );
        let view = location_map(
            Ok(GuardAuth),
            Some(location.areas[0].id.clone()),
            None,
            None,
            None,
        )
        .await
        .unwrap()
        .into_inner();
        assert_eq!(view.total, 3);
        assert_eq!(view.photos.len(), 3);
        assert!(!view.areas[0].rings.is_empty());
        assert_eq!(view.clusters.len(), 2);
        for (id, version, path) in [
            (FIRST_VIDEO, 0, &thumbnails[0]),
            (SECOND_VIDEO, 2, &thumbnails[1]),
        ] {
            let photo = view.photos.iter().find(|photo| photo.id == id).unwrap();
            assert_eq!(photo.cache_version, version);
            let file = thumbnail_preview(GuardAuth, &photo.id, photo.cache_version)
                .await
                .unwrap();
            assert_eq!(file.path(), path);
        }
        let filtered = map_view(
            Some(&location.areas[0].id),
            None,
            Some(&location.cluster),
            1,
        )
        .unwrap()
        .unwrap();
        assert_eq!(filtered.total, 2);
        assert_eq!(filtered.clusters.len(), 2);
    }
}
