//! Binary worker: runtime Tokio, log JSON, Supervisor, sinyal, dan kode keluar (SPEC-003 C6).

use std::process::ExitCode;
use std::sync::Arc;

use app_worker::consumers::cache_refresher::{CacheRefresher, CacheRefresherConfig};
use app_worker::db::connect_from_env;
use app_worker::{SHUTDOWN_GRACE, run_until};
use file_store::{FileStore, LocalFileStore};
use tracing_subscriber::EnvFilter;

// Dependensi ini dipakai oleh crate pustaka dan target uji, bukan oleh binary.
use bytes as _;
use domain_admin_access as _;
use domain_catalog as _;
use http_body_util as _;
use hyper as _;
use hyper_util as _;
use outbox as _;
use shared_kernel as _;
use sqlx as _;
use supervisor as _;
use thiserror as _;
use tokio_util as _;

/// Menyalakan log terstruktur JSON; level dari `RUST_LOG` (bawaan `info`).
fn init_tracing() -> Result<(), String> {
    let filter = match std::env::var("RUST_LOG") {
        Ok(value) => EnvFilter::try_new(value).map_err(|e| format!("RUST_LOG tidak valid: {e}"))?,
        Err(_) => EnvFilter::new("info"),
    };
    let init = tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .try_init();
    init.map_err(|e| format!("gagal menyalakan log: {e}"))
}

/// Penangan sinyal berhenti (SIGTERM dan SIGINT). Dipasang sebelum worker menyatakan siap supaya
/// sinyal yang datang tepat setelah itu tidak mematikan proses secara paksa.
#[cfg(unix)]
struct StopSignals {
    term: tokio::signal::unix::Signal,
    int: tokio::signal::unix::Signal,
}

#[cfg(unix)]
impl StopSignals {
    fn install() -> std::io::Result<Self> {
        use tokio::signal::unix::{SignalKind, signal};
        Ok(Self {
            term: signal(SignalKind::terminate())?,
            int: signal(SignalKind::interrupt())?,
        })
    }

    /// Selesai saat salah satu sinyal diterima.
    async fn wait(mut self) {
        tokio::select! {
            _ = self.term.recv() => {}
            _ = self.int.recv() => {}
        }
    }
}

/// Di luar Unix (mis. pengembangan di Windows) hanya Ctrl+C yang didukung.
#[cfg(not(unix))]
struct StopSignals;

#[cfg(not(unix))]
impl StopSignals {
    #[allow(clippy::unnecessary_wraps)] // Menyamakan bentuk dengan versi Unix.
    fn install() -> std::io::Result<Self> {
        Ok(Self)
    }

    async fn wait(self) {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Menyalakan log lalu memasang penangan sinyal; kegagalan mana pun menghentikan startup.
fn startup() -> Result<StopSignals, String> {
    init_tracing()?;
    let installed = StopSignals::install();
    installed.map_err(|e| format!("tidak dapat memasang penangan sinyal: {e}"))
}

#[tokio::main]
async fn main() -> ExitCode {
    let signals = match startup() {
        Ok(signals) => signals,
        Err(message) => {
            eprintln!("app-worker: startup gagal: {message}");
            return ExitCode::FAILURE;
        }
    };
    // Requirement 9.2: tanpa database worker tidak berguna; keluar dengan pesan yang jelas.
    let pool = match connect_from_env().await {
        Ok(pool) => pool,
        Err(error) => {
            eprintln!("app-worker: startup gagal: {error}");
            return ExitCode::FAILURE;
        }
    };
    // Requirement 10: tanpa rahasia yang sah, Cache_Refresher tidak bisa bekerja; berhenti jelas.
    let refresher = match CacheRefresherConfig::from_env() {
        Ok(config) => CacheRefresher::new(config),
        Err(error) => {
            eprintln!("app-worker: startup gagal: {error}");
            return ExitCode::FAILURE;
        }
    };
    let root = std::env::var("FILE_STORE_ROOT")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| "/var/lib/shop/files".to_owned());
    let files: Arc<dyn FileStore> = Arc::new(LocalFileStore::new(root));
    let stop = signals.wait();
    match run_until(stop, SHUTDOWN_GRACE, &pool, files, refresher).await {
        Ok(report) if report.is_clean() => ExitCode::SUCCESS,
        Ok(report) => {
            tracing::error!(aborted = ?report.aborted, "job dihentikan paksa saat shutdown");
            ExitCode::FAILURE
        }
        Err(error) => {
            tracing::error!(code = error.code(), "startup gagal");
            ExitCode::FAILURE
        }
    }
}
