//! SPEC-013 di lapisan HTTP: pencarian, saran, sitemap, dan filter harga (TC-165, TC-166, TC-168).
#![allow(
    unused_crate_dependencies,
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::assert_is_empty,
    clippy::doc_markdown,
    clippy::similar_names
)]

mod common;

use std::net::SocketAddr;
use std::sync::Arc;

use app_api::auth::AdminRuntime;
use app_api::{AppState, build_router};
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use domain_admin_access::{AccessSettings, AdminAccess, Argon2Hasher, SecretBox};
use domain_catalog::{NewCategory, NewProduct, Options, VariantInput};
use serde_json::Value;
use shared_kernel::{AdminUserId, Rupiah, SystemClock};
use sqlx::PgPool;
use tower::ServiceExt;

struct World {
    app: Router,
    state: AppState,
}

fn world(pool: PgPool) -> World {
    let access = AdminAccess::new(
        pool.clone(),
        Arc::new(SystemClock),
        Argon2Hasher::with_params(64, 1, 1).unwrap(),
        SecretBox::from_key(&[7; 32]),
        AccessSettings::default(),
    );
    let admin = AdminRuntime::new(access, "https://toko.test");
    let files = Arc::new(file_store::MemoryFileStore::new(Arc::new(SystemClock)));
    let state = AppState::new(pool, Arc::new(SystemClock), admin, files);
    World {
        app: build_router(&state),
        state,
    }
}

impl World {
    async fn get(&self, path: &str) -> (StatusCode, axum::http::HeaderMap, Value) {
        let mut request = Request::builder()
            .uri(format!("/api/v1{path}"))
            .body(Body::empty())
            .unwrap();
        request.extensions_mut().insert(ConnectInfo(
            "203.0.113.9:4000".parse::<SocketAddr>().unwrap(),
        ));
        let response = self.app.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (parts.status, parts.headers, json)
    }

    async fn seed(&self) {
        let actor = AdminUserId::new();
        let catalog = &self.state.catalog;
        let category = catalog
            .categories
            .create(
                actor,
                NewCategory {
                    name: "Pakaian".to_owned(),
                    slug: None,
                    description: None,
                    parent_id: None,
                    active: true,
                },
            )
            .await
            .unwrap()
            .category
            .id;
        for (name, prices) in [
            ("Kaos Polos", vec![50_000, 60_000]),
            ("Kaos Batik", vec![150_000]),
        ] {
            let variants = prices
                .iter()
                .enumerate()
                .map(|(i, price)| VariantInput {
                    id: None,
                    sku: None,
                    options: Options::from_pairs([("Ukuran", format!("U{i}"))]),
                    price: Rupiah::new(*price).unwrap(),
                    weight_gram: 100,
                    active: true,
                })
                .collect();
            catalog
                .products
                .create(
                    actor,
                    NewProduct {
                        name: name.to_owned(),
                        category_id: category,
                        slug: None,
                        description: None,
                        active: true,
                        variants,
                        images: Vec::new(),
                    },
                )
                .await
                .unwrap();
        }
    }
}

