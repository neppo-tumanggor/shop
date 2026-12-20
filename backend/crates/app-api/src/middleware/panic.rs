//! Panic → `Api_Error` 500 (SPEC-005 C6, Requirement 3.1–3.2).

use std::any::Any;
use std::sync::Arc;

use axum::body::Body;
use axum::http::Response;
use axum::response::IntoResponse;
use tower_http::catch_panic::{CatchPanicLayer, ResponseForPanic};

use crate::errors::ApiError;
use crate::stats::Stats;

/// Panjang maksimum pesan panic di log, dalam karakter.
pub const MAX_LOGGED_PANIC_CHARS: usize = 200;

/// Mengubah panic menjadi respons 500 `INTERNAL_ERROR`, menghitungnya, dan mencatatnya.
#[derive(Clone, Debug)]
pub struct PanicResponder {
    stats: Arc<Stats>,
}

/// Memotong pesan panic untuk log.
#[must_use]
pub fn describe_panic(payload: &(dyn Any + Send)) -> String {
    let text = payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic tanpa pesan".to_owned());
    text.chars().take(MAX_LOGGED_PANIC_CHARS).collect()
}

impl ResponseForPanic for PanicResponder {
    type ResponseBody = Body;

    fn response_for_panic(
        &mut self,
        payload: Box<dyn Any + Send + 'static>,
    ) -> Response<Self::ResponseBody> {
        self.stats.count_panic();
        // Berjalan di dalam span permintaan, sehingga log memuat `request_id`.
        tracing::error!(panic = %describe_panic(payload.as_ref()), "handler panic");
        ApiError::generic("INTERNAL_ERROR").into_response()
    }
}

/// Lapisan catch panic (lapisan 5).
#[must_use]
pub fn layer(stats: Arc<Stats>) -> CatchPanicLayer<PanicResponder> {
    CatchPanicLayer::custom(PanicResponder { stats })
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_str_string_and_other_payloads() {
        assert_eq!(describe_panic(&"halo"), "halo");
        assert_eq!(describe_panic(&String::from("dunia")), "dunia");
        assert_eq!(describe_panic(&42_u8), "panic tanpa pesan");
        assert_eq!(describe_panic(&"x".repeat(500)).chars().count(), 200);
    }
}
