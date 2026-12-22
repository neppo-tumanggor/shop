//! Pembantu uji integrasi: rute uji, status tanpa database, dan penangkap log.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use app_api::auth::AdminRuntime;
use app_api::errors::ApiError;
use app_api::extract::{ApiJson, ApiPath, ApiQuery, Validate};
use app_api::routes::app_routes;
use app_api::{AppState, with_middleware, with_middleware_tuned};
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use domain_admin_access::{AccessSettings, AdminAccess, Argon2Hasher, SecretBox};
use serde::Deserialize;
use shared_kernel::{DomainError, ErrorKind, SystemClock};
use sqlx::PgPool;
use tower::ServiceExt;

/// Penghitung handler yang sedang berjalan bersamaan untuk uji beban.
#[derive(Default)]
pub struct Gauge {
    pub current: AtomicUsize,
    pub max: AtomicUsize,
    pub calls: AtomicUsize,
}

#[derive(Debug, thiserror::Error)]
#[error("rahasia internal: SELECT password FROM users")]
pub struct Fake(pub ErrorKind);

impl DomainError for Fake {
    fn code(&self) -> &'static str {
        "FAKE_CODE"
    }
    fn kind(&self) -> ErrorKind {
        self.0
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thing {
    pub name: String,
    pub qty: u32,
}

impl Validate for Thing {}

#[derive(Debug, Deserialize)]
pub struct Paging {
    pub limit: u16,
}

impl Validate for Paging {}

#[derive(Debug, Deserialize)]
pub struct IdPath(pub u32);

impl Validate for IdPath {}

pub fn lazy_pool() -> PgPool {
    sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(Duration::from_millis(200))
        .connect_lazy("postgres://x:y@127.0.0.1:1/none")
        .unwrap()
}

pub fn admin_runtime(pool: &PgPool, clock: Arc<SystemClock>) -> AdminRuntime {
    let hasher = Argon2Hasher::with_params(8, 1, 1).unwrap();
    let secrets = SecretBox::from_key(&[7u8; 32]);
    let access = AdminAccess::new(
        pool.clone(),
        clock,
        hasher,
        secrets,
        AccessSettings::default(),
    );
    AdminRuntime::new(access, "https://toko.test")
}

pub fn state_with(pool: PgPool) -> AppState {
    let clock = Arc::new(SystemClock);
    let admin = admin_runtime(&pool, Arc::clone(&clock));
    let shared: Arc<dyn shared_kernel::Clock> = clock;
    AppState::new(
        pool,
        Arc::clone(&shared),
        admin,
        Arc::new(file_store::MemoryFileStore::new(shared)),
    )
}

pub fn lazy_state() -> AppState {
    state_with(lazy_pool())
}

fn kind_of(text: &str) -> ErrorKind {
    match text {
        "validation" => ErrorKind::Validation,
        "not_found" => ErrorKind::NotFound,
        "conflict" => ErrorKind::Conflict,
        "unauthorized" => ErrorKind::Unauthorized,
        "forbidden" => ErrorKind::Forbidden,
        "rate_limited" => ErrorKind::RateLimited,
        _ => ErrorKind::Internal,
    }
}

/// Router uji: rute produksi + rute uji, dibungkus tumpukan middleware (design: Testing Strategy).
pub fn test_router(state: &AppState, gauge: &Arc<Gauge>, max_in_flight: Option<usize>) -> Router {
    let tracked = Arc::clone(gauge);
    let routes = Router::new()
        .route("/t/ok", get(|| async { "ok" }))
        .route("/t/panic", get(|| async { panic_now() }))
        .route(
            "/t/slow",
            get(|State(g): State<Arc<Gauge>>| async move {
                g.calls.fetch_add(1, Ordering::SeqCst);
                let now = g.current.fetch_add(1, Ordering::SeqCst) + 1;
                g.max.fetch_max(now, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_secs(5)).await;
                g.current.fetch_sub(1, Ordering::SeqCst);
                "slow"
            }),
        )
        .route(
            "/t/forever",
            get(|| async {
                tokio::time::sleep(Duration::from_secs(3600)).await;
                "never"
            }),
        )
        .route("/t/item/{id}", get(|| async { "item" }))
        .route(
            "/t/domain/{kind}",
            get(
                |axum::extract::Path(kind): axum::extract::Path<String>| async move {
                    Err::<&'static str, _>(ApiError::from_domain(&Fake(kind_of(&kind))))
                },
            ),
        )
        .route(
            "/t/json",
            post(|ApiJson(thing): ApiJson<Thing>| async move {
                Json(serde_json::json!({"name": thing.name, "qty": thing.qty}))
            }),
        )
        .route(
            "/t/query",
            get(|ApiQuery(p): ApiQuery<Paging>| async move { Json(p.limit) }),
        )
        .route(
            "/t/path/{id}",
            get(|ApiPath(IdPath(id)): ApiPath<IdPath>| async move { Json(id) }),
        )
        .route(
            "/t/cache",
            get(|| async { ([("cache-control", "max-age=60")], "cached") }),
        )
        .route(
            "/t/untouched",
            post(|State(g): State<Arc<Gauge>>| async move {
                g.calls.fetch_add(1, Ordering::SeqCst);
                "tidak membaca badan"
            }),
        )
        .route(
            "/t/bytes",
            post(|body: Bytes| async move { body.len().to_string() }),
        )
        .with_state(tracked);
    let app = app_routes().with_state(state.clone()).merge(routes);
    match max_in_flight {
        Some(max) => with_middleware_tuned(app, state, max),
        None => with_middleware(app, state),
    }
}

#[allow(clippy::panic)] // Panic disengaja untuk uji isolasi.
fn panic_now() -> &'static str {
    panic!("meledak dengan sengaja")
}

