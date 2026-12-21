//! Job `cleanup_admin_sessions` (SPEC-006 Requirement 12): membersihkan Session kedaluwarsa,
//! Challenge basi, dan baris throttle lama, sekali sehari.

use std::sync::Arc;
use std::time::Duration;

use domain_admin_access::AdminAccess;
use shared_kernel::{Clock, DomainError};
use sqlx::PgPool;
use supervisor::{JobError, RestartPolicy, SupervisorHandle, spawn_supervised};

use crate::WorkerError;
use crate::scheduler::periodic;

/// Nama job pembersihan akses admin.
pub const CLEANUP_JOB: &str = "cleanup_admin_sessions";
/// Selang job pembersihan.
pub const CLEANUP_EVERY: Duration = Duration::from_hours(24);

/// Mendaftarkan `cleanup_admin_sessions` dengan kebijakan restart bawaan.
///
/// # Errors
///
/// [`WorkerError`] bila use case tidak dapat dibuat atau nama job sudah terdaftar.
pub fn register(
    handle: &SupervisorHandle,
    pool: PgPool,
    clock: Arc<dyn Clock>,
) -> Result<(), WorkerError> {
    let access = AdminAccess::for_maintenance(pool, clock)?;
    spawn_supervised(
        handle,
        CLEANUP_JOB,
        RestartPolicy::default(),
        periodic(CLEANUP_EVERY, move |_ctx| {
            let access = access.clone();
            async move {
                let report = access
                    .purge_expired()
                    .await
                    .map_err(|error| JobError::with_source(error.code(), error))?;
                tracing::info!(
                    event = "cleanup_admin_sessions",
                    sessions = report.sessions,
                    challenges = report.challenges,
                    throttle = report.throttle,
                    "data akses admin kedaluwarsa dibersihkan"
                );
                Ok(())
            }
        }),
    )?;
    Ok(())
}
