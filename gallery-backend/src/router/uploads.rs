use super::fairing::guard_read_only_mode::GuardReadOnlyMode;
use super::post::post_upload::{UploadForm, presigned_metadata, save_and_index};
use super::{AppError, AppResult, ErrorKind, GuardResult};
use crate::public::error::ResultExt;
use crate::storage::accounts::{
    Accounts, Identity,
    uploads::{NewUploadTask, UploadTask, UploadTaskDetail},
};
use rocket::data::{Data, FromData, Outcome};
use rocket::form::Form;
use rocket::serde::json::Json;
use rocket::{Request, Route, State, http::Status, response::status};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex},
};
use uuid::Uuid;

type FileSlot = (Uuid, usize);

#[derive(Clone, Default)]
pub struct UploadSlots(Arc<Mutex<HashMap<String, HashSet<FileSlot>>>>);

pub(super) struct Permit<'a> {
    slots: &'a UploadSlots,
    owner: &'a str,
    file: FileSlot,
}

impl UploadSlots {
    pub(super) fn acquire<'a>(
        &'a self,
        owner: &'a str,
        file: FileSlot,
        limit: u8,
    ) -> Option<Permit<'a>> {
        let mut slots = self.0.lock().expect("upload slots poisoned");
        let active = slots.entry(owner.to_owned()).or_default();
        if active.len() >= usize::from(limit) || !active.insert(file) {
            return None;
        }
        Some(Permit {
            slots: self,
            owner,
            file,
        })
    }
}

impl Drop for Permit<'_> {
    fn drop(&mut self) {
        let mut slots = self.slots.0.lock().expect("upload slots poisoned");
        if let Some(active) = slots.get_mut(self.owner) {
            active.remove(&self.file);
            if active.is_empty() {
                slots.remove(self.owner);
            }
        }
    }
}

pub(super) async fn db_call<T: Send + 'static>(
    accounts: &Accounts,
    work: impl FnOnce(Accounts) -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    let accounts = accounts.clone();
    tokio::task::spawn_blocking(move || work(accounts))
        .await
        .or_raise(|| (ErrorKind::Internal, "Upload database task failed"))?
}

#[derive(Serialize)]
struct UploadQueue {
    concurrency: u8,
    tasks: Vec<UploadTask>,
}

#[derive(Deserialize, Serialize)]
struct Settings {
    concurrency: u8,
}

#[derive(Deserialize)]
struct Pause {
    paused: bool,
}

#[get("/upload/tasks")]
async fn list(actor: Identity, accounts: &State<Accounts>) -> AppResult<Json<UploadQueue>> {
    let owner = actor.profile.id;
    db_call(accounts, move |db| {
        Ok(Json(UploadQueue {
            concurrency: db.upload_concurrency(&owner)?,
            tasks: db.list_upload_tasks(&owner)?,
        }))
    })
    .await
}

#[put("/upload/settings", format = "json", data = "<request>")]
async fn settings(
    actor: Identity,
    accounts: &State<Accounts>,
    request: Json<Settings>,
) -> AppResult<Json<Settings>> {
    let owner = actor.profile.id;
    db_call(accounts, move |db| {
        Ok(Json(Settings {
            concurrency: db.set_upload_concurrency(&owner, request.concurrency)?,
        }))
    })
    .await
}

#[post("/upload/tasks", format = "json", data = "<request>")]
async fn create(
    actor: Identity,
    read_only: GuardResult<GuardReadOnlyMode>,
    accounts: &State<Accounts>,
    request: Json<NewUploadTask>,
) -> AppResult<Json<UploadTask>> {
    read_only?;
    let owner = actor.profile.id;
    db_call(accounts, move |db| {
        let request = request.into_inner();
        presigned_metadata(&request.album_ids, &request.tags)?;
        db.create_upload_task(&owner, request).map(Json)
    })
    .await
}

#[get("/upload/tasks/<id>")]
async fn detail(
    actor: Identity,
    accounts: &State<Accounts>,
    id: &str,
) -> AppResult<Json<UploadTaskDetail>> {
    let id = task_id(id)?;
    let owner = actor.profile.id;
    db_call(accounts, move |db| {
        db.upload_task_detail(&owner, id).map(Json)
    })
    .await
}

