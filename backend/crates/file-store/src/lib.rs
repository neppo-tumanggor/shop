//! Penyimpanan berkas di luar folder web (ADR-017, SPEC-011 Requirement 1.2).
//!
//! Crate ini hanya bergantung pada `shared-kernel` di antara crate workspace, sehingga dua
//! konteks (Katalog untuk gambar produk, Pembayaran untuk bukti transfer) memakainya tanpa
//! saling bergantung. Antarmukanya [`FileStore`]; adaptor: [`LocalFileStore`] (sistem berkas)
//! dan [`MemoryFileStore`] (uji).

mod key;
mod local;
mod memory;

use async_trait::async_trait;
use bytes::Bytes;
use shared_kernel::Timestamp;

pub use key::FileKey;
pub use local::LocalFileStore;
pub use memory::MemoryFileStore;

/// Kegagalan penyimpanan berkas. Pesan tidak memuat jalur berkas.
#[derive(Debug, thiserror::Error)]
pub enum FileStoreError {
    /// Kunci berkas tidak aman atau tidak berbentuk benar.
    #[error("kunci berkas tidak sah")]
    InvalidKey,
    /// Berkas tidak ada.
    #[error("berkas tidak ditemukan")]
    NotFound,
    /// Kesalahan sistem berkas; detail hanya untuk log.
    #[error("kesalahan penyimpanan berkas")]
    Io(#[source] std::io::Error),
}

/// Ringkasan satu berkas hasil [`FileStore::list`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMeta {
    /// Kunci berkas.
    pub key: FileKey,
    /// Ukuran dalam byte.
    pub size: u64,
    /// Waktu terakhir diubah (UTC).
    pub modified_at: Timestamp,
}

/// Antarmuka penyimpanan berkas.
#[async_trait]
pub trait FileStore: Send + Sync + 'static {
    /// Menyimpan berkas secara atomik (pembaca tidak pernah melihat berkas setengah jadi);
    /// menimpa bila kunci sudah ada.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::Io`] bila gagal menulis; tidak ada berkas parsial pada kunci tujuan.
    async fn put(&self, key: &FileKey, bytes: Bytes) -> Result<(), FileStoreError>;

    /// Membaca seluruh berkas.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::NotFound`] bila tidak ada; [`FileStoreError::Io`].
    async fn get(&self, key: &FileKey) -> Result<Bytes, FileStoreError>;

    /// Menghapus berkas; idempoten (berkas yang tidak ada bukan kesalahan).
    ///
    /// # Errors
    ///
    /// [`FileStoreError::Io`].
    async fn delete(&self, key: &FileKey) -> Result<(), FileStoreError>;

    /// Mendaftar berkas yang kuncinya berawalan `prefix`, terurut menurut kunci.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::InvalidKey`] bila awalan tidak aman; [`FileStoreError::Io`].
    async fn list(&self, prefix: &str) -> Result<Vec<FileMeta>, FileStoreError>;

    /// Memeriksa folder penyimpanan dapat ditulis (untuk `/ready`).
    ///
    /// # Errors
    ///
    /// [`FileStoreError::Io`] bila tidak dapat ditulis.
    async fn check_writable(&self) -> Result<(), FileStoreError>;
}
