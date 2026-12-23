use super::{Accounts, Strings};
use crate::public::error::{AppError, ErrorKind, OptionExt, ResultExt};
use crate::router::AppResult;
use crate::workflow::SyncBlock;
use chrono::Utc;
use redb::{ReadableDatabase, ReadableTable, TableDefinition, WriteTransaction};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

const SETTINGS: TableDefinition<&str, u8> = TableDefinition::new("upload_settings");
const TASKS: Strings = TableDefinition::new("upload_tasks");
const FILES: Strings = TableDefinition::new("upload_files");

pub const DEFAULT_CONCURRENCY: u8 = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeUpload {
    pub offset: u64,
    pub updated_at: i64,
    pub device_id: Uuid,
    pub source_revision: String,
    pub media_id: Option<String>,
    pub duplicate: bool,
    pub cancelled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skip_reason: Option<SyncBlock>,
}

impl ResumeUpload {
    pub fn finished(&self) -> bool {
        self.media_id.is_some() || self.skip_reason.is_some()
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadFile {
    pub name: String,
    pub size: u64,
    pub last_modified: u64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<ResumeUpload>,
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewUploadTask {
    pub id: Uuid,
    pub files: Vec<UploadFile>,
    #[serde(default)]
    pub album_ids: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadTask {
    pub id: Uuid,
    pub created_at: i64,
    pub total: usize,
    pub completed: usize,
    pub failed: usize,
    pub paused: bool,
    pub album_ids: Vec<String>,
    pub tags: Vec<String>,
}

#[derive(Serialize)]
pub struct UploadTaskDetail {
    pub task: UploadTask,
    pub files: Vec<UploadFile>,
}

pub(super) fn initialize(tx: &WriteTransaction) -> anyhow::Result<()> {
    tx.open_table(SETTINGS)?;
    tx.open_table(TASKS)?;
    tx.open_table(FILES)?;
    Ok(())
}

fn prefix_bounds(prefix: &str) -> (&str, String) {
    (prefix, format!("{prefix}\u{10ffff}"))
}

fn file_key(task_key: &str, index: usize) -> String {
    format!("{task_key}/{index:010}")
}

fn db_error() -> (ErrorKind, &'static str) {
    (ErrorKind::Database, "Could not access upload records")
}

fn missing_task() -> (ErrorKind, &'static str) {
    (ErrorKind::NotFound, "Upload task not found")
}

impl Accounts {
    pub fn upload_concurrency(&self, owner: &str) -> AppResult<u8> {
        let tx = self.db.begin_read().or_raise(db_error)?;
        let table = tx.open_table(SETTINGS).or_raise(db_error)?;
        Ok(table
            .get(owner)
            .or_raise(db_error)?
            .map_or(DEFAULT_CONCURRENCY, |v| v.value()))
    }

    pub fn set_upload_concurrency(&self, owner: &str, limit: u8) -> AppResult<u8> {
        if !(3..=20).contains(&limit) {
            return Err(AppError::new(
                ErrorKind::InvalidInput,
                "Upload concurrency must be between 3 and 20",
            ));
        }
        let tx = self.db.begin_write().or_raise(db_error)?;
        tx.open_table(SETTINGS)
            .or_raise(db_error)?
            .insert(owner, limit)
            .or_raise(db_error)?;
        tx.commit().or_raise(db_error)?;
        Ok(limit)
    }

    pub fn create_upload_task(&self, owner: &str, request: NewUploadTask) -> AppResult<UploadTask> {
        self.create_upload(owner, request, false)
    }

    pub fn create_resumable_upload(
        &self,
        owner: &str,
        request: NewUploadTask,
    ) -> AppResult<UploadTask> {
        self.create_upload(owner, request, true)
    }

    fn create_upload(
        &self,
        owner: &str,
        mut request: NewUploadTask,
        resumable: bool,
    ) -> AppResult<UploadTask> {
        if !resumable {
            for file in &mut request.files {
                file.resume = None;
            }
        }
        if request.files.is_empty()
            || request
                .files
                .iter()
                .any(|file| file.name.is_empty() || file.name.len() > 1024)
        {
            return Err(AppError::new(
                ErrorKind::InvalidInput,
                "Invalid upload file list",
            ));
        }
        let key = format!("{owner}/{}", request.id);
        let tx = self.db.begin_write().or_raise(db_error)?;
        let mut tasks = tx.open_table(TASKS).or_raise(db_error)?;
        if let Some(saved) = tasks.get(key.as_str()).or_raise(db_error)? {
            let task: UploadTask = serde_json::from_str(saved.value()).or_raise(db_error)?;
            if resumable {
                let files = tx.open_table(FILES).or_raise(db_error)?;
                let saved = read_file(&files, &file_key(&key, 0))?;
                let requested = &request.files[0];
                let same_source = saved
                    .resume
                    .as_ref()
                    .zip(requested.resume.as_ref())
                    .is_some_and(|(a, b)| {
                        a.device_id == b.device_id && a.source_revision == b.source_revision
                    });
                if !same_source
                    || task.album_ids != request.album_ids
                    || saved.size != requested.size
                    || saved.name != requested.name
                    || saved.last_modified != requested.last_modified
                {
                    return Err(AppError::new(
                        ErrorKind::Conflict,
                        "Upload session is for another source",
                    ));
                }
            }
            return Ok(task);
        }
        if resumable {
            let files = tx.open_table(FILES).or_raise(db_error)?;
            let prefix = format!("{owner}/");
            let (first, end) = prefix_bounds(&prefix);
            let now = Utc::now().timestamp();
            let mut reserved = 0u64;
            for entry in files.range(first..end.as_str()).or_raise(db_error)? {
                let (_, value) = entry.or_raise(db_error)?;
                let file: UploadFile = serde_json::from_str(value.value()).or_raise(db_error)?;
                if file.resume.is_some_and(|state| {
                    !state.cancelled && !state.finished() && state.updated_at + 7 * 86400 > now
                }) {
                    reserved = reserved.saturating_add(file.size);
                }
            }
            if reserved.saturating_add(request.files[0].size) > 50 * 1024 * 1024 * 1024 {
                return Err(AppError::new(
                    ErrorKind::Conflict,
                    "Account upload staging capacity reached",
                )
                .temporary());
            }
        }
        let task = UploadTask {
            id: request.id,
            created_at: Utc::now().timestamp_millis(),
            total: request.files.len(),
            completed: 0,
            failed: 0,
            paused: false,
            album_ids: request.album_ids,
            tags: request.tags,
        };
        {
            let mut files = tx.open_table(FILES).or_raise(db_error)?;
            for (index, mut file) in request.files.into_iter().enumerate() {
                file.completed = false;
                file.error = None;
                let key = file_key(&key, index);
                let value = serde_json::to_string(&file).or_raise(db_error)?;
                files
                    .insert(key.as_str(), value.as_str())
                    .or_raise(db_error)?;
            }
        }
        let value = serde_json::to_string(&task).or_raise(db_error)?;
        tasks
            .insert(key.as_str(), value.as_str())
            .or_raise(db_error)?;
        drop(tasks);
        tx.commit().or_raise(db_error)?;
        Ok(task)
    }

    pub fn list_upload_tasks(&self, owner: &str) -> AppResult<Vec<UploadTask>> {
        let prefix = format!("{owner}/");
        let (first, end) = prefix_bounds(&prefix);
        let tx = self.db.begin_read().or_raise(db_error)?;
        let table = tx.open_table(TASKS).or_raise(db_error)?;
        let mut tasks = table
            .range(first..end.as_str())
            .or_raise(db_error)?
            .map(|entry| {
                serde_json::from_str::<UploadTask>(entry.or_raise(db_error)?.1.value())
                    .or_raise(db_error)
            })
            .collect::<AppResult<Vec<_>>>()?;
        tasks.sort_unstable_by_key(|task| std::cmp::Reverse(task.created_at));
        Ok(tasks)
    }

    pub fn upload_task_detail(&self, owner: &str, id: Uuid) -> AppResult<UploadTaskDetail> {
        let key = format!("{owner}/{id}");
        let prefix = format!("{key}/");
        let (first, end) = prefix_bounds(&prefix);
        let tx = self.db.begin_read().or_raise(db_error)?;
        let tasks = tx.open_table(TASKS).or_raise(db_error)?;
        let task = read_task(&tasks, &key)?;
        let table = tx.open_table(FILES).or_raise(db_error)?;
        let files = table
            .range(first..end.as_str())
            .or_raise(db_error)?
            .map(|entry| {
                serde_json::from_str(entry.or_raise(db_error)?.1.value()).or_raise(db_error)
            })
            .collect::<AppResult<Vec<_>>>()?;
        Ok(UploadTaskDetail { task, files })
    }

    pub fn get_upload_file(
        &self,
        owner: &str,
        id: Uuid,
        index: usize,
    ) -> AppResult<(UploadTask, UploadFile)> {
        let key = format!("{owner}/{id}");
        let tx = self.db.begin_read().or_raise(db_error)?;
        let tasks = tx.open_table(TASKS).or_raise(db_error)?;
        let files = tx.open_table(FILES).or_raise(db_error)?;
        Ok((
            read_task(&tasks, &key)?,
            read_file(&files, &file_key(&key, index))?,
        ))
    }

    pub fn set_upload_paused(&self, owner: &str, id: Uuid, paused: bool) -> AppResult<UploadTask> {
        let key = format!("{owner}/{id}");
        let tx = self.db.begin_write().or_raise(db_error)?;
        let mut tasks = tx.open_table(TASKS).or_raise(db_error)?;
        let mut task = read_task(&tasks, &key)?;
        task.paused = paused;
        let value = serde_json::to_string(&task).or_raise(db_error)?;
        tasks
            .insert(key.as_str(), value.as_str())
            .or_raise(db_error)?;
        drop(tasks);
        tx.commit().or_raise(db_error)?;
        Ok(task)
    }

    pub fn update_resume(
        &self,
        owner: &str,
        id: Uuid,
        index: usize,
        resume: ResumeUpload,
    ) -> AppResult<()> {
        let task_key = format!("{owner}/{id}");
        let key = file_key(&task_key, index);
        let tx = self.db.begin_write().or_raise(db_error)?;
        let mut tasks = tx.open_table(TASKS).or_raise(db_error)?;
        let mut task = read_task(&tasks, &task_key)?;
        let mut files = tx.open_table(FILES).or_raise(db_error)?;
        let mut file = read_file(&files, &key)?;
        if file.completed {
            return Ok(());
        }
        file.completed = resume.finished();
        if file.completed {
            task.completed += 1;
            task.failed -= usize::from(file.error.take().is_some());
        }
        file.resume = Some(resume);
        files
            .insert(
                key.as_str(),
                serde_json::to_string(&file).or_raise(db_error)?.as_str(),
            )
            .or_raise(db_error)?;
        tasks
            .insert(
                task_key.as_str(),
                serde_json::to_string(&task).or_raise(db_error)?.as_str(),
            )
            .or_raise(db_error)?;
        drop(files);
        drop(tasks);
        tx.commit().or_raise(db_error)?;
        Ok(())
    }

    pub fn record_upload_result(
        &self,
        owner: &str,
        id: Uuid,
        index: usize,
        error: Option<String>,
    ) -> AppResult<UploadTask> {
        let key = format!("{owner}/{id}");
        let tx = self.db.begin_write().or_raise(db_error)?;
        let mut tasks = tx.open_table(TASKS).or_raise(db_error)?;
        let mut task = read_task(&tasks, &key)?;
        {
            let mut files = tx.open_table(FILES).or_raise(db_error)?;
            let key = file_key(&key, index);
            let mut file = read_file(&files, &key)?;
            if file.completed {
                return Ok(task);
            }
            task.failed -= usize::from(file.error.is_some());
            file.completed = error.is_none();
            file.error = error;
            task.completed += usize::from(file.completed);
            task.failed += usize::from(file.error.is_some());
            let value = serde_json::to_string(&file).or_raise(db_error)?;
            files
                .insert(key.as_str(), value.as_str())
                .or_raise(db_error)?;
        }
        let value = serde_json::to_string(&task).or_raise(db_error)?;
        tasks
            .insert(key.as_str(), value.as_str())
            .or_raise(db_error)?;
        drop(tasks);
        tx.commit().or_raise(db_error)?;
        Ok(task)
    }
}

fn read_task(
    table: &impl ReadableTable<&'static str, &'static str>,
    key: &str,
) -> AppResult<UploadTask> {
    let value = table.get(key).or_raise(db_error)?.or_raise(missing_task)?;
    serde_json::from_str(value.value()).or_raise(db_error)
}

fn read_file(
    table: &impl ReadableTable<&'static str, &'static str>,
    key: &str,
) -> AppResult<UploadFile> {
    let value = table
        .get(key)
        .or_raise(db_error)?
        .or_raise(|| (ErrorKind::NotFound, "Upload file not found"))?;
    serde_json::from_str(value.value()).or_raise(db_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tasks_and_settings_survive_reopening_and_are_scoped_to_owner() {
        let root = tempfile::tempdir().unwrap();
        let id = Uuid::new_v4();
        let account = Accounts::open(root.path(), None).unwrap();
        assert_eq!(account.upload_concurrency("alice").unwrap(), 3);
        assert_eq!(account.set_upload_concurrency("alice", 20).unwrap(), 20);
        assert!(account.set_upload_concurrency("alice", 2).is_err());
        assert!(account.set_upload_concurrency("alice", 21).is_err());
        let files = (0..2200)
            .map(|index| UploadFile {
                name: format!("{index}.jpg"),
                size: 4,
                last_modified: 100,
                completed: false,
                error: None,
                resume: None,
            })
            .collect();
        account
            .create_upload_task(
                "alice",
                NewUploadTask {
                    id,
                    files,
                    album_ids: vec!["album".to_owned()],
                    tags: vec!["sample".to_owned()],
                },
            )
            .unwrap();
        account.record_upload_result("alice", id, 8, None).unwrap();
        account.record_upload_result("alice", id, 8, None).unwrap();
        account
            .record_upload_result("alice", id, 9, Some("failed".to_owned()))
            .unwrap();
        account.set_upload_paused("alice", id, true).unwrap();
        assert!(account.list_upload_tasks("bob").unwrap().is_empty());
        assert!(account.upload_task_detail("bob", id).is_err());
        assert!(account.set_upload_paused("bob", id, false).is_err());
        assert!(account.get_upload_file("bob", id, 8).is_err());
        assert!(account.record_upload_result("bob", id, 8, None).is_err());
        assert_eq!(account.upload_concurrency("bob").unwrap(), 3);
        drop(account);

        let account = Accounts::open(root.path(), None).unwrap();
        assert_eq!(account.upload_concurrency("alice").unwrap(), 20);
        let detail = account.upload_task_detail("alice", id).unwrap();
        assert!(detail.task.paused);
        assert_eq!(detail.task.completed, 1);
        assert_eq!(detail.task.failed, 1);
        assert_eq!(detail.files.len(), 2200);
        assert_eq!(detail.files[8].name, "8.jpg");
        assert!(detail.files[8].completed);
        assert_eq!(detail.files[9].error.as_deref(), Some("failed"));
        account.set_upload_paused("alice", id, false).unwrap();
        let done = account.record_upload_result("alice", id, 9, None).unwrap();
        assert!(!done.paused);
        assert_eq!((done.completed, done.failed), (2, 0));
    }
}
