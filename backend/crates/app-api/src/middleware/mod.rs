//! Tumpukan middleware (SPEC-005 design, "Urutan lapisan").

pub mod access_log;
pub mod headers;
pub mod limits;
pub mod panic;
pub mod request_id;

use std::sync::Arc;

use axum::Router;
use axum::middleware::{from_fn, from_fn_with_state};
use tokio::sync::Semaphore;
use tower::ServiceBuilder;

use crate::errors::normalize::normalize_errors;
use crate::state::AppState;

/// Memasang semua lapisan di sekeliling `router` (terluar → terdalam): `request_id`, penormal
/// error, `access_log`, header keamanan, catch panic, shed, timeout, batas badan.
///
/// Akses admin (SPEC-006): `AdminRuntime` disisipkan sebagai extension di lapisan terluar; lalu
/// `Auth_Layer` dan `Require_Permission` dipasang per rute oleh `admin_route`, sehingga berjalan
/// sesudah semua lapisan di bawah ini dan tepat sebelum handler. Rate limit lain menyusul spec
/// berikutnya tanpa mengubah urutan ini.
pub fn with_middleware(router: Router, state: &AppState) -> Router {
    with_middleware_tuned(router, state, limits::MAX_IN_FLIGHT)
}

/// Seperti [`with_middleware`] dengan batas beban bersamaan yang dapat diatur (untuk uji).
pub fn with_middleware_tuned(router: Router, state: &AppState, max_in_flight: usize) -> Router {
    let counters = Arc::clone(&state.stats);
    let shed = limits::ShedState {
        permits: Arc::new(Semaphore::new(max_in_flight)),
        stats: Arc::clone(&counters),
    };
    let stack = ServiceBuilder::new()
        .layer(from_fn(request_id::request_id))
        .layer(axum::Extension(Arc::clone(&state.admin)))
        .layer(from_fn(normalize_errors))
        .layer(from_fn_with_state(
            Arc::clone(&counters),
            access_log::access_log,
        ))
        .layer(headers::sensitive_request())
        .layer(headers::sensitive_response())
        .layer(headers::content_type_options())
        .layer(headers::referrer_policy())
        .layer(headers::content_security_policy())
        .layer(headers::cache_control())
        .layer(panic::layer(Arc::clone(&counters)))
        .layer(from_fn_with_state(shed, limits::shed))
        .layer(from_fn_with_state(counters, limits::timeout))
        .layer(from_fn(limits::body_limit));
    router.layer(stack)
}
