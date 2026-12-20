//! Span permintaan dan satu log akhir tanpa data pribadi (SPEC-005 C4, Requirement 4.3–4.6).
//!
//! Yang dicatat hanya: `request_id`, metode, templat rute (atau `unmatched`), status, durasi.
//! String kueri, nilai parameter jalur, `Cookie`, `Set-Cookie`, `Authorization`, dan badan tidak
//! pernah diteruskan ke `tracing`.

use std::sync::Arc;

use axum::extract::{MatchedPath, Request, State};
use axum::middleware::Next;
use axum::response::Response;
use tokio::time::Instant;
use tracing::Instrument;

use super::request_id::RequestId;
use crate::stats::Stats;

/// Templat rute untuk log: `MatchedPath`, atau `unmatched`.
#[must_use]
pub fn route_of(request: &Request) -> String {
    request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "unmatched".to_owned(), |m| m.as_str().to_owned())
}

/// Mencatat `debug` bila future dijatuhkan sebelum selesai (klien memutus koneksi; Requirement 3.6).
struct CancelNotice {
    finished: bool,
    span: tracing::Span,
}

impl Drop for CancelNotice {
    fn drop(&mut self) {
        if !self.finished {
            self.span
                .in_scope(|| tracing::debug!("permintaan dibatalkan sebelum selesai"));
        }
    }
}

/// Middleware lapisan 3.
pub async fn access_log(State(stats): State<Arc<Stats>>, request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let route = route_of(&request);
    let request_id = request
        .extensions()
        .get::<RequestId>()
        .map_or_else(String::new, |id| id.0.clone());
    let span = tracing::info_span!("request", request_id = %request_id);
    let _in_flight = stats.enter();
    let started = Instant::now();
    let mut notice = CancelNotice {
        finished: false,
        span: span.clone(),
    };
    let response = next.run(request).instrument(span.clone()).await;
    notice.finished = true;
    let elapsed = started.elapsed();
    let code = response.status().as_u16();
    stats.record(code, elapsed);
    span.in_scope(|| {
        tracing::info!(
            method = %method,
            route = %route,
            status = code,
            duration_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
            "permintaan selesai"
        );
    });
    response
}