pub async fn send(router: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, Bytes) {
    let response = router.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
    (parts.status, parts.headers, bytes)
}

pub fn get_req(uri: &str) -> Request<Body> {
    Request::builder().uri(uri).body(Body::empty()).unwrap()
}

pub fn json_req(method: &str, uri: &str, body: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap()
}

pub fn json_of(bytes: &Bytes) -> serde_json::Value {
    serde_json::from_slice(bytes).unwrap()
}

/// Memastikan badan adalah Api_Error yang sah dan mengembalikan kodenya.
pub fn assert_api_error(headers: &HeaderMap, bytes: &Bytes) -> String {
    assert_eq!(headers["content-type"], "application/json");
    let value = json_of(bytes);
    let object = value.as_object().unwrap();
    assert_eq!(object.len(), 3, "{value}");
    let code = object["code"].as_str().unwrap().to_owned();
    assert!(
        !code.is_empty() && code.chars().all(|c| c.is_ascii_uppercase() || c == '_'),
        "{code}"
    );
    assert!(!object["message"].as_str().unwrap().is_empty());
    assert!(object.contains_key("details"));
    code
}

/// Penangkap keluaran `tracing` (semua level) ke penyangga.
#[derive(Clone, Default)]
pub struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl LogBuffer {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }

    pub fn lines(&self) -> Vec<serde_json::Value> {
        self.text()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }
}

thread_local! {
    static CURRENT: std::cell::RefCell<Option<LogBuffer>> = const { std::cell::RefCell::new(None) };
}

/// Penulis global yang mengarahkan keluaran ke penyangga milik thread uji yang sedang berjalan.
#[derive(Clone, Copy)]
struct RoutedWriter;

impl std::io::Write for RoutedWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        CURRENT.with(|current| {
            if let Some(buffer) = current.borrow().as_ref() {
                buffer.0.lock().unwrap().extend_from_slice(buf);
            }
        });
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for RoutedWriter {
    type Writer = RoutedWriter;
    fn make_writer(&'a self) -> Self::Writer {
        *self
    }
}

/// Mengosongkan penyangga thread saat uji selesai.
pub struct CaptureGuard;

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        CURRENT.with(|current| *current.borrow_mut() = None);
    }
}

/// Memasang penangkap log untuk thread uji ini (runtime `current_thread`). Subscriber global
/// dipasang sekali agar cache minat `tracing` tidak berubah antar uji paralel.
pub fn capture_logs() -> (LogBuffer, CaptureGuard) {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    INSTALL.call_once(|| {
        let subscriber = tracing_subscriber::fmt()
            .json()
            .with_span_list(true)
            .with_current_span(true)
            .with_max_level(tracing::Level::TRACE)
            .with_writer(RoutedWriter)
            .finish();
        tracing::subscriber::set_global_default(subscriber).unwrap();
    });
    let buffer = LogBuffer::default();
    CURRENT.with(|current| *current.borrow_mut() = Some(buffer.clone()));
    (buffer, CaptureGuard)
}
