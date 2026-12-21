//! Adaptor sistem berkas lokal: tulis atomik (berkas sementara lalu `rename`), izin `0640`,
//! dan tidak pernah mengikuti tautan simbolik di bawah folder akar (SPEC-011 Requirement 6.6).

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use bytes::Bytes;
use tokio::io::AsyncWriteExt;

use crate::key::validate_prefix;
use crate::{FileKey, FileMeta, FileStore, FileStoreError};

/// Izin berkas: pemilik baca-tulis, grup baca, tanpa eksekusi.
#[cfg(unix)]
const FILE_MODE: u32 = 0o640;

/// Penyimpanan di sistem berkas lokal di bawah satu folder akar.
#[derive(Debug, Clone)]
pub struct LocalFileStore {
    root: PathBuf,
}

fn io(error: std::io::Error) -> FileStoreError {
    FileStoreError::Io(error)
}

fn refused() -> FileStoreError {
    FileStoreError::Io(std::io::Error::new(
        ErrorKind::PermissionDenied,
        "tautan simbolik atau jalur bukan folder ditolak",
    ))
}

impl LocalFileStore {
    /// Membuat adaptor dengan folder akar `root`; folder dibuat saat dibutuhkan.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Jalur berkas di bawah akar; semua folder perantara yang sudah ada diperiksa bukan
    /// tautan simbolik. Dengan `create`, folder yang belum ada dibuat.
    async fn dir_for(
        &self,
        key: &FileKey,
        create: bool,
    ) -> Result<Option<PathBuf>, FileStoreError> {
        let mut path = self.root.clone();
        if create {
            tokio::fs::create_dir_all(&path).await.map_err(io)?;
        }
        let segments: Vec<&str> = key.segments().collect();
        for segment in &segments[..segments.len().saturating_sub(1)] {
            path.push(segment);
            match tokio::fs::symlink_metadata(&path).await {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => return Err(refused()),
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    if !create {
                        return Ok(None);
                    }
                    match tokio::fs::create_dir(&path).await {
                        Ok(()) => {}
                        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                        Err(e) => return Err(io(e)),
                    }
                    let meta = tokio::fs::symlink_metadata(&path).await.map_err(io)?;
                    if !meta.is_dir() {
                        return Err(refused());
                    }
                }
                Err(e) => return Err(io(e)),
            }
        }
        Ok(Some(path))
    }

    async fn file_path(
        &self,
        key: &FileKey,
        create: bool,
    ) -> Result<Option<PathBuf>, FileStoreError> {
        let Some(mut dir) = self.dir_for(key, create).await? else {
            return Ok(None);
        };
        let name = key.segments().last().unwrap_or_default();
        dir.push(name);
        match tokio::fs::symlink_metadata(&dir).await {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => return Err(refused()),
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(io(e)),
        }
        Ok(Some(dir))
    }

    async fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        let mut options = tokio::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        options.mode(FILE_MODE);
        let mut file = options.open(path).await?;
        file.write_all(bytes).await?;
        file.flush().await?;
        file.sync_all().await
    }
}

