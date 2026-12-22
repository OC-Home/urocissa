use crate::public::db::query_snapshot::QUERY_SNAPSHOT;
use crate::public::db::tree::VERSION_COUNT_TIMESTAMP;
use crate::storage::codec;
use crate::{public::db::expire::EXPIRE, tasks::INDEX_COORDINATOR};

use crate::tasks::actor::remove_tree_snapshot::RemoveTask;
use crate::tasks::looper::reset_expire_check_timer;
use crate::tasks::queue;
use futures::{StreamExt, stream};
use mini_executor::BatchTask;
use rayon::iter::{ParallelBridge, ParallelIterator};

use log::{error, info};
use redb::{ReadableDatabase, ReadableTable, TableDefinition, TableHandle};
use std::sync::atomic::Ordering;

pub struct ExpireCheckTask;

impl BatchTask for ExpireCheckTask {
    async fn batch_run(_: Vec<Self>) {
        let timestamps = tokio::task::spawn_blocking(expire_check_task)
            .await
            .expect("cache cleanup panicked");
        // Release the query-cache write transaction before touching snapshots.
        // The snapshot database serializes writers, so one worker suffices.
        let mut removals = queue::ordered(stream::iter(timestamps), 1, |timestamp| {
            INDEX_COORDINATOR.execute_waiting(RemoveTask::new(timestamp))
        });
        while let Some(outcome) = removals.next().await {
            if let Err(error) = outcome.map_err(anyhow::Error::from).and_then(|value| value) {
                error!("Snapshot removal failed: {error}");
            }
        }
        // Reset countdown timer after task execution
        reset_expire_check_timer().await;
    }
}

fn expire_check_task() -> std::collections::BTreeSet<i64> {
    let pending = std::sync::Mutex::new(std::collections::BTreeSet::new());
    let write_txn = QUERY_SNAPSHOT.in_disk.begin_write().unwrap();

    write_txn
        .list_tables()
        .unwrap()
        .par_bridge()
        .for_each(|table_handle| {
            if let Ok(timestamp) = table_handle.name().parse::<i64>()
                && VERSION_COUNT_TIMESTAMP.load(Ordering::Relaxed) > timestamp
                && EXPIRE.expired_check(timestamp)
            {
                let binding = timestamp.to_string();
                let table_definition: TableDefinition<u64, &[u8]> = TableDefinition::new(&binding);

                let read_txn = QUERY_SNAPSHOT.in_disk.begin_read().unwrap();
                let table = read_txn.open_table(table_definition).unwrap();

                match write_txn.delete_table(table_handle) {
                    Ok(true) => {
                        info!("Delete query cache table: {timestamp}");
                        let tree_snapshot_delete_queue: Vec<_> = table
                            .iter()
                            .unwrap()
                            .par_bridge()
                            .filter_map(|result| {
                                let (_, guard) = match result {
                                    Ok(value) => value,
                                    Err(err) => {
                                        error!("Failed to read query cache entry: {err}");
                                        return None;
                                    }
                                };
                                match codec::decode::<crate::router::get::get_prefetch::Prefetch>(
                                    guard.value(),
                                ) {
                                    Ok(prefetch) => Some(prefetch.timestamp),
                                    Err(err) => {
                                        error!("Failed to decode query cache entry: {err}");
                                        None
                                    }
                                }
                            })
                            .collect();

                        pending.lock().unwrap().extend(tree_snapshot_delete_queue);
                    }
                    Ok(false) => {
                        error!("Failed to delete query cache table: {timestamp}");
                    }
                    Err(err) => {
                        error!("Failed to delete query cache table: {timestamp}, error: {err:#?}");
                    }
                }

                info!(
                    "{} items remaining in disk query cache",
                    write_txn.list_tables().unwrap().count()
                );
            }
        });

    write_txn.commit().unwrap();
    pending.into_inner().unwrap()
}
