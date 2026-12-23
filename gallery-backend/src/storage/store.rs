use std::{
    ops::Bound,
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use bitcode::Buffer;
use redb::{
    Database, Durability, ReadOnlyTable, ReadableDatabase, ReadableTable, ReadableTableMetadata,
    Table, TableDefinition, TableError, WriteTransaction,
};

use super::{
    cache::{CacheClass, database_builder},
    current::{RawRecordBytes, StoredRecord},
};
use crate::process::location::catalog::MediaLocation;
use crate::public::structure::abstract_data::AbstractData;

pub(crate) const RECORDS_TABLE: TableDefinition<&str, RawRecordBytes> =
    TableDefinition::new("records");
const LOCATIONS: TableDefinition<&str, &[u8]> = TableDefinition::new("media_locations_v1");
const MEDIA_DELETIONS: TableDefinition<&str, (i64, u8)> =
    TableDefinition::new("media_deletions_v1");

#[derive(Clone, Debug)]
pub struct MediaDeletion {
    pub hash: String,
    pub deleted_at: i64,
    pub blocked: bool,
}

pub struct DataStore {
    db: Database,
    #[cfg(feature = "performance-test")]
    cache_limit_bytes: usize,
}

pub struct RecordReader {
    table: ReadOnlyTable<&'static str, RawRecordBytes>,
}

pub struct RecordIter<'a> {
    inner: redb::Range<'a, &'static str, RawRecordBytes>,
    codec: Buffer,
}

pub struct RecordValuesIter<'a> {
    inner: redb::Range<'a, &'static str, RawRecordBytes>,
    codec: Buffer,
}

#[derive(Debug)]
pub struct RecordKey(String);

#[derive(Debug)]
pub struct RecordValue(AbstractData);

impl RecordKey {
    pub fn value(&self) -> &str {
        &self.0
    }
}

impl RecordValue {
    pub fn into_value(self) -> AbstractData {
        self.0
    }
}

pub struct RecordWriter<'txn> {
    table: Table<'txn, &'static str, RawRecordBytes>,
    transaction: &'txn WriteTransaction,
    codec: Buffer,
    io_timing: RecordIoTiming,
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct RecordWriteTiming {
    pub decode: Duration,
    pub encode_insert: Duration,
    pub commit: Duration,
}

type RecordIoTiming = RecordWriteTiming;

