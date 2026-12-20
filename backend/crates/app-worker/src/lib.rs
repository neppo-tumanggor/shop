//! Kerangka worker job latar (SPEC-003 C6, Requirement 6).
//!
//! Semua job didaftarkan lewat [`jobs::register_all`]; setiap job baru cukup satu fungsi dan satu
//! baris pendaftaran. Crate ini tidak memanggil `tokio::spawn` atau `std::thread::spawn`
//! (ADR-014): semua task lahir dari `supervisor::spawn_supervised`.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use shared_kernel::SystemClock;
use supervisor::{ShutdownReport, Supervisor, SupervisorError};

pub mod jobs;
pub mod scheduler;

/// Lama menunggu Job berhenti rapi saat shutdown; lebih kecil dari `TimeoutStopSec` systemd.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(20);

/// Membuat Supervisor, mendaftarkan semua job, menunggu `stop` selesai, lalu shutdown.
///
/// # Errors
///
/// [`SupervisorError`] bila pendaftaran job gagal (startup gagal).
pub async fn run_until(
    stop: impl Future<Output = ()>,
    grace: Duration,
) -> Result<ShutdownReport, SupervisorError> {
    let sup = Supervisor::new(Arc::new(SystemClock));
    // Bila pendaftaran gagal, `sup` dijatuhkan dan semua Job yang sempat lahir dihentikan.
    jobs::register_all(&sup.handle())?;
    tracing::info!(event = "worker_started", "worker siap");
    stop.await;
    tracing::info!(event = "worker_stopping", "shutdown diminta");
    Ok(sup.shutdown(grace).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn run_until_shuts_down_cleanly_when_stop_completes() {
        let report = run_until(std::future::ready(()), SHUTDOWN_GRACE).await;
        let report = report.map_err(|e| e.code());
        assert_eq!(report.map(|r| r.is_clean()), Ok(true));
    }
}
