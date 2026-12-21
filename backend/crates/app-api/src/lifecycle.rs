//! Siklus hidup: sinyal berhenti, flag shutdown, dan `serve` dengan masa tenggang (SPEC-005 C7, Requirement 7).

use std::future::{Future, IntoFuture};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::Router;
use tokio::net::TcpListener;
use tokio::sync::Notify;

/// Masa tenggang menunggu permintaan berjalan setelah sinyal berhenti.
pub const SHUTDOWN_GRACE: Duration = Duration::from_secs(20);

/// Penanda bahwa proses sedang berhenti; `ready` membacanya.
#[derive(Debug, Default)]
pub struct Lifecycle {
    shutting_down: AtomicBool,
}

impl Lifecycle {
    /// Menandai shutdown dimulai.
    pub fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
    }

    /// Apakah shutdown sudah dimulai.
    #[must_use]
    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }
}

/// Kegagalan `serve`.
#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    /// Server berhenti dengan galat I/O.
    #[error("server berhenti karena galat: {0}")]
    Io(#[from] std::io::Error),
    /// Permintaan yang berjalan belum selesai saat masa tenggang habis.
    #[error("masa tenggang shutdown habis sebelum semua permintaan selesai")]
    GraceExceeded,
}

/// Menjalankan `app` sampai `signal` selesai, lalu berhenti menerima koneksi dan menunggu yang
/// berjalan paling lama `grace`. Flag `lifecycle` dibalik lebih dulu agar `ready` langsung 503.
///
/// # Errors
///
/// - [`ServeError::Io`] bila server gagal;
/// - [`ServeError::GraceExceeded`] bila masa tenggang habis.
pub async fn serve(
    listener: TcpListener,
    app: Router,
    lifecycle: Arc<Lifecycle>,
    signal: impl Future<Output = ()> + Send + 'static,
    grace: Duration,
) -> Result<(), ServeError> {
    let stopping = Arc::new(Notify::new());
    let notify = Arc::clone(&stopping);
    // `ConnectInfo` memberi alamat peer untuk Throttle IP (SPEC-006 Requirement 7.5).
    let service = app.into_make_service_with_connect_info::<std::net::SocketAddr>();
    let server = axum::serve(listener, service).with_graceful_shutdown(async move {
        signal.await;
        lifecycle.begin_shutdown();
        notify.notify_one();
    });
    let server = server.into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => result.map_err(ServeError::from),
        () = async {
            stopping.notified().await;
            tokio::time::sleep(grace).await;
        } => Err(ServeError::GraceExceeded),
    }
}

/// Penangan sinyal berhenti (SIGTERM dan SIGINT). Dipasang sebelum server menyatakan siap supaya
/// sinyal yang datang tepat setelah itu tidak mematikan proses secara paksa.
#[cfg(unix)]
pub struct StopSignals {
    term: tokio::signal::unix::Signal,
    int: tokio::signal::unix::Signal,
}

#[cfg(unix)]
impl StopSignals {
    /// Memasang penangan.
    ///
    /// # Errors
    ///
    /// Galat I/O dari sistem operasi.
    pub fn install() -> std::io::Result<Self> {
        use tokio::signal::unix::{SignalKind, signal};
        Ok(Self {
            term: signal(SignalKind::terminate())?,
            int: signal(SignalKind::interrupt())?,
        })
    }

    /// Selesai saat salah satu sinyal diterima.
    pub async fn wait(mut self) {
        tokio::select! {
            _ = self.term.recv() => {}
            _ = self.int.recv() => {}
        }
    }
}

/// Di luar Unix (mis. pengembangan di Windows) hanya Ctrl+C yang didukung.
#[cfg(not(unix))]
pub struct StopSignals;

#[cfg(not(unix))]
impl StopSignals {
    /// Memasang penangan.
    ///
    /// # Errors
    ///
    /// Tidak pernah gagal; bentuknya disamakan dengan versi Unix.
    #[allow(clippy::unnecessary_wraps)]
    pub fn install() -> std::io::Result<Self> {
        Ok(Self)
    }

    /// Selesai saat Ctrl+C diterima.
    pub async fn wait(self) {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flag_flips_once() {
        let lifecycle = Lifecycle::default();
        assert!(!lifecycle.is_shutting_down());
        lifecycle.begin_shutdown();
        assert!(lifecycle.is_shutting_down());
    }
}
