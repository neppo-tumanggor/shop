//! Adaptor memori untuk uji; waktu ubah berasal dari `Clock` yang disuntikkan.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use bytes::Bytes;
use shared_kernel::{Clock, Timestamp};

use crate::key::validate_prefix;
use crate::{FileKey, FileMeta, FileStore, FileStoreError};

/// Penyimpanan berkas di memori.
pub struct MemoryFileStore {
    clock: Arc<dyn Clock>,
    files: Mutex<BTreeMap<FileKey, (Bytes, Timestamp)>>,
}

impl std::fmt::Debug for MemoryFileStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MemoryFileStore(..)")
    }
}

impl MemoryFileStore {
    /// Penyimpanan kosong yang memberi stempel waktu dari `clock`.
    #[must_use]
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            files: Mutex::new(BTreeMap::new()),
        }
    }
}

#[async_trait]
impl FileStore for MemoryFileStore {
    async fn put(&self, key: &FileKey, bytes: Bytes) -> Result<(), FileStoreError> {
        let now = self.clock.now();
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.clone(), (bytes, now));
        Ok(())
    }

    async fn get(&self, key: &FileKey) -> Result<Bytes, FileStoreError> {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
            .map(|(bytes, _)| bytes.clone())
            .ok_or(FileStoreError::NotFound)
    }

    async fn delete(&self, key: &FileKey) -> Result<(), FileStoreError> {
        self.files
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(key);
        Ok(())
    }

    async fn list(&self, prefix: &str) -> Result<Vec<FileMeta>, FileStoreError> {
        validate_prefix(prefix)?;
        let files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(files
            .iter()
            .filter(|(key, _)| key.as_str().starts_with(prefix))
            .map(|(key, (bytes, at))| FileMeta {
                key: key.clone(),
                size: bytes.len() as u64,
                modified_at: *at,
            })
            .collect())
    }

    async fn check_writable(&self) -> Result<(), FileStoreError> {
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use shared_kernel::ManualClock;
    use time::macros::datetime;

    #[tokio::test]
    async fn put_get_list_delete() {
        let clock = ManualClock::at(datetime!(2026-12-21 10:00 UTC));
        let store = MemoryFileStore::new(Arc::new(clock.clone()));
        let key = FileKey::new("catalog/images/a.jpg").unwrap();
        store.put(&key, Bytes::from_static(b"abc")).await.unwrap();
        assert_eq!(store.get(&key).await.unwrap(), Bytes::from_static(b"abc"));
        clock.advance(time::Duration::hours(1));
        let other = FileKey::new("other/b.png").unwrap();
        store.put(&other, Bytes::from_static(b"zz")).await.unwrap();
        let listed = store.list("catalog/").await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].size, 3);
        assert_eq!(listed[0].modified_at, datetime!(2026-12-21 10:00 UTC));
        assert_eq!(store.list("").await.unwrap().len(), 2);
        store.delete(&key).await.unwrap();
        store.delete(&key).await.unwrap();
        assert!(matches!(
            store.get(&key).await,
            Err(FileStoreError::NotFound)
        ));
        assert!(store.list("../").await.is_err());
        store.check_writable().await.unwrap();
        assert_eq!(format!("{store:?}"), "MemoryFileStore(..)");
    }
}
