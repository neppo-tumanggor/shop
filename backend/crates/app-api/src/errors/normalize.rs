//! Penormal error: mengubah respons ≥ 400 yang bukan JSON menjadi `Api_Error` (SPEC-005 C2).

use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::ApiError;

/// Kode umum untuk status yang dihasilkan lapisan lain tanpa badan `Api_Error`.
#[must_use]
pub fn code_for_status(status: StatusCode) -> &'static str {
    match status.as_u16() {
        404 => "NOT_FOUND",
        405 => "METHOD_NOT_ALLOWED",
        413 => "PAYLOAD_TOO_LARGE",
        415 => "UNSUPPORTED_MEDIA_TYPE",
        503 => "SERVICE_OVERLOADED",
        504 => "REQUEST_TIMEOUT",
        s if s >= 500 => "INTERNAL_ERROR",
        _ => "VALIDATION_FAILED",
    }
}

fn is_json(response: &Response) -> bool {
    response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/json"))
}

/// Middleware: handler yang sudah mengembalikan `Api_Error` tidak disentuh; header lain (mis.
/// `Retry-After`) dipertahankan.
pub async fn normalize_errors(request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    let status = response.status();
    if status.as_u16() < 400 || is_json(&response) {
        return response;
    }
    let (parts, _body) = response.into_parts();
    let error = ApiError::generic_with_status(code_for_status(status), status);
    let mut replacement = error.into_response();
    for (name, value) in &parts.headers {
        if name == header::CONTENT_TYPE
            || name == header::CONTENT_LENGTH
            || name == header::TRANSFER_ENCODING
            || name == header::CONTENT_ENCODING
        {
            continue;
        }
        replacement
            .headers_mut()
            .insert(name.clone(), value.clone());
    }
    replacement
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use axum::Router;
    use axum::body::Body;
    use axum::http::Request;
    use axum::middleware::from_fn;
    use tower::ServiceExt;

    /// Satu `fallback` yang memilih respons dari jalur permintaan (tanpa `.route(` mentah).
    fn app() -> Router {
        Router::new()
            .fallback(|request: Request<Body>| async move {
                let status = match request.uri().path() {
                    "/s299" => 299,
                    "/s400" => 400,
                    "/s404" => 404,
                    "/s502" => 502,
                    _ => return crate::ApiError::generic("NOT_FOUND").into_response(),
                };
                (
                    StatusCode::from_u16(status).unwrap(),
                    [
                        ("retry-after", "9"),
                        ("x-custom", "tetap"),
                        ("content-encoding", "gzip"),
                        ("transfer-encoding", "chunked"),
                        ("content-type", "text/plain"),
                    ],
                    "mentah",
                )
                    .into_response()
            })
            .layer(from_fn(normalize_errors))
    }

    async fn call(uri: &str) -> Response {
        app()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn non_error_statuses_pass_through_untouched() {
        let response = call("/s299").await;
        assert_eq!(response.status(), 299);
        assert_eq!(response.headers()["content-type"], "text/plain");
    }

    #[tokio::test]
    async fn error_boundary_400_is_normalized_and_keeps_status_and_safe_headers() {
        for (uri, status, code) in [
            ("/s400", 400, "VALIDATION_FAILED"),
            ("/s404", 404, "NOT_FOUND"),
            ("/s502", 502, "INTERNAL_ERROR"),
        ] {
            let response = call(uri).await;
            assert_eq!(response.status(), status, "{uri}");
            let headers = response.headers().clone();
            assert_eq!(headers["content-type"], "application/json");
            assert_eq!(headers["retry-after"], "9");
            assert_eq!(headers["x-custom"], "tetap");
            assert!(!headers.contains_key("content-encoding"), "{uri}");
            assert!(!headers.contains_key("transfer-encoding"), "{uri}");
            let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap();
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json["code"], code);
            assert!(!String::from_utf8_lossy(&bytes).contains("mentah"));
        }
    }

    #[tokio::test]
    async fn json_errors_are_left_alone() {
        let response = call("/json").await;
        assert_eq!(response.status(), 404);
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(json["code"], "NOT_FOUND");
    }

    #[test]
    fn status_to_code_table() {
        let expected = [
            (404, "NOT_FOUND"),
            (405, "METHOD_NOT_ALLOWED"),
            (413, "PAYLOAD_TOO_LARGE"),
            (415, "UNSUPPORTED_MEDIA_TYPE"),
            (503, "SERVICE_OVERLOADED"),
            (504, "REQUEST_TIMEOUT"),
            (500, "INTERNAL_ERROR"),
            (502, "INTERNAL_ERROR"),
            (400, "VALIDATION_FAILED"),
            (401, "VALIDATION_FAILED"),
        ];
        for (status, code) in expected {
            assert_eq!(code_for_status(StatusCode::from_u16(status).unwrap()), code);
        }
    }
}
