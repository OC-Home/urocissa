use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use anyhow::{Context, Result};
use bitcode::{Decode, Encode};
use serde::Serialize;

use crate::public::db::tree::{TREE, state::CacheRecord};
use crate::public::structure::object::ObjectType;

use super::boundaries::BoundaryIndex;
use super::clusters::{LocatedMedia, LocationCluster};
use super::coordinates::Coordinates;
use super::resources::installed_paths;

#[derive(Debug, Clone, Encode, Decode, Serialize, PartialEq, Eq)]
pub struct Area {
    pub id: String,
    pub name: String,
    pub level: u8,
}

#[derive(Debug, Encode, Decode, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaLocation {
    pub coordinates: Coordinates,
    pub areas: Vec<Area>,
    pub cluster: String,
}

pub fn save_locations(media: &[LocatedMedia], clusters: &[LocationCluster]) -> Result<()> {
    let labels = clusters
        .iter()
        .flat_map(|cluster| {
            cluster
                .targets
                .iter()
                .map(|slot| (*slot, cluster.label.as_str()))
        })
        .collect::<HashMap<_, _>>();
    TREE.store.save_locations(media.iter().map(|item| {
        (
            item.object_id.as_str(),
            MediaLocation {
                coordinates: item.coordinates,
                areas: item.place.areas.clone(),
                cluster: labels[&item.slot].to_owned(),
            },
        )
    }))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapArea {
    #[serde(flatten)]
    pub area: Area,
    pub count: usize,
    pub center: Coordinates,
    pub rings: Vec<Vec<[f64; 2]>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapPhoto {
    pub id: String,
    pub cache_version: u32,
    pub name: String,
    pub media_type: &'static str,
    pub coordinates: Coordinates,
}

impl MapPhoto {
    fn new(record: &CacheRecord, coordinates: Coordinates) -> Self {
        Self {
            id: record.id.to_string(),
            cache_version: record.cache_version,
            name: record
                .path_aliases
                .first()
                .and_then(|path| path.rsplit(['/', '\\']).next())
                .unwrap_or(record.id.as_str())
                .to_owned(),
            media_type: if record.object_type == ObjectType::Video {
                "video"
            } else {
                "image"
            },
            coordinates,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapView {
    pub path: Vec<Area>,
    pub areas: Vec<MapArea>,
    pub total: usize,
    pub photo_page_size: usize,
    pub photos: Vec<MapPhoto>,
    pub clusters: Vec<String>,
}

const PHOTO_PAGE_SIZE: usize = 30;
const MAX_AREAS: usize = 250;

pub fn map_view(
    selected: Option<&str>,
    query: Option<&str>,
    selected_cluster: Option<&str>,
    page: usize,
) -> Result<Option<MapView>> {
    let query = query.unwrap_or_default().trim().to_lowercase();
    let mut selection = None;
    let mut summaries = BTreeMap::<String, MapArea>::new();
    let mut photos = Vec::new();
    let mut clusters = BTreeSet::new();
    {
        let state = TREE
            .state
            .read()
            .map_err(|_| anyhow::anyhow!("图库索引不可用"))?;
        TREE.store.visit_locations(|id, location| {
            let Some(slot) = state.find(id) else { return };
            let Some(record) = state
                .get(slot)
                .filter(|_| !state.query.trashed.contains(slot.index()))
            else {
                return;
            };
            let level = if let Some(selected) = selected {
                let Some(index) = location.areas.iter().position(|area| area.id == selected) else {
                    return;
                };
                selection.get_or_insert_with(|| {
                    (location.areas[..=index].to_vec(), location.coordinates)
                });
                index + 1
            } else {
                0
            };
            if !query.is_empty()
                && !location
                    .areas
                    .iter()
                    .any(|area| area.name.to_lowercase().contains(&query))
            {
                return;
            }
            if selected.is_some() {
                let visible = selected_cluster.is_none_or(|cluster| cluster == location.cluster);
                clusters.insert(location.cluster);
                if !visible {
                    return;
                }
            }
            // A search from the overview exposes the matching level directly.
            let child = if !query.is_empty() && selected.is_none() {
                location
                    .areas
                    .iter()
                    .find(|area| area.name.to_lowercase().contains(&query))
            } else {
                location.areas.get(level)
            };
            if let Some(area) = child {
                let entry = summaries.entry(area.id.clone()).or_insert_with(|| MapArea {
                    area: area.clone(),
                    count: 0,
                    center: location.coordinates,
                    rings: Vec::new(),
                });
                entry.count += 1;
            }
            if selected.is_some() || !query.is_empty() {
                photos.push((
                    record.timestamp,
                    slot,
                    record.id.clone(),
                    location.coordinates,
                ));
            }
        })?;
    }
    if selected.is_some() && selection.is_none() {
        return Ok(None);
    }
    let total = photos.len();
    photos.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.index().cmp(&b.1.index())));
    let state = TREE
        .state
        .read()
        .map_err(|_| anyhow::anyhow!("图库索引不可用"))?;
    let photos: Vec<_> = photos
        .into_iter()
        .skip(page.saturating_sub(1).saturating_mul(PHOTO_PAGE_SIZE))
        .take(PHOTO_PAGE_SIZE)
        .filter_map(|(_, slot, id, coordinates)| {
            state
                .get(slot)
                .filter(|record| record.id == id && !state.query.trashed.contains(slot.index()))
                .map(|record| MapPhoto::new(record, coordinates))
        })
        .collect();
    drop(state);

    let mut areas = summaries.into_values().collect::<Vec<_>>();
    areas.sort_unstable_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.area.id.cmp(&b.area.id))
    });
    areas.truncate(MAX_AREAS);
    let path = selection.map_or_else(Vec::new, |(path, center)| {
        // At the last level, keep displaying the selected administrative polygon.
        if areas.is_empty()
            && let Some(area) = path.last()
        {
            areas.push(MapArea {
                area: area.clone(),
                count: total,
                center,
                rings: Vec::new(),
            });
        }
        path
    });
    let paths = installed_paths();
    if !areas.is_empty() && !paths.is_empty() {
        let index = BoundaryIndex::shared(&paths).context("无法加载地图边界")?;
        let keys = areas
            .iter()
            .map(|area| area.area.id.as_str())
            .collect::<HashSet<_>>();
        let mut outlines = index.outlines(&keys);
        for area in &mut areas {
            area.rings = outlines.remove(&area.area.id).unwrap_or_default();
        }
    }
    Ok(Some(MapView {
        path,
        areas,
        total,
        photo_page_size: PHOTO_PAGE_SIZE,
        photos,
        clusters: clusters.into_iter().collect(),
    }))
}