#[put("/upload/tasks/<id>/paused", format = "json", data = "<request>")]
async fn pause(
    actor: Identity,
    accounts: &State<Accounts>,
    id: &str,
    request: Json<Pause>,
) -> AppResult<Json<UploadTask>> {
    let id = task_id(id)?;
    let owner = actor.profile.id;
    db_call(accounts, move |db| {
        db.set_upload_paused(&owner, id, request.paused).map(Json)
    })
    .await
}

fn task_id(id: &str) -> AppResult<Uuid> {
    Uuid::parse_str(id).or_raise(|| (ErrorKind::InvalidInput, "Invalid upload task ID"))
}

struct UploadRequest<'r>(&'r Request<'r>);

#[derive(Serialize)]
struct UploadConflict {
    message: &'static str,
}

#[derive(Responder)]
enum UploadReply {
    Done(()),
    Conflict(status::Custom<Json<UploadConflict>>),
}

impl UploadReply {
    fn conflict(message: &'static str) -> Self {
        Self::Conflict(status::Custom(
            Status::Conflict,
            Json(UploadConflict { message }),
        ))
    }
}

#[rocket::async_trait]
impl<'r> rocket::request::FromRequest<'r> for UploadRequest<'r> {
    type Error = ();

    async fn from_request(req: &'r Request<'_>) -> rocket::request::Outcome<Self, Self::Error> {
        rocket::request::Outcome::Success(Self(req))
    }
}

#[post("/upload/tasks/<id>/files/<index>", data = "<data>")]
async fn upload<'r>(
    actor: Identity,
    read_only: GuardResult<GuardReadOnlyMode>,
    accounts: &State<Accounts>,
    slots: &State<UploadSlots>,
    id: &str,
    index: usize,
    request: UploadRequest<'r>,
    data: Data<'r>,
) -> AppResult<UploadReply> {
    read_only?;
    let id = task_id(id)?;
    let owner = actor.profile.id;
    let lookup = owner.clone();
    let limit = db_call(accounts, move |db| db.upload_concurrency(&lookup)).await?;
    let Some(_permit) = slots.acquire(&owner, (id, index), limit) else {
        return Ok(UploadReply::conflict("Upload slot busy"));
    };
    let lookup = owner.clone();
    let (task, file) = db_call(accounts, move |db| db.get_upload_file(&lookup, id, index)).await?;
    if file.resume.is_some() {
        return Ok(UploadReply::conflict("Use the resumable upload endpoint"));
    }
    if file.completed {
        return Ok(UploadReply::Done(()));
    }
    if task.paused {
        return Ok(UploadReply::conflict("Upload task paused"));
    }
    let result = async {
        let Outcome::Success(form) = Form::<UploadForm<'_>>::from_data(request.0, data).await
        else {
            return Err(AppError::new(
                ErrorKind::InvalidInput,
                "Could not read uploaded file",
            ));
        };
        let mut form = form.into_inner();
        if form.files.len() != 1
            || form.files[0].len() != file.size
            || form.last_modified != [file.last_modified]
        {
            return Err(AppError::new(
                ErrorKind::InvalidInput,
                "File does not match the upload task",
            ));
        }
        save_and_index(
            &mut form.files[0],
            file.last_modified,
            presigned_metadata(&task.album_ids, &task.tags)?,
        )
        .await
    }
    .await;
    let reason = result.as_ref().err().map(|error| error.message.clone());
    let lookup = owner.clone();
    db_call(accounts, move |db| {
        db.record_upload_result(&lookup, id, index, reason)
    })
    .await?;
    result.map(UploadReply::Done)
}

pub fn routes() -> Vec<Route> {
    routes![list, settings, create, detail, pause, upload]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_are_bounded_per_account_and_prevent_duplicate_requests() {
        let slots = UploadSlots::default();
        let id = Uuid::new_v4();
        let first = slots.acquire("alice", (id, 0), 3).unwrap();
        let _second = slots.acquire("alice", (id, 1), 3).unwrap();
        assert!(slots.acquire("alice", (id, 0), 3).is_none());
        let _third = slots.acquire("alice", (id, 2), 3).unwrap();
        assert!(slots.acquire("alice", (id, 3), 3).is_none());
        let _other = slots.acquire("bob", (id, 0), 3).unwrap();
        drop(first);
        assert!(slots.acquire("alice", (id, 3), 3).is_some());
    }
}
