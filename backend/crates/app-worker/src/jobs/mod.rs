//! Pendaftaran semua job worker (SPEC-003 Requirement 6.1).
//!
//! Job baru: tulis satu fungsi, lalu tambahkan satu baris di [`register_all`].

use std::sync::Arc;

use file_store::FileStore;
use shared_kernel::SystemClock;
use sqlx::PgPool;
use supervisor::SupervisorHandle;

use crate::WorkerError;
use crate::consumers::cache_refresher::CacheRefresher;

pub mod admin_cleanup;
pub mod image_gc;
pub mod outbox;

/// Mendaftarkan semua job ke Supervisor (`refresher` adalah Consumer `cache_refresher`): `outbox_dispatch`, `outbox_cleanup` (SPEC-004), dan
/// `cleanup_admin_sessions` (SPEC-006), dan `image_gc` (SPEC-011).
///
/// # Errors
///
/// [`WorkerError`] bila pendaftaran gagal (nama ganda, kebijakan salah, shutdown, atau nama
/// Consumer ganda).
pub fn register_all(
    sup: &SupervisorHandle,
    pool: &PgPool,
    files: Arc<dyn FileStore>,
    refresher: CacheRefresher,
) -> Result<(), WorkerError> {
    outbox::register(
        sup,
        pool.clone(),
        Arc::new(SystemClock),
        outbox::consumers(refresher),
    )?;
    admin_cleanup::register(sup, pool.clone(), Arc::new(SystemClock))?;
    image_gc::register(sup, pool.clone(), Arc::new(SystemClock), files)
}

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // Kode uji (standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::consumers::cache_refresher::CacheRefresherConfig;
    use std::time::Duration;
    use supervisor::{JobStatus, Supervisor, SupervisorError};

    fn refresher() -> CacheRefresher {
        let secret = "uji-".repeat(8);
        CacheRefresher::new(CacheRefresherConfig::parse(Some(&secret), None).unwrap())
    }

    fn memory_files() -> Arc<dyn FileStore> {
        Arc::new(file_store::MemoryFileStore::new(Arc::new(SystemClock)))
    }

    // TC-066: dengan database, kedua job berstatus Running; mendaftar dua kali ditolak.
    #[sqlx::test(migrations = "../../migrations")]
    async fn registers_dispatch_and_cleanup_as_running_jobs(pool: PgPool) {
        // Dengan pelanggan log aktif, isi job (termasuk baris log) benar-benar dijalankan.
        let _ = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::INFO)
            .with_test_writer()
            .try_init();
        let sup = Supervisor::new(Arc::new(SystemClock));
        register_all(&sup.handle(), &pool, memory_files(), refresher()).unwrap();
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let health = sup.health().snapshot();
        let seen: Vec<_> = health.iter().map(|job| (job.name, job.status)).collect();
        assert_eq!(
            seen,
            [
                ("outbox_dispatch", JobStatus::Running),
                ("outbox_cleanup", JobStatus::Running),
                ("cleanup_admin_sessions", JobStatus::Running),
                ("image_gc", JobStatus::Running)
            ]
        );
        let again = register_all(&sup.handle(), &pool, memory_files(), refresher()).unwrap_err();
        assert!(matches!(
            again,
            WorkerError::Supervisor(SupervisorError::JobNameDuplicate)
        ));
        assert!(sup.shutdown(Duration::from_secs(5)).await.is_clean());
    }

    // Database gagal: kedua job melaporkan OUTBOX_DB dan dimulai ulang dengan Backoff, bukan
    // berputar sibuk atau jatuh diam-diam.
    #[sqlx::test(migrations = "../../migrations")]
    async fn database_failure_surfaces_as_outbox_db_in_both_jobs(pool: PgPool) {
        sqlx::query!("DROP TABLE outbox_events")
            .execute(&pool)
            .await
            .unwrap();
        let sup = Supervisor::new(Arc::new(SystemClock));
        register_all(&sup.handle(), &pool, memory_files(), refresher()).unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        let outbox_jobs = sup
            .health()
            .snapshot()
            .into_iter()
            .filter(|job| job.name.starts_with("outbox_"));
        for job in outbox_jobs {
            assert!(job.errors >= 1, "{job:?}");
            assert_eq!(job.last_failure_code, Some("OUTBOX_DB"), "{job:?}");
            assert!(job.attempts < 20, "tidak boleh loop sibuk: {job:?}");
        }
        sup.shutdown(Duration::from_secs(5)).await;
    }

    #[test]
    fn the_consumer_list_holds_only_the_cache_refresher_until_notification_and_audit_exist() {
        let names: Vec<_> = outbox::consumers(refresher())
            .iter()
            .map(|c| c.name())
            .collect();
        assert_eq!(names, ["cache_refresher"]);
    }
}
