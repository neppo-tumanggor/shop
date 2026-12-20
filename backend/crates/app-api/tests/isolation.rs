//! TC-029 (P1), TC-071 (P5, P6): panic, timeout, beban, pembatalan klien.
#![allow(
    unused_crate_dependencies,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::assert_is_empty,
    clippy::similar_names,
    clippy::doc_markdown,
    clippy::panic
)]

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use common::*;
use tokio::task::JoinSet;

#[tokio::test]
async fn resilience_tc029_a_panic_does_not_disturb_100_other_requests() {
    let state = lazy_state();
    let router = test_router(&state, &Arc::new(Gauge::default()), None);
    let (solo_status, _, solo_body) = send(&router, get_req("/t/item/1")).await;
    let (logs, _guard) = capture_logs();
    let mut set = JoinSet::new();
    for i in 0..101_u32 {
        let router = router.clone();
        set.spawn(async move {
            let uri = if i == 50 {
                "/t/panic".to_owned()
            } else {
                format!("/t/item/{i}")
            };
            let (status, headers, body) = send(&router, get_req(&uri)).await;
            (i, status, headers, body)
        });
    }
    while let Some(result) = set.join_next().await {
        let (i, status, headers, body) = result.unwrap();
        assert!(headers.contains_key("x-request-id"));
        if i == 50 {
            assert_eq!(status.as_u16(), 500);
            assert_eq!(assert_api_error(&headers, &body), "INTERNAL_ERROR");
            assert!(!String::from_utf8_lossy(&body).contains("meledak"));
        } else {
            assert_eq!((status, body.clone()), (solo_status, solo_body.clone()));
        }
    }
    assert_eq!(state.stats.snapshot().panics, 1);
    // Setelah panic, permintaan baru tetap normal.
    let (status, ..) = send(&router, get_req("/t/ok")).await;
    assert_eq!(status.as_u16(), 200);
    // Panic dicatat `error` dengan request_id dan rute, tanpa data permintaan.
    let errors: Vec<_> = logs
        .lines()
        .into_iter()
        .filter(|l| l["level"] == "ERROR")
        .collect();
    assert_eq!(errors.len(), 1, "{}", logs.text());
    assert!(
        errors[0]["span"]["request_id"]
            .as_str()
            .is_some_and(|id| !id.is_empty())
    );
    assert!(
        errors[0]["fields"]["panic"]
            .as_str()
            .unwrap()
            .contains("meledak")
    );
}

#[tokio::test(start_paused = true)]
async fn handlers_past_the_deadline_get_504_and_are_cancelled() {
    let state = lazy_state();
    let router = test_router(&state, &Arc::new(Gauge::default()), None);
    let started = tokio::time::Instant::now();
    let (status, headers, body) = send(&router, get_req("/t/forever")).await;
    assert_eq!(status.as_u16(), 504);
    assert_eq!(assert_api_error(&headers, &body), "REQUEST_TIMEOUT");
    assert_eq!(started.elapsed(), Duration::from_secs(10));
    assert_eq!(state.stats.snapshot().timeouts, 1);
}

#[tokio::test(start_paused = true)]
async fn p6_300_slow_requests_run_at_most_256_and_the_rest_get_503() {
    let state = lazy_state();
    let gauge = Arc::new(Gauge::default());
    let router = test_router(&state, &gauge, None);
    let mut set = JoinSet::new();
    for _ in 0..300 {
        let router = router.clone();
        set.spawn(async move { send(&router, get_req("/t/slow")).await });
    }
    let (mut ok, mut shed) = (0, 0);
    while let Some(result) = set.join_next().await {
        let (status, headers, body) = result.unwrap();
        match status.as_u16() {
            200 => ok += 1,
            503 => {
                shed += 1;
                assert_eq!(headers["retry-after"], "1");
                assert_eq!(assert_api_error(&headers, &body), "SERVICE_OVERLOADED");
            }
            other => panic!("status tak terduga {other}"),
        }
    }
    assert_eq!((ok, shed), (256, 44));
    assert_eq!(gauge.max.load(Ordering::SeqCst), 256);
    assert_eq!(gauge.calls.load(Ordering::SeqCst), 256);
    let snapshot = state.stats.snapshot();
    assert_eq!(snapshot.shed, 44);
    assert_eq!(snapshot.in_flight, 0);
    // Izin kembali: permintaan berikutnya lolos.
    let (status, ..) = send(&router, get_req("/t/slow")).await;
    assert_eq!(status.as_u16(), 200);
}

#[tokio::test(start_paused = true)]
async fn permits_are_released_after_panic_and_cancellation() {
    let state = lazy_state();
    let router = test_router(&state, &Arc::new(Gauge::default()), Some(2));
    for _ in 0..5 {
        let (status, ..) = send(&router, get_req("/t/panic")).await;
        assert_eq!(status.as_u16(), 500);
    }
    // Pembatalan oleh klien: future dijatuhkan, log `debug`, bukan `error`.
    let (logs, _guard) = capture_logs();
    for _ in 0..5 {
        let request = tower::ServiceExt::oneshot(router.clone(), get_req("/t/forever"));
        let cancelled = tokio::time::timeout(Duration::from_secs(1), request).await;
        assert!(cancelled.is_err());
    }
    let (status, ..) = send(&router, get_req("/t/ok")).await;
    assert_eq!(status.as_u16(), 200);
    let lines = logs.lines();
    assert!(lines.iter().all(|l| l["level"] != "ERROR"));
    assert!(lines.iter().any(|l| l["level"] == "DEBUG"));
    assert_eq!(state.stats.snapshot().in_flight, 0);
}