#[async_trait]
impl FileStore for LocalFileStore {
    async fn put(&self, key: &FileKey, bytes: Bytes) -> Result<(), FileStoreError> {
        let Some(target) = self.file_path(key, true).await? else {
            return Err(refused());
        };
        let tmp = target.with_file_name(format!(".tmp-{}", uuid::Uuid::now_v7().simple()));
        if let Err(error) = Self::write_new(&tmp, &bytes).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(io(error));
        }
        if let Err(error) = tokio::fs::rename(&tmp, &target).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(io(error));
        }
        Ok(())
    }

    async fn get(&self, key: &FileKey) -> Result<Bytes, FileStoreError> {
        let Some(path) = self.file_path(key, false).await? else {
            return Err(FileStoreError::NotFound);
        };
        match tokio::fs::read(&path).await {
            Ok(data) => Ok(Bytes::from(data)),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(FileStoreError::NotFound),
            Err(e) => Err(io(e)),
        }
    }

    async fn delete(&self, key: &FileKey) -> Result<(), FileStoreError> {
        let Some(path) = self.file_path(key, false).await? else {
            return Ok(());
        };
        match tokio::fs::remove_file(&path).await {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io(e)),
        }
    }

    async fn list(&self, prefix: &str) -> Result<Vec<FileMeta>, FileStoreError> {
        validate_prefix(prefix)?;
        let start_rel = prefix.rsplit_once('/').map_or("", |(dir, _)| dir);
        let mut stack: Vec<(PathBuf, String)> = Vec::new();
        let mut start = self.root.clone();
        for segment in start_rel.split('/').filter(|s| !s.is_empty()) {
            start.push(segment);
        }
        stack.push((start, start_rel.to_owned()));
        let mut found = Vec::new();
        while let Some((dir, rel)) = stack.pop() {
            let mut entries = match tokio::fs::read_dir(&dir).await {
                Ok(entries) => entries,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(io(e)),
            };
            while let Some(entry) = entries.next_entry().await.map_err(io)? {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') {
                    continue;
                }
                let child_rel = if rel.is_empty() {
                    name.clone()
                } else {
                    format!("{rel}/{name}")
                };
                let meta = tokio::fs::symlink_metadata(entry.path())
                    .await
                    .map_err(io)?;
                if meta.is_dir() {
                    stack.push((entry.path(), child_rel));
                } else if meta.is_file() && child_rel.starts_with(prefix) {
                    let Ok(key) = FileKey::new(&child_rel) else {
                        continue;
                    };
                    let modified = meta.modified().map_err(io)?;
                    found.push(FileMeta {
                        key,
                        size: meta.len(),
                        modified_at: time::OffsetDateTime::from(modified),
                    });
                }
            }
        }
        found.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(found)
    }

    async fn check_writable(&self) -> Result<(), FileStoreError> {
        tokio::fs::create_dir_all(&self.root).await.map_err(io)?;
        let probe = self
            .root
            .join(format!(".ready-{}", uuid::Uuid::now_v7().simple()));
        let result = Self::write_new(&probe, b"ok").await;
        let _ = tokio::fs::remove_file(&probe).await;
        result.map_err(io)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn store() -> (tempfile::TempDir, LocalFileStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = LocalFileStore::new(dir.path().join("files"));
        (dir, store)
    }

    #[tokio::test]
    async fn put_get_overwrite_delete() {
        let (_dir, store) = store();
        let key = FileKey::new("catalog/images/a.jpg").unwrap();
        assert!(matches!(
            store.get(&key).await,
            Err(FileStoreError::NotFound)
        ));
        store.put(&key, Bytes::from_static(b"one")).await.unwrap();
        store.put(&key, Bytes::from_static(b"two!")).await.unwrap();
        assert_eq!(store.get(&key).await.unwrap(), Bytes::from_static(b"two!"));
        store.delete(&key).await.unwrap();
        store.delete(&key).await.unwrap();
        assert!(matches!(
            store.get(&key).await,
            Err(FileStoreError::NotFound)
        ));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn file_mode_is_not_executable_and_no_tmp_left() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, store) = store();
        let key = FileKey::new("a/b.png").unwrap();
        store.put(&key, Bytes::from_static(b"x")).await.unwrap();
        let path = dir.path().join("files/a/b.png");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode & 0o111, 0);
        assert_eq!(mode & 0o600, 0o600);
        let names: Vec<_> = std::fs::read_dir(dir.path().join("files/a"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1);
    }

    #[tokio::test]
    async fn list_filters_by_prefix_and_skips_hidden() {
        let (dir, store) = store();
        for k in [
            "catalog/images/a.jpg",
            "catalog/images/b.jpg",
            "other/c.png",
            "top.png",
        ] {
            store
                .put(&FileKey::new(k).unwrap(), Bytes::from_static(b"1234"))
                .await
                .unwrap();
        }
        std::fs::write(dir.path().join("files/catalog/.tmp-leftover"), b"x").unwrap();
        let all = store.list("").await.unwrap();
        assert_eq!(all.len(), 4);
        let cat = store.list("catalog/").await.unwrap();
        assert_eq!(
            cat.iter().map(|m| m.key.as_str()).collect::<Vec<_>>(),
            ["catalog/images/a.jpg", "catalog/images/b.jpg"]
        );
        assert_eq!(cat[0].size, 4);
        let partial = store.list("catalog/images/b").await.unwrap();
        assert_eq!(partial.len(), 1);
        assert_eq!(store.list("nope/").await.unwrap().len(), 0);
        assert!(store.list("../").await.is_err());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn symlinks_are_never_followed() {
        let (dir, store) = store();
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), b"rahasia").unwrap();
        let root = dir.path().join("files");
        std::fs::create_dir_all(&root).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("file-link")).unwrap();
        let through_dir = FileKey::new("link/secret.txt").unwrap();
        assert!(matches!(
            store.get(&through_dir).await,
            Err(FileStoreError::Io(_))
        ));
        assert!(
            store
                .put(&through_dir, Bytes::from_static(b"x"))
                .await
                .is_err()
        );
        let file_link = FileKey::new("file-link").unwrap();
        assert!(store.get(&file_link).await.is_err());
        assert!(
            store
                .put(&file_link, Bytes::from_static(b"x"))
                .await
                .is_err()
        );
        assert_eq!(
            std::fs::read(outside.join("secret.txt")).unwrap(),
            b"rahasia"
        );
        assert_eq!(store.list("").await.unwrap().len(), 0);
    }

    #[tokio::test]
    async fn files_and_directories_in_the_wrong_place_are_refused() {
        let (dir, store) = store();
        let root = dir.path().join("files");
        std::fs::create_dir_all(root.join("dir.png")).unwrap();
        std::fs::write(root.join("plain"), b"x").unwrap();

        // Kunci menunjuk folder, bukan berkas.
        let dir_key = FileKey::new("dir.png").unwrap();
        assert!(store.get(&dir_key).await.is_err());
        assert!(store.put(&dir_key, Bytes::from_static(b"x")).await.is_err());
        assert!(store.delete(&dir_key).await.is_err());

        // Bagian perantara berupa berkas biasa, bukan folder.
        let nested = FileKey::new("plain/a.png").unwrap();
        assert!(store.get(&nested).await.is_err());
        assert!(store.put(&nested, Bytes::from_static(b"x")).await.is_err());

        // Akar sendiri berupa berkas: tidak dapat dipakai.
        let broken = LocalFileStore::new(root.join("plain"));
        let key = FileKey::new("a.png").unwrap();
        assert!(broken.put(&key, Bytes::from_static(b"x")).await.is_err());
        assert!(broken.check_writable().await.is_err());
    }

    #[tokio::test]
    async fn failed_put_leaves_no_partial_file() {
        let (dir, store) = store();
        let key = FileKey::new("a/b.jpg").unwrap();
        store.put(&key, Bytes::from_static(b"old")).await.unwrap();
        // Folder tujuan dijadikan berkas biasa pada kunci `a/b.jpg/c`: put gagal, lama utuh.
        let nested = FileKey::new("a/b.jpg/c").unwrap();
        assert!(store.put(&nested, Bytes::from_static(b"x")).await.is_err());
        assert_eq!(store.get(&key).await.unwrap(), Bytes::from_static(b"old"));
        let names: Vec<_> = std::fs::read_dir(dir.path().join("files/a"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1);
    }

    #[tokio::test]
    async fn check_writable_creates_root_and_cleans_probe() {
        let (dir, store) = store();
        store.check_writable().await.unwrap();
        assert_eq!(
            std::fs::read_dir(dir.path().join("files")).unwrap().count(),
            0
        );
        std::fs::write(dir.path().join("plain"), b"x").unwrap();
        let under_file = LocalFileStore::new(dir.path().join("plain/sub"));
        assert!(under_file.check_writable().await.is_err());
    }

    proptest! {
        /// P15: kunci acak yang lolos validasi selalu terpetakan ke jalur di dalam akar.
        #[test]
        fn mapped_path_stays_inside_root(raw in "[a-zA-Z0-9._/\\\\ -]{0,60}") {
            if let Ok(key) = FileKey::new(&raw) {
                let mut path = PathBuf::from("/root/files");
                for segment in key.segments() {
                    prop_assert!(segment != ".." && segment != "." && !segment.contains('/'));
                    path.push(segment);
                }
                prop_assert!(path.starts_with("/root/files"));
                prop_assert!(path.components().all(|c| !matches!(c, std::path::Component::ParentDir)));
            }
        }

        /// P15: put lalu get mengembalikan byte yang sama.
        #[test]
        fn put_then_get_roundtrips(data in proptest::collection::vec(any::<u8>(), 0..512)) {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(async {
                let (_dir, store) = store();
                let key = FileKey::new("x/y.bin").unwrap();
                store.put(&key, Bytes::from(data.clone())).await.unwrap();
                prop_assert_eq!(store.get(&key).await.unwrap().to_vec(), data);
                Ok(())
            })?;
        }
    }
}
