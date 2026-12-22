//! Antarmuka siklus hidup varian (SPEC-012 Requirement 3 dan 10, design C3).
//!
//! Katalog memanggil antarmuka ini di dalam transaksi tulis produk; konteks lain (Inventori)
//! mengimplementasikannya dan dirakit di `app-api`. Dengan begitu atomisitas "varian dibuat ⇔
//! stok ada" tetap satu transaksi tanpa membuat `domain-catalog` bergantung pada konteks lain.

use async_trait::async_trait;
use shared_kernel::VariantId;
use sqlx::PgConnection;

/// Kegagalan hook siklus hidup varian.
#[derive(Debug, thiserror::Error)]
pub enum VariantLifecycleError {
    /// Varian masih dipakai (mis. punya reservasi aktif) sehingga tidak boleh dihapus.
    #[error("varian masih dipakai")]
    InUse(Vec<VariantId>),
    /// Kesalahan database atau penulisan event; detail hanya untuk log.
    #[error("kesalahan database")]
    Database(#[source] Box<dyn std::error::Error + Send + Sync>),
}

impl From<sqlx::Error> for VariantLifecycleError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(Box::new(error))
    }
}

/// Hook yang dipanggil dalam transaksi tulis produk.
#[async_trait]
pub trait VariantLifecycle: Send + Sync {
    /// Dipanggil setelah varian baru ditulis, dalam transaksi tulis produk.
    ///
    /// # Errors
    ///
    /// [`VariantLifecycleError`]; kegagalan membatalkan seluruh penulisan produk.
    async fn variants_created(
        &self,
        conn: &mut PgConnection,
        ids: &[VariantId],
    ) -> Result<(), VariantLifecycleError>;

    /// Dipanggil saat varian dihapus (varian dibuang dari daftar lengkap, atau produk dihapus);
    /// boleh menolak dengan [`VariantLifecycleError::InUse`] atau membersihkan data konteks lain.
    ///
    /// # Errors
    ///
    /// [`VariantLifecycleError::InUse`] bila ada varian yang tidak boleh dihapus.
    async fn variants_removing(
        &self,
        conn: &mut PgConnection,
        ids: &[VariantId],
    ) -> Result<(), VariantLifecycleError>;
}

/// Implementasi kosong untuk uji `domain-catalog`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopVariantLifecycle;

#[async_trait]
impl VariantLifecycle for NoopVariantLifecycle {
    async fn variants_created(
        &self,
        _conn: &mut PgConnection,
        _ids: &[VariantId],
    ) -> Result<(), VariantLifecycleError> {
        Ok(())
    }

    async fn variants_removing(
        &self,
        _conn: &mut PgConnection,
        _ids: &[VariantId],
    ) -> Result<(), VariantLifecycleError> {
        Ok(())
    }
}
