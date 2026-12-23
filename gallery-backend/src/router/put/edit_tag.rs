use std::collections::BTreeSet;
use std::sync::atomic::Ordering;

use rocket::serde::{Deserialize, json::Json};

use crate::public::db::tree::read_tags::FacetValueInfo;
use crate::public::db::tree::state::{TargetSet, TreeState};
use crate::public::db::tree::{TREE, VERSION_COUNT_TIMESTAMP};
use crate::public::db::write_behind::{DirtyOperation, WRITE_BEHIND};
use crate::public::error::{AppError, ErrorKind};
use crate::public::structure::object::next_mutation_timestamp;
use crate::router::fairing::guard_auth::GuardAuth;
use crate::router::fairing::guard_read_only_mode::GuardReadOnlyMode;
use crate::router::selection::{
    SelectionDescriptor, resolve_selection, resolved_selection_is_current,
};
use crate::router::{AppResult, GuardResult};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditTagsData {
    #[serde(default)]
    index_array: Vec<u32>,
    #[serde(default)]
    selection: Option<SelectionDescriptor>,
    add_tags_array: Vec<String>,
    remove_tags_array: Vec<String>,
    timestamp: i64,
}

#[put("/put/edit_tag", format = "json", data = "<json_data>")]
#[allow(clippy::too_many_lines)]
pub async fn edit_tag(
    auth: GuardResult<GuardAuth>,
    read_only_mode: GuardResult<GuardReadOnlyMode>,
    json_data: Json<EditTagsData>,
) -> AppResult<Json<Vec<FacetValueInfo>>> {
    let _ = auth?;
    let _ = read_only_mode?;
    let data = json_data.into_inner();
    let selection = data
        .selection
        .unwrap_or_else(|| SelectionDescriptor::explicit(data.index_array));
    let resolved =
        tokio::task::spawn_blocking(move || resolve_selection(data.timestamp, selection))
            .await
            .map_err(|error| AppError::from_err(ErrorKind::Internal, error.into()))??;

    let mut add = data.add_tags_array.into_iter().collect::<BTreeSet<_>>();
    let remove = data.remove_tags_array.into_iter().collect::<BTreeSet<_>>();
    add.retain(|tag| !remove.contains(tag));
    edit_tag_sets(
        resolved.identity_epoch,
        resolved.selection_epoch,
        vec![TagEdit {
            targets: resolved.targets,
            add,
            remove,
            require_untrashed: false,
        }],
    )
    .await?;
    Ok(Json(TREE.read_tags()))
}

pub struct TagEdit {
    pub targets: TargetSet,
    pub add: BTreeSet<String>,
    pub remove: BTreeSet<String>,
    pub require_untrashed: bool,
}

impl TagEdit {
    pub fn add_to_media(targets: TargetSet, tag: String) -> Self {
        Self {
            targets,
            add: BTreeSet::from([tag]),
            remove: BTreeSet::new(),
            require_untrashed: true,
        }
    }

    fn reservation_bytes(&self) -> usize {
        let operations = self
            .add
            .iter()
            .map(|tag| self.operation(tag, true, self.targets.clone()))
            .chain(
                self.remove
                    .iter()
                    .map(|tag| self.operation(tag, false, self.targets.clone())),
            );
        operations
            .map(|operation| operation.estimated_bytes())
            .sum::<usize>()
            + self.touch(self.targets.clone(), 0).estimated_bytes()
    }

    fn operation(&self, tag: &str, add: bool, targets: TargetSet) -> DirtyOperation {
        let (add, remove) = if add {
            (BTreeSet::from([tag.to_owned()]), BTreeSet::new())
        } else {
            (BTreeSet::new(), BTreeSet::from([tag.to_owned()]))
        };
        DirtyOperation::Tags {
            targets,
            add,
            remove,
        }
    }

    fn touch(&self, targets: TargetSet, changed_at: i64) -> DirtyOperation {
        DirtyOperation::Touch {
            targets,
            changed_at,
        }
    }

    fn operations(&self, state: &TreeState, changed_at: i64) -> Vec<DirtyOperation> {
        let universe = state.arena.capacity();
        let mut operations = Vec::with_capacity(self.add.len() + self.remove.len() + 1);
        for (add, tags) in [(true, &self.add), (false, &self.remove)] {
            for tag in tags {
                let existing = state.query.tags.get(tag);
                let targets = TargetSet::from_slot_refs(
                    self.targets.iter().filter(|slot| {
                        existing.is_some_and(|set| set.contains(slot.index())) != add
                    }),
                    universe,
                );
                if !targets.is_empty() {
                    operations.push(self.operation(tag, add, targets));
                }
            }
        }
        if !self.targets.is_empty() && (!self.require_untrashed || !operations.is_empty()) {
            operations.push(self.touch(self.targets.clone(), changed_at));
        }
        operations
    }
}

pub async fn edit_tag_sets(
    identity_epoch: u64,
    selection_epoch: u64,
    edits: Vec<TagEdit>,
) -> AppResult<()> {
    let bytes = edits.iter().map(TagEdit::reservation_bytes).sum();
    WRITE_BEHIND.reserve(bytes).await?;
    let Ok(mut state) = TREE.state.write() else {
        WRITE_BEHIND.release_reservation(bytes);
        return Err(AppError::new(
            ErrorKind::Internal,
            "tree state lock poisoned",
        ));
    };
    if edits.iter().any(|edit| {
        !resolved_selection_is_current(&state, identity_epoch, selection_epoch, &edit.targets)
            || edit.require_untrashed
                && edit
                    .targets
                    .iter()
                    .any(|slot| state.query.trashed.contains(slot.index()))
    }) {
        WRITE_BEHIND.release_reservation(bytes);
        return Err(AppError::new(
            ErrorKind::Conflict,
            "selection became stale before publication",
        ));
    }
    let universe = state.arena.capacity();
    let changed_at = next_mutation_timestamp();
    let mut reservation_left = bytes;
    for edit in edits {
        let operations = edit.operations(&state, changed_at);
        state
            .query
            .edit_tags(edit.targets.ordinals(), &edit.add, &edit.remove, universe);
        state.edit_cached_album_objects(&edit.targets, changed_at, |object| {
            object.tags.extend(edit.add.iter().cloned());
            for tag in &edit.remove {
                object.tags.remove(tag);
            }
        });
        for operation in operations {
            let reserved = operation.estimated_bytes().min(reservation_left);
            WRITE_BEHIND.enqueue_reserved(operation, reserved);
            reservation_left -= reserved;
        }
    }
    if reservation_left != 0 {
        WRITE_BEHIND.release_reservation(reservation_left);
    }
    VERSION_COUNT_TIMESTAMP.fetch_add(1, Ordering::Relaxed);
    Ok(())
}
