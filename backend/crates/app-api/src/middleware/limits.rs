//! Batas beban, waktu, dan ukuran badan (SPEC-005 C6, Requirement 3.3–3.6).
//!
//! Angka adalah konstanta kode; ditinjau lagi setelah uji beban k6 (SPEC-013).

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::header;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use http_body_util::Limited;
use tokio::sync::Semaphore;

use super::access_log::route_of;
use crate::errors::ApiError;
use crate::stats::Stats;

/// Batas waktu dan ukuran badan untuk satu rute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Batas waktu satu permintaan.
    pub timeout: Duration,
    /// Ukuran badan maksimum, dalam bita.
    pub max_body: usize,
}

/// Batas bawaan: 10 detik dan 1 MiB.
pub const DEFAULT_LIMITS: Limits = Limits {
    timeout: Duration::from_secs(10),
    max_body: 1024 * 1024,
};
/// Batas rute unggahan: 60 detik dan 6 MiB.
pub const UPLOAD_LIMITS: Limits = Limits {
    timeout: Duration::from_secs(60),
    max_body: 6 * 1024 * 1024,
};
/// Templat rute unggahan; spec unggahan menambahkan templatnya di sini (SPEC-011: gambar produk).
pub const UPLOAD_ROUTES: &[&str] = &[crate::routes::admin_uploads::UPLOAD_PATH];
/// Jumlah permintaan yang diproses bersamaan.
pub const MAX_IN_FLIGHT: usize = 256;

/// Batas untuk templat rute `route_template` (fungsi murni).
#[must_use]
pub fn limits_for(route_template: &str) -> Limits {
    limits_with(route_template, UPLOAD_ROUTES)
}

fn limits_with(route_template: &str, upload_routes: &[&str]) -> Limits {
    if upload_routes.contains(&route_template) {
        UPLOAD_LIMITS
    } else {
        DEFAULT_LIMITS
    }
}

/// Keadaan pembatas beban.
#[derive(Clone, Debug)]
pub struct ShedState {
    /// Izin permintaan bersamaan.
    pub permits: Arc<Semaphore>,
    /// Statistik.
    pub stats: Arc<Stats>,
}

/// Lapisan 6: menolak segera (tanpa antre) bila semua izin terpakai.
pub async fn shed(State(state): State<ShedState>, request: Request, next: Next) -> Response {
    let Ok(permit) = Arc::clone(&state.permits).try_acquire_owned() else {
        state.stats.count_shed();
        return ApiError::generic("SERVICE_OVERLOADED")
            .with_retry_after(1)
            .into_response();
    };
    // Izin dilepas saat respons dibuat, juga saat future dibatalkan atau panic.
    let response = next.run(request).await;
    drop(permit);
    response
}

/// Lapisan 7: membatalkan handler yang melewati batas waktu rutenya.
pub async fn timeout(State(stats): State<Arc<Stats>>, request: Request, next: Next) -> Response {
    let limit = limits_for(&route_of(&request)).timeout;
    if let Ok(response) = tokio::time::timeout(limit, next.run(request)).await {
        response
    } else {
        stats.count_timeout();
        ApiError::generic("REQUEST_TIMEOUT").into_response()
    }
}

/// Lapisan 8: menolak `Content-Length` terlalu besar dan memotong badan streaming/chunked.
pub async fn body_limit(request: Request, next: Next) -> Response {
    let max = limits_for(&route_of(&request)).max_body;
    let declared = request
        .headers()
        .get(header::CONTENT_LENGTH)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u128>().ok());
    if declared.is_some_and(|length| length > max as u128) {
        return ApiError::generic("PAYLOAD_TOO_LARGE").into_response();
    }
    let request = request.map(|body| Body::new(Limited::new(body, max)));
    next.run(request).await
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn documented_constants() {
        assert_eq!(DEFAULT_LIMITS.timeout, Duration::from_secs(10));
        assert_eq!(DEFAULT_LIMITS.max_body, 1_048_576);
        assert_eq!(UPLOAD_LIMITS.timeout, Duration::from_secs(60));
        assert_eq!(UPLOAD_LIMITS.max_body, 6_291_456);
        assert_eq!(MAX_IN_FLIGHT, 256);
    }

    #[test]
    fn upload_routes_get_upload_limits() {
        assert_eq!(limits_with("/x", &["/x"]), UPLOAD_LIMITS);
        assert_eq!(limits_with("/y", &["/x"]), DEFAULT_LIMITS);
        assert_eq!(limits_for("/api/v1/health"), DEFAULT_LIMITS);
    }

    proptest! {
        #[test]
        fn limits_depend_only_on_membership(route in "[a-z/{}]{0,20}", listed in any::<bool>()) {
            let uploads: Vec<&str> = if listed { vec![route.as_str()] } else { vec![] };
            let expected = if listed { UPLOAD_LIMITS } else { DEFAULT_LIMITS };
            prop_assert_eq!(limits_with(&route, &uploads), expected);
        }
    }
}
