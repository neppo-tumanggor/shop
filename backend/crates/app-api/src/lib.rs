//! Fondasi API HTTP (SPEC-005): error seragam, tumpukan middleware, rute `health`/`ready`,
//! statistik internal, siklus hidup, dan dokumen `OpenAPI`.
//!
//! Pustaka ini membentuk `Router` yang dapat diuji tanpa membuka port; `main.rs` hanya
//! menyambungkan konfigurasi, log, database, dan server.

pub mod auth;
pub mod config;
pub mod db;
pub mod errors;
pub mod extract;
pub mod lifecycle;
pub mod middleware;
pub mod openapi;
pub mod routes;
pub mod state;
pub mod stats;

pub use errors::ApiError;
pub use middleware::{with_middleware, with_middleware_tuned};
pub use state::AppState;

/// Router lengkap untuk produksi: semua rute dibungkus tumpukan middleware.
pub fn build_router(state: &AppState) -> axum::Router {
    let router = routes::app_routes().with_state(state.clone());
    with_middleware(router, state)
}
