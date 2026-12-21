//! Binary API: konfigurasi → log → pool → penangan sinyal → server → shutdown (SPEC-005 C1).
//!
//! `app-api openapi` mencetak dokumen `OpenAPI` tanpa konfigurasi atau database.

use std::process::ExitCode;
use std::sync::Arc;

use app_api::auth::AdminRuntime;
use app_api::config::ApiConfig;
use app_api::lifecycle::{SHUTDOWN_GRACE, StopSignals, serve};
use app_api::{AppState, build_router, db, openapi};
use domain_admin_access::{AccessSettings, AdminAccess, Argon2Hasher, SecretBox};
use shared_kernel::SystemClock;
use tracing_subscriber::EnvFilter;

// Dependensi ini dipakai oleh crate pustaka dan target uji, bukan oleh binary.
use axum as _;
use http_body_util as _;
use outbox as _;
use secret_box as _;
use serde as _;
use serde_json as _;
use serde_path_to_error as _;
use sqlx as _;
use thiserror as _;
use time as _;
use tower as _;
use tower_http as _;
use tracing as _;
use utoipa as _;
use utoipa_axum as _;
use uuid as _;

/// Menyalakan log terstruktur JSON; level dari `RUST_LOG` (bawaan `info`).
fn init_tracing() -> Result<(), String> {
    let filter = match std::env::var("RUST_LOG") {
        Ok(value) => EnvFilter::try_new(value).map_err(|e| format!("RUST_LOG tidak valid: {e}"))?,
        Err(_) => EnvFilter::new("info"),
    };
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .try_init()
        .map_err(|e| format!("gagal menyalakan log: {e}"))
}

fn fail(message: &str) -> ExitCode {
    eprintln!("app-api: {message}");
    ExitCode::FAILURE
}

#[tokio::main]
async fn main() -> ExitCode {
    if std::env::args().nth(1).as_deref() == Some("openapi") {
        print!("{}", openapi::openapi_json());
        return ExitCode::SUCCESS;
    }
    let config = match ApiConfig::from_env() {
        Ok(config) => config,
        Err(error) => return fail(&error.to_string()),
    };
    if let Err(message) = init_tracing() {
        return fail(&message);
    }
    let pool = match db::connect(&config.database_url).await {
        Ok(pool) => pool,
        Err(error) => return fail(&error.to_string()),
    };
    let signals = match StopSignals::install() {
        Ok(signals) => signals,
        Err(error) => return fail(&format!("tidak dapat memasang penangan sinyal: {error}")),
    };
    let listener = match tokio::net::TcpListener::bind(config.bind).await {
        Ok(listener) => listener,
        Err(error) => {
            return fail(&format!(
                "tidak dapat mendengarkan di {}: {error}",
                config.bind
            ));
        }
    };
    let secrets = match SecretBox::from_env_value(config.secret_key.expose()) {
        Ok(secrets) => secrets,
        Err(error) => return fail(&error.to_string()),
    };
    let hasher = match Argon2Hasher::standard() {
        Ok(hasher) => hasher,
        Err(error) => return fail(&format!("hasher kata sandi gagal dibuat: {error}")),
    };
    let clock = Arc::new(SystemClock);
    let access = AdminAccess::new(
        pool.clone(),
        clock.clone(),
        hasher,
        secrets,
        AccessSettings::default(),
    );
    let admin = AdminRuntime::new(access, config.public_origin.clone());
    let state = AppState::new(
        pool,
        clock,
        admin,
        Arc::new(file_store::LocalFileStore::new(
            config.file_store_root.clone(),
        )),
    );
    let app = build_router(&state);
    tracing::info!(bind = %config.bind, "api siap");
    match serve(
        listener,
        app,
        Arc::clone(&state.lifecycle),
        signals.wait(),
        SHUTDOWN_GRACE,
    )
    .await
    {
        Ok(()) => {
            tracing::info!("api berhenti dengan rapi");
            ExitCode::SUCCESS
        }
        Err(error) => {
            tracing::error!(error = %error, "api berhenti dengan galat");
            ExitCode::FAILURE
        }
    }
}