impl DataStore {
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with_cache(path, CacheClass::Main)
    }

    pub(crate) fn open_with_cache(path: &Path, cache_class: CacheClass) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).with_context(|| {
                format!("failed to create database directory {}", parent.display())
            })?;
        }
        Ok(Self {
            db: database_builder(cache_class)
                .create(path)
                .with_context(|| format!("failed to open current database {}", path.display()))?,
            #[cfg(feature = "performance-test")]
            cache_limit_bytes: cache_class.limit_bytes(),
        })
    }

    #[cfg(feature = "performance-test")]
    pub const fn cache_limit_bytes(&self) -> usize {
        self.cache_limit_bytes
    }

    #[cfg(feature = "performance-test")]
    pub fn cache_stats(&self) -> redb::CacheStats {
        self.db.cache_stats()
    }

    pub fn initialize_empty(path: &Path) -> Result<Self> {
        let store = Self::open(path)?;
        let mut txn = store.db.begin_write()?;
        txn.set_durability(Durability::Immediate)?;
        {
            let _records = txn.open_table(RECORDS_TABLE)?;
        }
        txn.commit()?;
        Ok(store)
    }

    pub fn blocked_media<'a>(
        &self,
        keys: impl IntoIterator<Item = &'a str>,
    ) -> Result<std::collections::HashSet<&'a str>> {
        let txn = self.db.begin_read()?;
        let table = match txn.open_table(MEDIA_DELETIONS) {
            Ok(table) => table,
            Err(TableError::TableDoesNotExist(_)) => return Ok(Default::default()),
            Err(error) => return Err(error.into()),
        };
        let mut blocked = std::collections::HashSet::new();
        for key in keys {
            if table.get(key)?.is_some_and(|row| row.value().1 != 0) {
                blocked.insert(key);
            }
        }
        Ok(blocked)
    }

    pub fn media_deletion_page(
        &self,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Vec<MediaDeletion>> {
        let txn = self.db.begin_read()?;
        let table = match txn.open_table(MEDIA_DELETIONS) {
            Ok(table) => table,
            Err(TableError::TableDoesNotExist(_)) => return Ok(Vec::new()),
            Err(error) => return Err(error.into()),
        };
        let lower = after.map_or(Bound::Unbounded, Bound::Excluded);
        table
            .range::<&str>((lower, Bound::Unbounded))?
            .take(limit)
            .map(|row| {
                let (key, value) = row?;
                let (deleted_at, blocked) = value.value();
                Ok(MediaDeletion {
                    hash: key.value().to_owned(),
                    deleted_at,
                    blocked: blocked != 0,
                })
            })
            .collect()
    }

    pub fn media_import_state(&self, hash: &str) -> Result<(bool, bool)> {
        let txn = self.db.begin_read()?;
        let blocked = match txn.open_table(MEDIA_DELETIONS) {
            Ok(table) => table.get(hash)?.is_some_and(|row| row.value().1 != 0),
            Err(TableError::TableDoesNotExist(_)) => false,
            Err(error) => return Err(error.into()),
        };
        let exists = !blocked && txn.open_table(RECORDS_TABLE)?.get(hash)?.is_some();
        Ok((blocked, exists))
    }

    pub fn read<R, E>(
        &self,
        operation: impl FnOnce(&RecordReader) -> std::result::Result<R, E>,
    ) -> std::result::Result<R, E>
    where
        E: From<anyhow::Error>,
    {
        let txn = self
            .db
            .begin_read()
            .map_err(anyhow::Error::from)
            .map_err(E::from)?;
        let table = txn
            .open_table(RECORDS_TABLE)
            .map_err(anyhow::Error::from)
            .map_err(E::from)?;
        operation(&RecordReader { table })
    }

    pub fn reader(&self) -> Result<RecordReader> {
        let txn = self.db.begin_read()?;
        let table = txn.open_table(RECORDS_TABLE)?;
        Ok(RecordReader { table })
    }

    /// Return redb's authoritative O(1) record count without decoding records.
    pub fn record_count(&self) -> Result<u64> {
        self.read(RecordReader::len)
    }

    pub fn write<R, E>(
        &self,
        operation: impl FnOnce(&mut RecordWriter<'_>) -> std::result::Result<R, E>,
    ) -> std::result::Result<R, E>
    where
        E: From<anyhow::Error>,
    {
        self.write_with_durability(Durability::Immediate, operation)
    }

    pub fn write_with_durability<R, E>(
        &self,
        durability: Durability,
        operation: impl FnOnce(&mut RecordWriter<'_>) -> std::result::Result<R, E>,
    ) -> std::result::Result<R, E>
    where
        E: From<anyhow::Error>,
    {
        let mut txn = self
            .db
            .begin_write()
            .map_err(anyhow::Error::from)
            .map_err(E::from)?;
        txn.set_durability(durability)
            .map_err(anyhow::Error::from)
            .map_err(E::from)?;
        let table = txn
            .open_table(RECORDS_TABLE)
            .map_err(anyhow::Error::from)
            .map_err(E::from)?;
        let mut writer = RecordWriter {
            table,
            transaction: &txn,
            codec: Buffer::new(),
            io_timing: RecordIoTiming::default(),
        };
        let result = operation(&mut writer)?;
        drop(writer);
        txn.commit().map_err(anyhow::Error::from).map_err(E::from)?;
        Ok(result)
    }

    pub(crate) fn write_profiled<R, E>(
        &self,
        operation: impl FnOnce(&mut RecordWriter<'_>) -> std::result::Result<R, E>,
    ) -> std::result::Result<(R, RecordWriteTiming), E>
    where
        E: From<anyhow::Error>,
    {
        let mut txn = self
            .db
            .begin_write()
            .map_err(anyhow::Error::from)
            .map_err(E::from)?;
        txn.set_durability(Durability::Immediate)
            .map_err(anyhow::Error::from)
            .map_err(E::from)?;
        let table = txn
            .open_table(RECORDS_TABLE)
            .map_err(anyhow::Error::from)
            .map_err(E::from)?;
        let mut writer = RecordWriter {
            table,
            transaction: &txn,
            codec: Buffer::new(),
            io_timing: RecordIoTiming::default(),
        };
        let result = operation(&mut writer)?;
        let mut timing = writer.io_timing;
        drop(writer);
        let commit_started = Instant::now();
        txn.commit().map_err(anyhow::Error::from).map_err(E::from)?;
        timing.commit = commit_started.elapsed();
        Ok((result, timing))
    }

    pub fn save_locations<'a>(
        &self,
        locations: impl IntoIterator<Item = (&'a str, MediaLocation)>,
    ) -> Result<()> {
        let transaction = self.db.begin_write()?;
        {
            let records = transaction.open_table(RECORDS_TABLE)?;
            let mut table = transaction.open_table(LOCATIONS)?;
            let mut codec = Buffer::new();
            for (id, location) in locations {
                if records.get(id)?.is_some() {
                    table.insert(id, codec.encode(&location))?;
                }
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn visit_locations(&self, mut visit: impl FnMut(&str, MediaLocation)) -> Result<()> {
        let transaction = self.db.begin_read()?;
        let table = match transaction.open_table(LOCATIONS) {
            Ok(table) => table,
            Err(TableError::TableDoesNotExist(_)) => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        let mut codec = Buffer::new();
        for row in table.iter()? {
            let (id, value) = row?;
            visit(id.value(), codec.decode(value.value())?);
        }
        Ok(())
    }

    pub fn media_location(&self, id: &str) -> Result<Option<MediaLocation>> {
        let transaction = self.db.begin_read()?;
        let table = match transaction.open_table(LOCATIONS) {
            Ok(table) => table,
            Err(TableError::TableDoesNotExist(_)) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        table
            .get(id)?
            .map(|value| bitcode::decode(value.value()).map_err(Into::into))
            .transpose()
    }

    /// Persist all preceding `Durability::None` migration commits.
    pub fn sync(&self) -> Result<()> {
        let mut txn = self.db.begin_write()?;
        txn.set_durability(Durability::Immediate)?;
        {
            let _records = txn.open_table(RECORDS_TABLE)?;
        }
        txn.commit()?;
        Ok(())
    }
}

impl RecordReader {
    pub fn len(&self) -> Result<u64> {
        Ok(self.table.len()?)
    }

    pub fn get(&self, key: &str) -> Result<Option<RecordValue>> {
        let Some(value) = self.table.get(key)? else {
            return Ok(None);
        };
        let value = bitcode::decode::<StoredRecord>(value.value())
            .map_err(|error| anyhow!("failed to decode stored record {key}: {error}"))?
            .into_domain()
            .with_context(|| format!("failed to convert stored record {key}"))?;
        Ok(Some(RecordValue(value)))
    }

    #[allow(clippy::iter_not_returning_iterator)]
    pub fn iter(&self) -> Result<RecordIter<'_>> {
        Ok(RecordIter {
            inner: self.table.iter()?,
            codec: Buffer::new(),
        })
    }

    /// Iterate decoded values without allocating an owned key for every row.
    ///
    /// The borrowed Redb key remains available while decoding so corrupt
    /// payload and conversion errors still identify the exact record.
    #[allow(clippy::iter_not_returning_iterator)]
    pub fn values(&self) -> Result<RecordValuesIter<'_>> {
        Ok(RecordValuesIter {
            inner: self.table.iter()?,
            codec: Buffer::new(),
        })
    }
}

impl Iterator for RecordIter<'_> {
    type Item = Result<(RecordKey, RecordValue)>;

    fn next(&mut self) -> Option<Self::Item> {
        let entry = self.inner.next()?;
        Some(self.decode_entry(entry))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl DoubleEndedIterator for RecordIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let entry = self.inner.next_back()?;
        Some(self.decode_entry(entry))
    }
}

impl RecordIter<'_> {
    fn decode_entry(
        &mut self,
        entry: redb::Result<(
            redb::AccessGuard<'_, &'static str>,
            redb::AccessGuard<'_, RawRecordBytes>,
        )>,
    ) -> Result<(RecordKey, RecordValue)> {
        let (key, value) = entry?;
        let key = key.value().to_owned();
        let value = self
            .codec
            .decode::<StoredRecord>(value.value())
            .map_err(|error| anyhow!("failed to decode stored record {key}: {error}"))?
            .into_domain()
            .with_context(|| format!("failed to convert stored record {key}"))?;
        Ok((RecordKey(key), RecordValue(value)))
    }
}

impl Iterator for RecordValuesIter<'_> {
    type Item = Result<RecordValue>;

    fn next(&mut self) -> Option<Self::Item> {
        let entry = self.inner.next()?;
        Some(self.decode_entry(entry))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl DoubleEndedIterator for RecordValuesIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        let entry = self.inner.next_back()?;
        Some(self.decode_entry(entry))
    }
}

impl RecordValuesIter<'_> {
    fn decode_entry(
        &mut self,
        entry: redb::Result<(
            redb::AccessGuard<'_, &'static str>,
            redb::AccessGuard<'_, RawRecordBytes>,
        )>,
    ) -> Result<RecordValue> {
        let (key, value) = entry?;
        let key = key.value();
        let value = self
            .codec
            .decode::<StoredRecord>(value.value())
            .map_err(|error| anyhow!("failed to decode stored record {key}: {error}"))?
            .into_domain()
            .with_context(|| format!("failed to convert stored record {key}"))?;
        Ok(RecordValue(value))
    }
}

impl RecordWriter<'_> {
    pub fn record_media_deletion(&mut self, key: &str, deleted_at: i64) -> Result<()> {
        self.transaction
            .open_table(MEDIA_DELETIONS)?
            .insert(key, (deleted_at, 1))?;
        Ok(())
    }

    pub fn import_media_deletion(&mut self, key: &str, deleted_at: i64) -> Result<bool> {
        let mut table = self.transaction.open_table(MEDIA_DELETIONS)?;
        if table.get(key)?.is_some() {
            return Ok(false);
        }
        table.insert(key, (deleted_at, 1))?;
        Ok(true)
    }

    pub fn allow_deleted_media(&mut self, key: &str, expected_deleted_at: i64) -> Result<bool> {
        let mut table = self.transaction.open_table(MEDIA_DELETIONS)?;
        let Some((deleted_at, _)) = table.get(key)?.map(|row| row.value()) else {
            return Ok(false);
        };
        if deleted_at != expected_deleted_at {
            return Ok(false);
        }
        table.insert(key, (deleted_at, 0))?;
        Ok(true)
    }

    pub fn get(&mut self, key: &str) -> Result<Option<RecordValue>> {
        self.get_stored(key)?
            .map(StoredRecord::into_domain)
            .transpose()
            .with_context(|| format!("failed to convert stored record {key}"))
            .map(|value| value.map(RecordValue))
    }

    pub fn get_stored(&mut self, key: &str) -> Result<Option<StoredRecord>> {
        let Some(value) = self.table.get(key)? else {
            return Ok(None);
        };
        let value = self
            .codec
            .decode::<StoredRecord>(value.value())
            .map_err(|error| anyhow!("failed to decode stored record {key}: {error}"))?;
        Ok(Some(value))
    }

    pub(crate) fn get_stored_profiled(&mut self, key: &str) -> Result<Option<StoredRecord>> {
        let started = Instant::now();
        let result = self.get_stored(key);
        self.io_timing.decode = self.io_timing.decode.saturating_add(started.elapsed());
        result
    }

    pub fn insert(&mut self, value: &AbstractData) -> Result<()> {
        let key = value.hash();
        let stored = StoredRecord::from(value);
        self.insert_stored_at(key.as_str(), stored)
    }

    #[cfg(feature = "performance-test")]
    pub fn insert_owned(&mut self, value: AbstractData) -> Result<()> {
        let key = value.hash();
        self.insert_stored_at(key.as_str(), StoredRecord::from(value))
    }

    #[cfg(all(test, feature = "performance-test"))]
    pub fn insert_at(&mut self, key: &str, value: &AbstractData) -> Result<()> {
        if value.hash().as_str() != key {
            return Err(anyhow!(
                "record key {key} does not match record id {}",
                value.hash()
            ));
        }
        self.insert_stored_at(key, StoredRecord::from(value))
    }

    pub fn insert_at_owned(&mut self, key: &str, value: AbstractData) -> Result<()> {
        if value.hash().as_str() != key {
            return Err(anyhow!(
                "record key {key} does not match record id {}",
                value.hash()
            ));
        }
        self.insert_stored_at(key, StoredRecord::from(value))
    }

    // Ownership is intentional: write callers transfer the converted record
    // instead of retaining it or cloning its dynamic fields.
    #[allow(clippy::needless_pass_by_value)]
    pub fn insert_stored_at(&mut self, key: &str, value: StoredRecord) -> Result<()> {
        if value.id() != key {
            return Err(anyhow!(
                "record key {key} does not match stored record id {}",
                value.id()
            ));
        }
        let bytes = self.codec.encode(&value);
        self.table.insert(key, bytes)?;
        Ok(())
    }

    pub(crate) fn insert_stored_at_profiled(
        &mut self,
        key: &str,
        value: StoredRecord,
    ) -> Result<()> {
        let started = Instant::now();
        let result = self.insert_stored_at(key, value);
        self.io_timing.encode_insert = self
            .io_timing
            .encode_insert
            .saturating_add(started.elapsed());
        result
    }

    pub fn remove(&mut self, key: &str) -> Result<()> {
        if self.table.remove(key)?.is_some() {
            self.transaction.open_table(LOCATIONS)?.remove(key)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, HashSet};

    use arrayvec::ArrayString;
    use redb::{ReadableDatabase, TableDefinition};

    use super::*;
    use crate::storage::v6::{V6ImageCombined, V6ImageMetadata, V6ObjectSchema, V6ObjectType};

    fn fixture(id: &str, description_len: usize) -> StoredRecord {
        let id = ArrayString::<64>::from(id).unwrap();
        crate::storage::v6::V6AbstractData::Image(V6ImageCombined {
            object: V6ObjectSchema {
                id,
                obj_type: V6ObjectType::Image,
                pending: false,
                thumbhash: Some(vec![1, 2, 3, 4]),
                cache_version: 7,
                description: Some("x".repeat(description_len)),
                tags: HashSet::from(["storage-test".to_owned()]),
                is_favorite: true,
                is_archived: false,
                is_trashed: false,
                update_at: 123,
            },
            metadata: V6ImageMetadata {
                id,
                size: 456,
                width: 10,
                height: 20,
                ext: "webp".to_owned(),
                phash: Some(vec![5, 6, 7]),
                albums: HashSet::new(),
                exif_vec: BTreeMap::new(),
                alias: Vec::new(),
            },
        })
        .into()
    }

    #[test]
    fn media_deletion_survives_restart_and_rollback_and_keeps_allowed_history() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("deletions.redb");
        let hash = "a".repeat(64);
        let other = "b".repeat(64);
        let store = DataStore::initialize_empty(&path)?;
        assert!(store.blocked_media([hash.as_str()])?.is_empty());
        store.write(|writer| writer.insert_stored_at(&hash, fixture(&hash, 0)))?;
        assert_eq!(store.media_import_state(&hash)?, (false, true));

        let rejected = store.write(|writer| -> Result<()> {
            writer.record_media_deletion(&hash, 101)?;
            writer.remove(&hash)?;
            anyhow::bail!("abort the transaction")
        });
        assert!(rejected.is_err());
        assert_eq!(store.media_import_state(&hash)?, (false, true));

        store.write(|writer| -> Result<()> {
            writer.record_media_deletion(&hash, 102)?;
            writer.remove(&hash)?;
            assert!(writer.import_media_deletion(&other, 99)?);
            assert!(!writer.import_media_deletion(&hash, 98)?);
            Ok(())
        })?;
        drop(store);
        let store = DataStore::open(&path)?;
        assert_eq!(store.media_import_state(&hash)?, (true, false));
        assert_eq!(
            store.blocked_media([hash.as_str(), other.as_str()])?.len(),
            2
        );
        let second_page = store.media_deletion_page(Some(&hash), 1)?;
        assert_eq!(second_page[0].hash, other);

        assert!(!store.write(|writer| writer.allow_deleted_media(&hash, 101))?);
        assert!(store.write(|writer| writer.allow_deleted_media(&hash, 102))?);
        assert_eq!(store.media_import_state(&hash)?, (false, false));
        let history = store.media_deletion_page(None, 1)?;
        assert_eq!(history[0].deleted_at, 102);
        assert!(!history[0].blocked);
        Ok(())
    }

    #[test]
    fn raw_reader_opens_table_written_with_typed_current_value() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("typed.redb");
        let expected = fixture("typed-record", 8);
        {
            let database = Database::create(&path)?;
            let transaction = database.begin_write()?;
            {
                let definition = TableDefinition::<&str, StoredRecord>::new("records");
                let mut table = transaction.open_table(definition)?;
                table.insert(expected.id(), expected.clone())?;
            }
            transaction.commit()?;
        }

        let store = DataStore::open(&path)?;
        let actual = store
            .reader()?
            .get(expected.id())?
            .expect("typed record")
            .into_value();
        assert_eq!(StoredRecord::from(actual), expected);
        Ok(())
    }

    #[test]
    fn typed_reader_opens_table_written_through_raw_store() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("raw.redb");
        let expected = fixture("raw-record", 32);
        {
            let store = DataStore::initialize_empty(&path)?;
            store.write(|writer| writer.insert_stored_at(expected.id(), expected.clone()))?;
        }

        let database = Database::open(&path)?;
        let transaction = database.begin_read()?;
        let definition = TableDefinition::<&str, StoredRecord>::new("records");
        let table = transaction.open_table(definition)?;
        assert_eq!(table.get(expected.id())?.unwrap().value(), expected);
        Ok(())
    }

    #[test]
    fn writer_reuses_codec_across_different_record_sizes() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("sizes.redb");
        let small = fixture("small-record", 1);
        let large = fixture("large-record", 16 * 1024);
        let store = DataStore::initialize_empty(&path)?;
        store.write(|writer| {
            writer.insert_stored_at(small.id(), small.clone())?;
            writer.insert_stored_at(large.id(), large.clone())?;
            writer.insert_stored_at(small.id(), small.clone())?;
            Ok::<(), anyhow::Error>(())
        })?;

        let reader = store.reader()?;
        assert_eq!(
            StoredRecord::from(reader.get(small.id())?.unwrap().into_value()),
            small
        );
        assert_eq!(
            StoredRecord::from(reader.get(large.id())?.unwrap().into_value()),
            large
        );
        Ok(())
    }

    #[test]
    fn values_iterator_matches_keyed_iterator_without_losing_order() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("values.redb");
        let first = fixture("a-values-record", 4);
        let second = fixture("b-values-record", 64);
        let store = DataStore::initialize_empty(&path)?;
        store.write(|writer| {
            writer.insert_stored_at(first.id(), first.clone())?;
            writer.insert_stored_at(second.id(), second.clone())?;
            Ok::<(), anyhow::Error>(())
        })?;

        let reader = store.reader()?;
        let keyed = reader
            .iter()?
            .map(|entry| {
                let (key, value) = entry?;
                Ok::<_, anyhow::Error>((
                    key.value().to_owned(),
                    StoredRecord::from(value.into_value()),
                ))
            })
            .collect::<Result<Vec<_>>>()?;
        let values = reader
            .values()?
            .map(|entry| entry.map(RecordValue::into_value).map(StoredRecord::from))
            .collect::<Result<Vec<_>>>()?;

        assert_eq!(
            keyed
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            vec![first.id(), second.id()]
        );
        assert_eq!(
            keyed
                .into_iter()
                .map(|(_, value)| value)
                .collect::<Vec<_>>(),
            values
        );
        Ok(())
    }

    #[test]
    fn corrupt_raw_payload_returns_contextual_decode_error() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("corrupt.redb");
        let store = DataStore::initialize_empty(&path)?;
        let transaction = store.db.begin_write()?;
        {
            let mut table = transaction.open_table(RECORDS_TABLE)?;
            table.insert("corrupt-record", &[u8::MAX][..])?;
        }
        transaction.commit()?;

        let error = store
            .reader()?
            .get("corrupt-record")
            .expect_err("corrupt payload must fail");
        assert!(error.to_string().contains("corrupt-record"));
        let error = store
            .reader()?
            .values()?
            .next()
            .expect("corrupt row")
            .expect_err("corrupt payload must fail");
        assert!(error.to_string().contains("corrupt-record"));
        Ok(())
    }

    #[test]
    fn owned_insert_validates_key_and_rolls_back_on_error() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("rollback.redb");
        let store = DataStore::initialize_empty(&path)?;
        let record = fixture("rollback-record", 8);

        let mismatch =
            store.write(|writer| writer.insert_stored_at("different-key", record.clone()));
        assert!(mismatch.is_err());
        assert_eq!(store.record_count()?, 0);

        let rollback = store.write(|writer| {
            writer.insert_stored_at(record.id(), record.clone())?;
            Err::<(), _>(anyhow!("abort transaction"))
        });
        assert!(rollback.is_err());
        assert_eq!(store.record_count()?, 0);
        Ok(())
    }

    #[cfg(feature = "performance-test")]
    #[test]
    #[ignore = "local current codec allocation microbenchmark"]
    #[allow(clippy::too_many_lines)]
    fn raw_reusable_codec_microbench_beats_typed_value_reference() -> Result<()> {
        use std::hint::black_box;

        const RECORDS: usize = 20_000;
        const SAMPLES: usize = 9;

        fn median(mut samples: Vec<Duration>) -> Duration {
            samples.sort_unstable();
            samples[samples.len() / 2]
        }

        fn legacy_insert(path: &Path, records: &[StoredRecord]) -> Result<Duration> {
            let database = Database::create(path)?;
            let started = Instant::now();
            let mut transaction = database.begin_write()?;
            transaction.set_durability(Durability::None)?;
            {
                let definition = TableDefinition::<&str, StoredRecord>::new("records");
                let mut table = transaction.open_table(definition)?;
                for record in records {
                    table.insert(record.id(), record.clone())?;
                }
            }
            transaction.commit()?;
            Ok(started.elapsed())
        }

        fn reusable_insert(path: &Path, records: &[StoredRecord]) -> Result<Duration> {
            let store = DataStore::initialize_empty(path)?;
            let started = Instant::now();
            store.write_with_durability(Durability::None, |writer| {
                for record in records {
                    writer.insert_stored_at(record.id(), record.clone())?;
                }
                Ok::<(), anyhow::Error>(())
            })?;
            Ok(started.elapsed())
        }

        fn legacy_scan(path: &Path) -> Result<Duration> {
            let database = Database::open(path)?;
            let transaction = database.begin_read()?;
            let definition = TableDefinition::<&str, StoredRecord>::new("records");
            let table = transaction.open_table(definition)?;
            let started = Instant::now();
            for entry in table.iter()? {
                let (_, value) = entry?;
                black_box(value.value().into_domain()?);
            }
            Ok(started.elapsed())
        }

        fn reusable_scan(path: &Path) -> Result<Duration> {
            let store = DataStore::open(path)?;
            let reader = store.reader()?;
            let started = Instant::now();
            for entry in reader.iter()? {
                black_box(entry?.1.into_value());
            }
            Ok(started.elapsed())
        }

        let directory = tempfile::tempdir()?;
        let records = (0..RECORDS)
            .map(|index| {
                StoredRecord::from(AbstractData::generate_performance_data(
                    index as u64,
                    20_260_718,
                ))
            })
            .collect::<Vec<_>>();

        legacy_insert(&directory.path().join("insert-warm-legacy.redb"), &records)?;
        reusable_insert(
            &directory.path().join("insert-warm-reusable.redb"),
            &records,
        )?;

        let mut legacy_insert_samples = Vec::with_capacity(SAMPLES);
        let mut reusable_insert_samples = Vec::with_capacity(SAMPLES);
        for sample in 0..SAMPLES {
            if sample.is_multiple_of(2) {
                legacy_insert_samples.push(legacy_insert(
                    &directory
                        .path()
                        .join(format!("insert-{sample}-legacy.redb")),
                    &records,
                )?);
                reusable_insert_samples.push(reusable_insert(
                    &directory
                        .path()
                        .join(format!("insert-{sample}-reusable.redb")),
                    &records,
                )?);
            } else {
                reusable_insert_samples.push(reusable_insert(
                    &directory
                        .path()
                        .join(format!("insert-{sample}-reusable.redb")),
                    &records,
                )?);
                legacy_insert_samples.push(legacy_insert(
                    &directory
                        .path()
                        .join(format!("insert-{sample}-legacy.redb")),
                    &records,
                )?);
            }
        }

        let scan_path = directory.path().join("scan.redb");
        reusable_insert(&scan_path, &records)?;
        black_box(legacy_scan(&scan_path)?);
        black_box(reusable_scan(&scan_path)?);
        let mut legacy_scan_samples = Vec::with_capacity(SAMPLES);
        let mut reusable_scan_samples = Vec::with_capacity(SAMPLES);
        for sample in 0..SAMPLES {
            if sample.is_multiple_of(2) {
                legacy_scan_samples.push(legacy_scan(&scan_path)?);
                reusable_scan_samples.push(reusable_scan(&scan_path)?);
            } else {
                reusable_scan_samples.push(reusable_scan(&scan_path)?);
                legacy_scan_samples.push(legacy_scan(&scan_path)?);
            }
        }

        let legacy_insert_median = median(legacy_insert_samples);
        let reusable_insert_median = median(reusable_insert_samples);
        let legacy_scan_median = median(legacy_scan_samples);
        let reusable_scan_median = median(reusable_scan_samples);
        eprintln!(
            "Current codec microbench: insert legacy={legacy_insert_median:?} reusable={reusable_insert_median:?}; \
             scan legacy={legacy_scan_median:?} reusable={reusable_scan_median:?}"
        );
        assert!(
            reusable_insert_median.as_secs_f64() <= legacy_insert_median.as_secs_f64() * 0.85,
            "reusable encode+insert missed the 15% target"
        );
        assert!(
            reusable_scan_median.as_secs_f64() <= legacy_scan_median.as_secs_f64() * 0.95,
            "reusable decode scan missed the 5% target"
        );
        Ok(())
    }
}
