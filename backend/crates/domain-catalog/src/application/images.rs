//! Use case gambar: unggah, sajikan, dan pembersihan (SPEC-011 Requirement 6, 7, 8).

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use file_store::{FileKey, FileStore, FileStoreError};
use shared_kernel::{AdminUserId, Clock, ImageId, Timestamp};
use sqlx::PgPool;
use tokio::sync::Semaphore;

use crate::domain::image::{MAX_UPLOAD_BYTES, process_image};
use crate::error::CatalogError;
use crate::infrastructure::image_repo::{self as repo, ImageRow};

/// Lama menunggu giliran pemrosesan sebelum menyerah (Requirement 6.7).
const QUEUE_WAIT: Duration = Duration::from_secs(10);
/// Umur minimum berkas yatim dan `Staged_Image` sebelum dibersihkan (Requirement 7.6).
const GC_AGE: time::Duration = time::Duration::hours(24);
/// Awalan kunci berkas gambar.
const KEY_PREFIX: &str = "catalog/images/";
/// Jumlah kunci yang diperiksa ke basis data per kueri saat membersihkan berkas yatim.
const GC_CHUNK: usize = 200;

/// Hasil unggahan yang berhasil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedUpload {
    /// Id gambar.
    pub id: ImageId,
    /// URL relatif stabil.
    pub url: String,
    /// Lebar akhir.
    pub width: u32,
    /// Tinggi akhir.
    pub height: u32,
    /// Ukuran berkas akhir (byte).
    pub bytes: u32,
    /// Nilai `Content-Type`.
    pub content_type: &'static str,
}

/// Metadata gambar tersimpan yang disajikan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageMeta {
    /// Id gambar (sekaligus dasar `ETag`).
    pub id: ImageId,
    /// Nilai `Content-Type`.
    pub content_type: &'static str,
    /// Lebar.
    pub width: u32,
    /// Tinggi.
    pub height: u32,
}

/// Ringkasan satu putaran pembersihan.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GcReport {
    /// `Staged_Image` kedaluwarsa yang barisnya dihapus.
    pub staged_removed: usize,
    /// Berkas yang dihapus (milik `Staged_Image` kedaluwarsa dan berkas yatim).
    pub files_removed: usize,
    /// Penghapusan berkas yang gagal (dicoba lagi pada putaran berikutnya).
    pub failures: usize,
}

/// Use case gambar.
#[derive(Clone)]
pub struct Images {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    files: Arc<dyn FileStore>,
    gate: Arc<Semaphore>,
}

impl std::fmt::Debug for Images {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Images(..)")
    }
}

