//! Rute API. Semua rute bisnis didaftarkan lewat [`api_router`] (`OpenApiRouter`), sehingga rute
//! dan dokumentasinya lahir bersama (SPEC-005 Requirement 8.1).
//!
//! # Contoh: membuat endpoint baru
//!
//! ```ignore
//! /// Badan masukan: tolak kolom tak dikenal dan validasi di batas API.
//! #[derive(Deserialize, ToSchema)]
//! #[serde(deny_unknown_fields)]
//! struct CreateThing { name: String }
//! impl Validate for CreateThing { /* kembalikan ValidationError bila perlu */ }
//!
//! #[utoipa::path(
//!     post, path = "/things", operation_id = "createThing", tag = "things",
//!     summary = "Membuat thing",
//!     responses((status = 201, description = "Dibuat", body = Thing, example = json!({...}))),
//!     extensions(("x-permission" = json!("customer")))   // atau public, order-token, nama izin admin
//! )]
//! async fn create_thing(ApiJson(input): ApiJson<CreateThing>) -> Result<(StatusCode, Json<Thing>), ApiError> {
//!     // Error domain: `.map_err(|e| ApiError::from_domain(&e))?`
//! }
//!
//! // Di `api_router()`: `.routes(routes!(create_thing))`
//! ```
//!
//! Operasi non-`public` wajib mendeklarasikan respons 401 dan 403 (404 untuk `order-token`);
//! `Doc_Lint` menggagalkan CI bila kurang.

pub mod admin_auth;
pub mod admin_categories;
pub mod admin_inventory;
pub mod admin_products;
pub mod admin_route;
pub mod admin_uploads;
pub mod admin_users;
pub mod catalog_products_public;
pub mod catalog_public;
pub mod catalog_search;
pub mod health;
pub mod internal;
pub mod media;

use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::openapi::ApiDoc;
use crate::state::AppState;
use utoipa::OpenApi;

/// Rute terdokumentasi (di bawah `/api/v1` saat dipasang di [`app_routes`]).
#[must_use]
pub fn api_router() -> OpenApiRouter<AppState> {
    let router = OpenApiRouter::with_openapi(ApiDoc::openapi()).routes(routes!(health::get_health));
    let router = admin_users::router(admin_auth::router(router));
    let router = catalog_public::router(admin_categories::router(router));
    let router = admin_inventory::router(admin_uploads::router(admin_products::router(router)));
    media::router(catalog_search::router(catalog_products_public::router(
        router,
    )))
}

/// Semua rute proses: rute terdokumentasi di bawah `/api/v1` ditambah rute internal.
pub fn app_routes() -> axum::Router<AppState> {
    let (documented, _doc) = api_router().split_for_parts();
    axum::Router::new()
        .nest("/api/v1", documented)
        .merge(internal::internal_router())
}
