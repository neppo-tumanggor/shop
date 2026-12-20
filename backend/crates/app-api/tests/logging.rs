//! TC-070 (P4, P9): Request_Id dan kebersihan log.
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
async fn valid_request_id_is_reused_and_invalid_is_replaced() {
    let router = router();
    let with = |value: &str| {
        Request::builder()
            .uri("/t/ok")
            .header("x-request-id", value)
            .body(Body::empty())
            .unwrap()
    };
    let (_, headers, _) = send(&router, with("abc-12345_XYZ")).await;
    assert_eq!(headers.get_all("x-request-id").iter().count(), 1);
    assert_eq!(headers["x-request-id"], "abc-12345_XYZ");
    for bad in ["x", "has space here", &"z".repeat(65)] {
        let (_, headers, _) = send(&router, with(bad)).await;
        assert_eq!(headers.get_all("x-request-id").iter().count(), 1);
        let id = headers["x-request-id"].to_str().unwrap();
        assert_ne!(id, bad);
        assert_eq!(uuid::Uuid::parse_str(id).unwrap().get_version_num(), 7);
    }
    // Juga pada respons error dan panic.
    for uri in ["/tidak/ada", "/t/panic"] {
        let (_, headers, _) = send(&router, get_req(uri)).await;
        assert!(headers.contains_key("x-request-id"), "{uri}");
    }
}

#[tokio::test]
async fn p9_logs_carry_request_id_and_route_template_but_never_request_data() {
    let router = router();
    let (logs, _guard) = capture_logs();
    let sentinel = "SENTINEL-9f3a7c21";
    let request = Request::builder()
        .method("GET")
        .uri(format!("/t/item/{sentinel}?q={sentinel}"))
        .header("cookie", format!("sesi={sentinel}"))
        .header("authorization", format!("Bearer {sentinel}"))
        .header("x-request-id", "id-uji-12345")
        .body(Body::from(sentinel))
        .unwrap();
    let (status, ..) = send(&router, request).await;
    assert_eq!(status.as_u16(), 200);
    let body = format!("{{\"name\":\"{sentinel}\",\"qty\":\"x\"}}");
    send(&router, json_req("POST", "/t/json", &body)).await;
    let (status, ..) = send(&router, get_req(&format!("/tidak/ada/{sentinel}"))).await;
    assert_eq!(status.as_u16(), 404);

    let text = logs.text();
    assert!(!text.contains(sentinel), "{text}");
    let finals: Vec<_> = logs
        .lines()
        .into_iter()
        .filter(|l| l["fields"]["message"] == "permintaan selesai")
        .collect();
    assert_eq!(finals.len(), 3, "isi log: {text}");
    let first = &finals[0];
    assert_eq!(first["fields"]["route"], "/t/item/{id}");
    assert_eq!(first["fields"]["method"], "GET");
    assert_eq!(first["fields"]["status"], 200);
    assert!(first["fields"]["duration_ms"].is_u64());
    assert_eq!(first["span"]["request_id"], "id-uji-12345");
    assert_eq!(finals[2]["fields"]["route"], "unmatched");
    // Setiap baris log permintaan memuat request_id.
    assert!(
        logs.lines()
            .iter()
            .all(|l| l["span"]["request_id"].is_string())
    );
}
