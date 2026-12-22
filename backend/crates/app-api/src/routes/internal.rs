//! Rute internal yang sengaja tidak masuk `OpenAPI`: `GET /api/v1/ready` dan `GET /internal/stats`.
//!
//! Keduanya **harus diblokir Caddy** dari internet (persyaratan SPEC-040) dan juga dilindungi bind
//! loopback. Berkas ini satu-satunya yang boleh memakai `.route(` mentah (uji arsitektur).

use std::time::Duration;

use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde_json::json;

use crate::errors::ApiError;
use crate::state::AppState;
use crate::stats::{BUCKET_LIMITS_MS, ClassCounts};

/// Batas waktu pemeriksaan database pada `ready`.
pub const READY_DB_TIMEOUT: Duration = Duration::from_secs(1);

/// Rute internal (daftar izin `.route(` mentah).
pub fn internal_router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/ready", get(ready))
        .route("/internal/stats", get(stats))
}

/// Siap menerima lalu lintas: tidak sedang berhenti, `SELECT 1` selesai dalam 1 detik, dan
/// folder berkas dapat ditulis.
async fn ready(State(state): State<AppState>) -> Response {
    if state.lifecycle.is_shutting_down() {
        return ApiError::generic("NOT_READY").into_response();
    }
    let check = sqlx::query("SELECT 1").execute(&state.pool);
    match tokio::time::timeout(READY_DB_TIMEOUT, check).await {
        Ok(Ok(_)) => match state.catalog.images.check_storage().await {
            Ok(()) => Json(json!({"status": "ready"})).into_response(),
            Err(error) => {
                // Folder berkas tidak dapat ditulis: unggahan akan gagal (SPEC-011 Requirement 11).
                tracing::warn!(error = %error, "folder berkas tidak dapat ditulis untuk ready");
                ApiError::generic("NOT_READY").into_response()
            }
        },
        Ok(Err(error)) => {
            // Detail hanya di log; badan tidak membocorkan koneksi.
            tracing::warn!(error = %error, "pemeriksaan database untuk ready gagal");
            ApiError::generic("NOT_READY").into_response()
        }
        Err(_) => {
            tracing::warn!("pemeriksaan database untuk ready melewati 1 detik");
            ApiError::generic("NOT_READY").into_response()
        }
    }
}

/// Statistik pool koneksi.
#[derive(Debug, Serialize)]
pub struct PoolStats {
    /// Koneksi terbuka.
    pub size: u32,
    /// Koneksi menganggur.
    pub idle: usize,
}

/// Statistik antrean outbox.
#[derive(Debug, Serialize)]
pub struct OutboxStats {
    /// Event menunggu.
    pub waiting: u64,
    /// Usia event tertua yang menunggu, dalam detik.
    pub oldest_waiting_age_s: Option<u64>,
    /// Event mati.
    pub dead: u64,
    /// Event yang sedang di-Lease.
    pub leased: u64,
}

/// Potret statistik internal; tanpa data pribadi.
#[derive(Debug, Serialize)]
pub struct StatsSnapshot {
    /// Respons per kelas status.
    pub requests: ClassCounts,
    /// Permintaan berjalan.
    pub in_flight: u64,
    /// Panic tertangkap.
    pub panics: u64,
    /// Timeout.
    pub timeouts: u64,
    /// Permintaan ditolak karena beban penuh.
    pub shed: u64,
    /// Batas atas ember histogram (ms); ember terakhir adalah "lebih dari" batas akhir.
    pub duration_ms_limits: [u64; 8],
    /// Histogram durasi.
    pub duration_ms_buckets: [u64; 9],
    /// Pool.
    pub pool: PoolStats,
    /// Antrean outbox.
    pub outbox: OutboxStats,
}

async fn stats(State(state): State<AppState>) -> Result<Json<StatsSnapshot>, ApiError> {
    let queue = outbox::queue_stats(&state.pool, state.clock.as_ref())
        .await
        .map_err(|error| {
            tracing::error!(error = %error, "gagal membaca statistik outbox");
            ApiError::generic("INTERNAL_ERROR")
        })?;
    let core = state.stats.snapshot();
    Ok(Json(StatsSnapshot {
        requests: core.requests,
        in_flight: core.in_flight,
        panics: core.panics,
        timeouts: core.timeouts,
        shed: core.shed,
        duration_ms_limits: BUCKET_LIMITS_MS,
        duration_ms_buckets: core.duration_ms_buckets,
        pool: PoolStats {
            size: state.pool.size(),
            idle: state.pool.num_idle(),
        },
        outbox: OutboxStats {
            waiting: queue.waiting,
            oldest_waiting_age_s: queue.oldest_waiting_age.map(|age| age.as_secs()),
            dead: queue.dead,
            leased: queue.leased,
        },
    }))
}
