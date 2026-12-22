use crate::{
    operations::hash::blake3_hasher,
    public::{constant::runtime::WORKER_RAYON_POOL, error_data::handle_error},
};
use anyhow::Result;
use arrayvec::ArrayString;
use mini_executor::Task;
use std::fs::File;
use tokio_rayon::AsyncThreadPool;
use tokio_util::sync::CancellationToken;

pub struct HashTask {
    file: File,
    cancel: CancellationToken,
}

impl HashTask {
    pub fn new(file: File, cancel: CancellationToken) -> Self {
        Self { file, cancel }
    }
}

impl Task for HashTask {
    type Output = Result<Option<ArrayString<64>>>;

    async fn run(self) -> Self::Output {
        WORKER_RAYON_POOL
            .spawn_async(move || blake3_hasher(self.file, &self.cancel))
            .await
            .map_err(|err| handle_error(err.context("Failed to run hash task")))
    }
}