impl Images {
    /// Merakit use case; paling banyak satu pemrosesan gambar berjalan sekaligus.
    #[must_use]
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, files: Arc<dyn FileStore>) -> Self {
        Self::with_gate(pool, clock, files, Arc::new(Semaphore::new(1)))
    }

    /// Seperti [`Images::new`] dengan gerbang pemrosesan buatan pemanggil (untuk uji).
    #[must_use]
    pub fn with_gate(
        pool: PgPool,
        clock: Arc<dyn Clock>,
        files: Arc<dyn FileStore>,
        gate: Arc<Semaphore>,
    ) -> Self {
        Self {
            pool,
            clock,
            files,
            gate,
        }
    }

    /// Memeriksa folder berkas dapat ditulis (untuk `/ready`).
    ///
    /// # Errors
    ///
    /// [`CatalogError::Files`].
    pub async fn check_storage(&self) -> Result<(), CatalogError> {
        Ok(self.files.check_writable().await?)
    }

    /// Memproses dan menyimpan gambar sebagai `Staged_Image` (Requirement 6).
    ///
    /// # Errors
    ///
    /// [`CatalogError::ImageTooLarge`] (> 5 MB), [`CatalogError::ImageInvalid`],
    /// [`CatalogError::ImageBusy`] (menunggu giliran > 10 detik); kesalahan berkas atau database.
    pub async fn upload(
        &self,
        actor: AdminUserId,
        bytes: Bytes,
    ) -> Result<StagedUpload, CatalogError> {
        if bytes.len() > MAX_UPLOAD_BYTES {
            return Err(CatalogError::ImageTooLarge);
        }
        let permit = tokio::time::timeout(QUEUE_WAIT, self.gate.clone().acquire_owned())
            .await
            .map_err(|_| CatalogError::ImageBusy)?
            .map_err(|_| CatalogError::ImageBusy)?;
        let processed = tokio::task::spawn_blocking(move || process_image(&bytes))
            .await
            .map_err(CatalogError::Task)?
            .map_err(CatalogError::ImageInvalid)?;
        drop(permit);

        let id = ImageId::new();
        let key_text = format!("{KEY_PREFIX}{id}.{}", processed.kind.ext());
        let key = FileKey::new(&key_text)?;
        let size = u32::try_from(processed.bytes.len()).map_err(|_| CatalogError::ImageTooLarge)?;
        self.files.put(&key, Bytes::from(processed.bytes)).await?;
        let row = ImageRow {
            id,
            product_id: None,
            kind: processed.kind,
            file_key: key_text,
            width: processed.width,
            height: processed.height,
            bytes: size,
            created_at: self.clock.now(),
        };
        let inserted = async {
            let mut conn = self.pool.acquire().await?;
            repo::insert_staged(&mut conn, &row, actor).await
        }
        .await;
        if let Err(error) = inserted {
            // Upaya terbaik; sisa berkas dibersihkan GC.
            let _ = self.files.delete(&key).await;
            return Err(error);
        }
        Ok(StagedUpload {
            id,
            url: format!("{}{id}", crate::domain::listing::MEDIA_PREFIX),
            width: row.width,
            height: row.height,
            bytes: size,
            content_type: row.kind.content_type(),
        })
    }

    async fn read(&self, id: ImageId, attached: bool) -> Result<(ImageMeta, Bytes), CatalogError> {
        let row = {
            let mut conn = self.pool.acquire().await?;
            repo::find(&mut conn, id).await?
        };
        let row = row
            .filter(|r| r.product_id.is_some() == attached)
            .ok_or(CatalogError::NotFound)?;
        let key = FileKey::new(&row.file_key)?;
        let data = match self.files.get(&key).await {
            Ok(data) => data,
            Err(FileStoreError::NotFound) => return Err(CatalogError::NotFound),
            Err(error) => return Err(error.into()),
        };
        Ok((
            ImageMeta {
                id,
                content_type: row.kind.content_type(),
                width: row.width,
                height: row.height,
            },
            data,
        ))
    }

    /// Berkas `Staged_Image` untuk admin (Requirement 8.2).
    ///
    /// # Errors
    ///
    /// [`CatalogError::NotFound`] bila tidak ada atau sudah terlampir; kesalahan berkas atau database.
    pub async fn staged(&self, id: ImageId) -> Result<(ImageMeta, Bytes), CatalogError> {
        self.read(id, false).await
    }

    /// Berkas gambar yang terlampir ke produk, untuk umum (Requirement 8.1, 8.2).
    ///
    /// # Errors
    ///
    /// [`CatalogError::NotFound`] bila tidak ada atau masih `Staged_Image`; kesalahan berkas atau database.
    pub async fn serve(&self, id: ImageId) -> Result<(ImageMeta, Bytes), CatalogError> {
        self.read(id, true).await
    }

    /// Pembersihan berkala (Requirement 7.6, 7.7): hapus `Staged_Image` berusia lebih dari 24 jam
    /// beserta berkasnya, lalu berkas yatim berusia lebih dari 24 jam. Tidak pernah menghapus
    /// berkas yang masih dirujuk sebuah baris; idempoten dan melanjutkan walau satu berkas gagal.
    ///
    /// # Errors
    ///
    /// Kesalahan database atau daftar berkas; kegagalan menghapus satu berkas hanya dihitung.
    pub async fn gc(&self) -> Result<GcReport, CatalogError> {
        let cutoff: Timestamp = self.clock.now() - GC_AGE;
        let mut report = GcReport::default();
        let stale_keys = {
            let mut conn = self.pool.acquire().await?;
            repo::delete_stale_staged(&mut conn, cutoff).await?
        };
        report.staged_removed = stale_keys.len();
        for key in &stale_keys {
            self.remove_file(key, &mut report).await;
        }
        let listed = self.files.list(KEY_PREFIX).await?;
        let old: Vec<_> = listed
            .into_iter()
            .filter(|m| m.modified_at < cutoff)
            .collect();
        for chunk in old.chunks(GC_CHUNK) {
            let keys: Vec<String> = chunk.iter().map(|m| m.key.as_str().to_owned()).collect();
            let referenced = {
                let mut conn = self.pool.acquire().await?;
                repo::referenced_keys(&mut conn, &keys).await?
            };
            for key in keys.iter().filter(|k| !referenced.contains(*k)) {
                self.remove_file(key, &mut report).await;
            }
        }
        Ok(report)
    }

    async fn remove_file(&self, key: &str, report: &mut GcReport) {
        let Ok(key) = FileKey::new(key) else {
            report.failures += 1;
            return;
        };
        match self.files.delete(&key).await {
            Ok(()) => report.files_removed += 1,
            // Nama berkas tidak dicatat (Requirement 7.7); pemanggil membaca `failures`.
            Err(_) => report.failures += 1,
        }
    }
}
