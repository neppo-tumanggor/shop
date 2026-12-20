//! TC-068, TC-069, TC-073: format error, ekstraktor, header, rute tak dikenal.
#![allow(
    unused_crate_dependencies,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::assert_is_empty,
    clippy::similar_names,
    clippy::doc_markdown
)]

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::Request;
use common::*;

fn router() -> axum::Router {
    test_router(&lazy_state(), &Arc::new(Gauge::default()), None)
}

#[tokio::test]
async fn domain_kinds_map_to_documented_statuses_and_bodies() {
    let router = router();
    let expected = [
        ("validation", 422, "FAKE_CODE"),
        ("not_found", 404, "FAKE_CODE"),
        ("conflict", 409, "FAKE_CODE"),
        ("unauthorized", 401, "FAKE_CODE"),
        ("forbidden", 403, "FAKE_CODE"),
        ("rate_limited", 429, "FAKE_CODE"),
        ("internal", 500, "INTERNAL_ERROR"),
    ];
    for (kind, status, code) in expected {
        let (got, headers, body) = send(&router, get_req(&format!("/t/domain/{kind}"))).await;
        assert_eq!(got.as_u16(), status, "{kind}");
        assert_eq!(assert_api_error(&headers, &body), code, "{kind}");
        if kind == "rate_limited" {
            assert!(headers.contains_key("retry-after"));
        }
        assert!(headers.contains_key("x-request-id"));
        let text = String::from_utf8_lossy(&body);
        assert!(
            !text.contains("SELECT") && !text.contains("rahasia"),
            "{text}"
        );
    }
}

#[tokio::test]
async fn unknown_route_and_wrong_method_are_api_errors() {
    let router = router();
    let (status, headers, body) = send(&router, get_req("/tidak/ada")).await;
    assert_eq!(status.as_u16(), 404);
    assert_eq!(assert_api_error(&headers, &body), "NOT_FOUND");
    let (status, headers, body) = send(&router, get_req("/t/json")).await;
    assert_eq!(status.as_u16(), 405);
    assert_eq!(assert_api_error(&headers, &body), "METHOD_NOT_ALLOWED");
    let (status, ..) = send(&router, get_req("/api/v2/health")).await;
    assert_eq!(status.as_u16(), 404);
}

