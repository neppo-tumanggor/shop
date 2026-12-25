//! Job outbox: `outbox_dispatch` dan `outbox_cleanup` (SPEC-004 C7, Requirement 9.3 sampai 9.5).

use std::sync::Arc;
use std::time::Duration;

use outbox::{Dispatcher, DispatcherConfig, EventConsumer, purge_processed};
use shared_kernel::{Clock, DomainError};
use sqlx::PgPool;
use supervisor::{JobError, RestartPolicy, SupervisorHandle, spawn_supervised};

use crate::WorkerError;
use crate::consumers::cache_refresher::CacheRefresher;
use crate::scheduler::periodic;

/// Nama job pengantar (berjalan terus).
pub const DISPATCH_JOB: &str = "outbox_dispatch";
/// Nama job pembersihan (harian).
pub const CLEANUP_JOB: &str = "outbox_cleanup";
/// Selang job pembersihan.
pub const CLEANUP_EVERY: Duration = Duration::from_hours(24);
/// Retensi Event yang sudah diproses.
pub const RETENTION: Duration = Duration::from_hours(30 * 24);

/// Daftar Consumer yang dipasang di Dispatcher: `cache_refresher` (SPEC-013). SPEC-034 (Notifikasi)
/// dan SPEC-035 (Audit) menambah miliknya; Event tanpa pelanggan ditandai diproses.
#[must_use]
pub fn consumers(refresher: CacheRefresher) -> Vec<Arc<dyn EventConsumer>> {
    vec![Arc::new(refresher)]
}

/// Mendaftarkan `outbox_dispatch` dan `outbox_cleanup` dengan kebijakan restart bawaan.
///
/// # Errors
///
/// [`WorkerError`] bila nama Consumer ganda atau pendaftaran job gagal.
pub fn register(
    handle: &SupervisorHandle,
    pool: PgPool,
    clock: Arc<dyn Clock>,
    consumers: Vec<Arc<dyn EventConsumer>>,
) -> Result<(), WorkerError> {
    register_with(
        handle,
        pool,
        clock,
        consumers,
        RestartPolicy::default(),
        DispatcherConfig::default(),
    )
}

/// Seperti [`register`], dengan kebijakan restart `outbox_dispatch` dan pengaturan Dispatcher
/// yang bisa diatur (dipakai uji ketahanan).
///
/// # Errors
///
/// [`WorkerError`] bila nama Consumer ganda, kebijakan tidak sah, atau nama job sudah terdaftar.
pub fn register_with(
    handle: &SupervisorHandle,
    pool: PgPool,
    clock: Arc<dyn Clock>,
    consumers: Vec<Arc<dyn EventConsumer>>,
    policy: RestartPolicy,
    cfg: DispatcherConfig,
) -> Result<(), WorkerError> {
    let dispatcher = Arc::new(Dispatcher::new(
        pool.clone(),
        Arc::clone(&clock),
        consumers,
        cfg,
    )?);
    spawn_supervised(handle, DISPATCH_JOB, policy, move |ctx| {
        let dispatcher = Arc::clone(&dispatcher);
        async move {
            // Kegagalan database dikembalikan sebagai error agar Supervisor melakukan Backoff,
            // bukan loop sibuk.
            dispatcher
                .run_until_cancelled(ctx.cancel.clone())
                .await
                .map_err(|error| JobError::with_source(error.code(), error))
        }
    })?;
    spawn_supervised(
        handle,
        CLEANUP_JOB,
        RestartPolicy::default(),
        periodic(CLEANUP_EVERY, move |_ctx| {
            let pool = pool.clone();
            let clock = Arc::clone(&clock);
            async move {
                let purged = purge_processed(&pool, clock.as_ref(), RETENTION)
                    .await
                    .map_err(|error| JobError::with_source(error.code(), error))?;
                tracing::info!(event = "outbox_cleanup", purged, "event lama dibersihkan");
                Ok(())
            }
        }),
    )?;
    Ok(())
}
