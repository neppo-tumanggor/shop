//! Kerangka worker job latar (SPEC-003 C6, Requirement 6).
//!
//! Semua job didaftarkan lewat [`jobs::register_all`]; setiap job baru cukup satu fungsi dan satu
//! baris pendaftaran. Crate ini tidak memanggil `tokio::spawn` atau `std::thread::spawn`
//! (ADR-014): semua task lahir dari `supervisor::spawn_supervised`.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use consumers::cache_refresher::CacheRefresher;
use file_store::FileStore;
use shared_kernel::{DomainError, SystemClock};
use sqlx::PgPool;
use supervisor::{ShutdownReport, Supervisor, SupervisorError};

pub mod consumers;
pub mod db;
pub mod jobs;
pub mod scheduler;

/// Kegagalan menyiapkan worker saat startup.
#[derive(Debug, thiserror::Error)]
pub enum WorkerError {
    /// Pendaftaran job ke Supervisor gagal.
    #[error(transparent)]
    Supervisor(#[from] SupervisorError),
    /// Use case akses admin tidak bisa dibuat untuk job pembersihan.
    #[error(transparent)]
    Access(#[from] domain_admin_access::AccessError),
    /// Dispatcher outbox tidak bisa dibuat (mis. nama Consumer ganda).
    #[error(transparent)]
    Outbox(#[from] outbox::OutboxError),
    /// Konfigurasi `Cache_Refresher` tidak sah (`REVALIDATE_SECRET`, `WEB_INTERNAL_URL`).
    #[error(transparent)]
    CacheConfig(#[from] consumers::cache_refresher::CacheConfigError),
}

impl WorkerError {
    /// Kode stabil untuk log.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Supervisor(error) => error.code(),
            Self::Outbox(error) => error.code(),
            Self::CacheConfig(_) => "CACHE_CONFIG_INVALID",
            Self::Access(error) => shared_kernel::DomainError::code(error),
        }
    }
}

/// Lama menunggu Job berhenti rapi saat shutdown; lebih kecil dari `TimeoutStopSec` systemd.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(20);

/// Membuat Supervisor, mendaftarkan semua job (memakai `pool` milik worker), menunggu `stop`
/// selesai, lalu shutdown.
///
/// # Errors
///
/// [`WorkerError`] bila pendaftaran job gagal (startup gagal).
pub async fn run_until(
    stop: impl Future<Output = ()>,
    grace: Duration,
    pool: &PgPool,
    files: Arc<dyn FileStore>,
    refresher: CacheRefresher,
) -> Result<ShutdownReport, WorkerError> {
    let sup = Supervisor::new(Arc::new(SystemClock));
    // Bila pendaftaran gagal, `sup` dijatuhkan dan semua Job yang sempat lahir dihentikan.
    jobs::register_all(&sup.handle(), pool, files, refresher)?;
    tracing::info!(event = "worker_started", "worker siap");
    stop.await;
    tracing::info!(event = "worker_stopping", "shutdown diminta");
    Ok(sup.shutdown(grace).await)
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use consumers::cache_refresher::CacheRefresherConfig;

    fn test_refresher() -> CacheRefresher {
        let secret = "uji-".repeat(8);
        CacheRefresher::new(CacheRefresherConfig::parse(Some(&secret), None).unwrap())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn run_until_shuts_down_cleanly_when_stop_completes(pool: PgPool) {
        let report = run_until(
            std::future::ready(()),
            SHUTDOWN_GRACE,
            &pool,
            Arc::new(file_store::MemoryFileStore::new(Arc::new(SystemClock))),
            test_refresher(),
        )
        .await;
        assert!(report.unwrap().is_clean());
    }

    #[test]
    fn worker_error_exposes_stable_codes() {
        let duplicate = WorkerError::from(SupervisorError::JobNameDuplicate);
        assert_eq!(duplicate.code(), "JOB_NAME_DUPLICATE");
        let consumer = WorkerError::from(outbox::OutboxError::ConsumerNameDuplicate);
        assert_eq!(consumer.code(), "CONSUMER_NAME_DUPLICATE");
        let config = WorkerError::from(consumers::cache_refresher::CacheConfigError::SecretMissing);
        assert_eq!(config.code(), "CACHE_CONFIG_INVALID");
    }
}