#[tokio::test]
async fn extractors_map_every_rejection() {
    let router = router();
    let cases = [
        (json_req("POST", "/t/json", "{"), 400, "INVALID_JSON"),
        (json_req("POST", "/t/json", ""), 400, "INVALID_JSON"),
        (
            json_req("POST", "/t/json", r#"{"name":"a","qty":"x"}"#),
            422,
            "VALIDATION_FAILED",
        ),
        (
            json_req("POST", "/t/json", r#"{"name":"a","qty":1,"x":1}"#),
            422,
            "VALIDATION_FAILED",
        ),
        (
            Request::builder()
                .method("POST")
                .uri("/t/json")
                .header("content-type", "text/plain")
                .body(Body::from("{}"))
                .unwrap(),
            415,
            "UNSUPPORTED_MEDIA_TYPE",
        ),
        (
            Request::builder()
                .method("POST")
                .uri("/t/json")
                .body(Body::from("{}"))
                .unwrap(),
            415,
            "UNSUPPORTED_MEDIA_TYPE",
        ),
        (get_req("/t/query?limit=abc"), 422, "VALIDATION_FAILED"),
        (get_req("/t/query"), 422, "VALIDATION_FAILED"),
        (get_req("/t/path/xyz"), 422, "VALIDATION_FAILED"),
    ];
    for (request, status, code) in cases {
        let uri = request.uri().to_string();
        let (got, headers, body) = send(&router, request).await;
        assert_eq!(got.as_u16(), status, "{uri}");
        assert_eq!(assert_api_error(&headers, &body), code, "{uri}");
    }
    let (status, _, body) = send(
        &router,
        json_req("POST", "/t/json", r#"{"name":"a","qty":3}"#),
    )
    .await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(json_of(&body)["qty"], 3);
    let (_, _, body) = send(
        &router,
        json_req("POST", "/t/json", r#"{"name":"RAHASIA","qty":"x"}"#),
    )
    .await;
    let value = json_of(&body);
    assert_eq!(value["details"]["fields"][0]["field"], "qty");
    assert!(!value.to_string().contains("RAHASIA"));
}

#[tokio::test]
async fn oversized_bodies_are_rejected_before_the_handler() {
    let gauge = Arc::new(Gauge::default());
    let router = test_router(&lazy_state(), &gauge, None);
    let limit = 1024 * 1024;
    // Content-Length terlalu besar.
    let big = vec![b'a'; limit + 1];
    let request = Request::builder()
        .method("POST")
        .uri("/t/bytes")
        .header("content-length", big.len())
        .body(Body::from(big))
        .unwrap();
    let (status, headers, body) = send(&router, request).await;
    assert_eq!(status.as_u16(), 413);
    assert_eq!(assert_api_error(&headers, &body), "PAYLOAD_TOO_LARGE");
    // Tepat di batas lolos.
    let exact = vec![b'a'; limit];
    let request = Request::builder()
        .method("POST")
        .uri("/t/bytes")
        .body(Body::from(exact))
        .unwrap();
    let (status, _, body) = send(&router, request).await;
    assert_eq!(
        (status.as_u16(), body.as_ref()),
        (200, limit.to_string().as_bytes())
    );
    // Tanpa Content-Length tetap dipotong oleh `Limited` saat badan dibaca.
    let request = Request::builder()
        .method("POST")
        .uri("/t/json")
        .header("content-type", "application/json")
        .body(Body::from(vec![b' '; limit + 1]))
        .unwrap();
    let (status, headers, body) = send(&router, request).await;
    assert_eq!(status.as_u16(), 413);
    assert_eq!(assert_api_error(&headers, &body), "PAYLOAD_TOO_LARGE");
}

#[tokio::test]
async fn security_headers_on_success_and_error_without_server_leaks() {
    let router = router();
    for uri in ["/api/v1/health", "/tidak/ada", "/t/domain/internal"] {
        let (_, headers, _) = send(&router, get_req(uri)).await;
        assert_eq!(headers["x-content-type-options"], "nosniff", "{uri}");
        assert_eq!(headers["referrer-policy"], "no-referrer", "{uri}");
        assert_eq!(
            headers["content-security-policy"], "default-src 'none'; frame-ancestors 'none'",
            "{uri}"
        );
        assert_eq!(headers["cache-control"], "no-store", "{uri}");
        for forbidden in ["server", "x-powered-by", "access-control-allow-origin"] {
            assert!(!headers.contains_key(forbidden), "{uri} {forbidden}");
        }
    }
    let (_, headers, _) = send(&router, get_req("/t/cache")).await;
    assert_eq!(headers["cache-control"], "max-age=60");
}

#[tokio::test]
async fn health_is_documented_json() {
    let router = router();
    let (status, _, body) = send(&router, get_req("/api/v1/health")).await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(json_of(&body), serde_json::json!({"status": "ok"}));
}

#[tokio::test]
async fn declared_content_length_is_checked_against_the_limit_exactly() {
    let gauge = Arc::new(Gauge::default());
    let router = test_router(&lazy_state(), &gauge, None);
    let limit = 1024 * 1024_usize;
    let declared = |length: usize| {
        Request::builder()
            .method("POST")
            .uri("/t/untouched")
            .header("content-length", length)
            .body(Body::empty())
            .unwrap()
    };
    for (length, status) in [
        (limit - 1, 200),
        (limit, 200),
        (limit + 1, 413),
        (limit * 10, 413),
    ] {
        let before = gauge.calls.load(std::sync::atomic::Ordering::SeqCst);
        let (got, ..) = send(&router, declared(length)).await;
        let after = gauge.calls.load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(got.as_u16(), status, "{length}");
        assert_eq!(after - before, usize::from(status == 200), "{length}");
    }
}

#[tokio::test]
async fn valid_query_and_path_parameters_reach_the_handler() {
    let router = router();
    let (status, _, body) = send(&router, get_req("/t/query?limit=5")).await;
    assert_eq!(
        (status.as_u16(), json_of(&body)),
        (200, serde_json::json!(5))
    );
    let (status, _, body) = send(&router, get_req("/t/path/42")).await;
    assert_eq!(
        (status.as_u16(), json_of(&body)),
        (200, serde_json::json!(42))
    );
}
