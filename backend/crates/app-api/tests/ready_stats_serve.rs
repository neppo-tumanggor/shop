//! TC-072 (P7), TC-076: `ready`, shutdown, statistik; memerlukan PostgreSQL (`DATABASE_URL`).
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
use std::time::Duration;

use app_api::lifecycle::{ServeError, serve};
use common::*;
use sqlx::PgPool;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

#[sqlx::test(migrations = "../../migrations")]
async fn ready_is_200_with_database_and_503_after_it_dies(pool: PgPool) {
    let state = state_with(pool.clone());
    let router = test_router(&state, &Arc::new(Gauge::default()), None);
    let (status, _, body) = send(&router, get_req("/api/v1/ready")).await;
    assert_eq!(status.as_u16(), 200);
    assert_eq!(json_of(&body), serde_json::json!({"status": "ready"}));

    pool.close().await;
    let started = std::time::Instant::now();
    let (status, headers, body) = send(&router, get_req("/api/v1/ready")).await;
    assert_eq!(status.as_u16(), 503);
    assert_eq!(assert_api_error(&headers, &body), "NOT_READY");
    assert!(started.elapsed() < Duration::from_millis(1500));
    assert!(!String::from_utf8_lossy(&body).contains("pool"));
    // `health` tidak menyentuh database.
    let (status, ..) = send(&router, get_req("/api/v1/health")).await;
    assert_eq!(status.as_u16(), 200);
}

#[sqlx::test(migrations = "../../migrations")]
async fn p7_after_shutdown_begins_ready_is_503_and_health_stays_200(pool: PgPool) {
    let state = state_with(pool);
    let router = test_router(&state, &Arc::new(Gauge::default()), None);
    state.lifecycle.begin_shutdown();
    let (status, headers, body) = send(&router, get_req("/api/v1/ready")).await;
    assert_eq!(status.as_u16(), 503);
    assert_eq!(assert_api_error(&headers, &body), "NOT_READY");
    let (status, ..) = send(&router, get_req("/api/v1/health")).await;
    assert_eq!(status.as_u16(), 200);
}

#[sqlx::test(migrations = "../../migrations")]
async fn stats_report_counts_pool_and_outbox_without_personal_data(pool: PgPool) {
    let state = state_with(pool);
    let router = test_router(&state, &Arc::new(Gauge::default()), None);
    for uri in ["/t/ok", "/t/ok", "/tidak/ada", "/t/panic"] {
        send(&router, get_req(uri)).await;
    }
    let (status, _, body) = send(&router, get_req("/internal/stats?token=RAHASIA")).await;
    assert_eq!(status.as_u16(), 200);
    let stats = json_of(&body);
    assert_eq!(stats["requests"]["c2xx"], 2);
    assert_eq!(stats["requests"]["c4xx"], 1);
    assert_eq!(stats["requests"]["c5xx"], 1);
    assert_eq!(stats["panics"], 1);
    assert_eq!(stats["in_flight"], 1); // permintaan stats itu sendiri
    assert_eq!(stats["timeouts"], 0);
    assert_eq!(stats["shed"], 0);
    assert_eq!(stats["duration_ms_buckets"].as_array().unwrap().len(), 9);
    assert!(stats["pool"]["size"].as_u64().unwrap() >= 1);
    assert_eq!(stats["outbox"]["waiting"], 0);
    assert!(stats["outbox"]["oldest_waiting_age_s"].is_null());
    assert!(!stats.to_string().contains("RAHASIA"));
}

/// Mengirim satu permintaan HTTP/1.1 mentah dan mengembalikan seluruh respons sebagai teks.
async fn raw_get(address: std::net::SocketAddr, path: &str) -> String {
    let mut stream = TcpStream::connect(address).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).await.unwrap();
    text
}

#[tokio::test]
async fn serve_lets_running_requests_finish_within_the_grace_period() {
    let state = lazy_state();
    let router = test_router(&state, &Arc::new(Gauge::default()), None).route(
        "/t/short",
        axum::routing::get(|| async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            "selesai"
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = serve(
        listener,
        router,
        Arc::clone(&state.lifecycle),
        async move {
            let _ = stopped.await;
        },
        Duration::from_secs(5),
    );
    let client = async {
        let pending = raw_get(address, "/t/short");
        let signal = async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            stop.send(()).unwrap();
        };
        let (response, ()) = tokio::join!(pending, signal);
        response
    };
    let (served, response) = tokio::join!(server, client);
    served.unwrap();
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(response.ends_with("selesai"));
    assert!(state.lifecycle.is_shutting_down());
}

#[tokio::test]
async fn serve_gives_up_when_the_grace_period_is_exceeded() {
    let state = lazy_state();
    let router = test_router(&state, &Arc::new(Gauge::default()), None);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = serve(
        listener,
        router,
        Arc::clone(&state.lifecycle),
        async move {
            let _ = stopped.await;
        },
        Duration::from_millis(200),
    );
    let client = async {
        let _ = tokio::time::timeout(Duration::from_secs(3), raw_get(address, "/t/forever")).await;
    };
    let signal = async {
        tokio::time::sleep(Duration::from_millis(100)).await;
        stop.send(()).unwrap();
    };
    let (served, (), ()) = tokio::join!(server, client, signal);
    assert!(matches!(served, Err(ServeError::GraceExceeded)));
}

#[sqlx::test(migrations = "../../migrations")]
async fn stats_fail_with_a_plain_500_when_the_database_is_gone(pool: PgPool) {
    let state = state_with(pool.clone());
    let router = test_router(&state, &Arc::new(Gauge::default()), None);
    pool.close().await;
    let (status, headers, body) = send(&router, get_req("/internal/stats")).await;
    assert_eq!(status.as_u16(), 500);
    assert_eq!(assert_api_error(&headers, &body), "INTERNAL_ERROR");
}

#[tokio::test]
async fn ready_gives_up_after_one_second_when_the_database_does_not_answer() {
    let url = std::env::var("DATABASE_URL").unwrap();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect(&url)
        .await
        .unwrap();
    // Satu-satunya koneksi dipegang, sehingga `SELECT 1` menunggu tanpa jawaban.
    let held = pool.acquire().await.unwrap();
    let router = test_router(&state_with(pool.clone()), &Arc::new(Gauge::default()), None);
    let started = std::time::Instant::now();
    let (status, headers, body) = send(&router, get_req("/api/v1/ready")).await;
    assert_eq!(status.as_u16(), 503);
    assert_eq!(assert_api_error(&headers, &body), "NOT_READY");
    let waited = started.elapsed();
    assert!(
        waited >= Duration::from_millis(900) && waited < Duration::from_millis(2500),
        "{waited:?}"
    );
    drop(held);
}