fn field_of(body: &Value) -> Vec<(String, String)> {
    body["details"]["fields"]
        .as_array()
        .map_or_else(Vec::new, |a| {
            a.iter()
                .map(|f| {
                    (
                        f["field"].as_str().unwrap().to_owned(),
                        f["code"].as_str().unwrap().to_owned(),
                    )
                })
                .collect()
        })
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc165_search_returns_cards_without_internal_data_or_cookies(pool: PgPool) {
    let w = world(pool);
    w.seed().await;
    let (status, headers, body) = w.get("/search?q=kaos").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["items"].as_array().unwrap().len(), 2);
    assert!(body["next_cursor"].is_null());
    assert_eq!(headers["cache-control"], "no-store");
    assert!(!headers.contains_key("set-cookie"));
    let text = body.to_string();
    for forbidden in [
        "sku",
        "weight",
        "on_hand",
        "reserved",
        "active",
        "created_at",
        "updated_at",
    ] {
        assert!(!text.contains(forbidden), "bocor: {forbidden}");
    }
    let first = &body["items"][0];
    assert!(first["in_stock"].is_boolean());
    assert_eq!(first["category"]["slug"], "pakaian");

    // Filter harga: hanya yang punya varian dalam rentang.
    let (_, _, body) = w.get("/search?q=kaos&price_min=100000").await;
    let names: Vec<_> = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Kaos Batik"]);
    let (_, _, body) = w.get("/products?price_min=55000&price_max=70000").await;
    let names: Vec<_> = body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Kaos Polos"]);
    // Tanpa filter, perilaku lama.
    let (_, _, body) = w.get("/products").await;
    assert_eq!(body["items"].as_array().unwrap().len(), 2);
    // Pencarian tanpa hasil tetap 200 dan kosong.
    let (status, _, body) = w.get("/search?q=tidak-ada").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["items"].as_array().unwrap().is_empty());
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc165_invalid_parameters_are_422_on_the_matching_field(pool: PgPool) {
    let w = world(pool);
    let long = "a".repeat(81);
    let cases: Vec<(String, &str)> = vec![
        ("/search".to_owned(), "q"),
        ("/search?q=a".to_owned(), "q"),
        (format!("/search?q={long}"), "q"),
        ("/search?q=ka%00os".to_owned(), "q"),
        ("/search?q=a1+b2+c3+d4+e5+f6+g7+h8+i9".to_owned(), "q"),
        ("/search/suggestions?q=a".to_owned(), "q"),
        ("/search/suggestions".to_owned(), "q"),
        ("/search?q=kaos&price_min=abc".to_owned(), "price_min"),
        ("/search?q=kaos&price_min=1.5".to_owned(), "price_min"),
        ("/search?q=kaos&price_max=%2B5".to_owned(), "price_max"),
        ("/search?q=kaos&price_min=-1".to_owned(), "price_min"),
        ("/search?q=kaos&price_max=-1".to_owned(), "price_max"),
        (
            "/search?q=kaos&price_min=20&price_max=10".to_owned(),
            "price_min",
        ),
        (
            "/products?price_min=20&price_max=10".to_owned(),
            "price_min",
        ),
        ("/products?price_max=x".to_owned(), "price_max"),
        (
            "/products?price_min=99999999999999999999".to_owned(),
            "price_min",
        ),
        ("/products?sort=relevance".to_owned(), "sort"),
        ("/search?q=kaos&sort=acak".to_owned(), "sort"),
        ("/search?q=kaos&limit=0".to_owned(), "limit"),
        ("/search?q=kaos&cursor=rusak".to_owned(), "cursor"),
    ];
    for (path, field) in cases {
        let (status, _, body) = w.get(&path).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}: {body}");
        let fields = field_of(&body);
        assert!(fields.iter().any(|(f, _)| f == field), "{path}: {body}");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc165_suggestions_and_sitemap_have_the_documented_shape(pool: PgPool) {
    let w = world(pool);
    w.seed().await;
    let (status, headers, body) = w.get("/search/suggestions?q=kaos").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["products"].as_array().unwrap().len(), 2);
    assert!(body["categories"].as_array().unwrap().is_empty());
    assert_eq!(body["products"][0].as_object().unwrap().len(), 2);
    assert!(!headers.contains_key("set-cookie"));
    let (_, _, body) = w.get("/search/suggestions?q=pakaian").await;
    assert_eq!(body["categories"][0]["slug"], "pakaian");

    let (status, headers, body) = w.get("/sitemap").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["categories"], serde_json::json!(["pakaian"]));
    assert_eq!(body["products"].as_array().unwrap().len(), 2);
    assert_eq!(headers["cache-control"], "no-store");
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc168_search_terms_never_reach_the_logs(pool: PgPool) {
    let w = world(pool);
    w.seed().await;
    let (logs, _guard) = common::capture_logs();
    let sentinel = "rahasia9f3a7c21";
    w.get(&format!("/search?q={sentinel}")).await;
    w.get(&format!("/search/suggestions?q={sentinel}")).await;
    w.get(&format!("/search?q={sentinel}&price_min=abc")).await;
    let text = logs.text();
    assert!(!text.contains(sentinel), "{text}");
    assert!(
        text.contains("/search"),
        "log permintaan memakai templat rute: {text}"
    );
}
