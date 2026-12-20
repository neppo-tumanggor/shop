//! `GET /api/v1/health`: tanda proses hidup (tanpa menyentuh database).

use axum::Json;
use serde::Serialize;
use utoipa::ToSchema;

/// Badan respons `health`.
#[derive(Debug, Serialize, ToSchema)]
pub struct HealthResponse {
    /// Selalu `ok`.
    pub status: String,
}

/// Proses hidup.
#[utoipa::path(
    get,
    path = "/health",
    operation_id = "getHealth",
    tag = "system",
    summary = "Memeriksa proses API hidup",
    responses(
        (status = 200, description = "Proses hidup", body = HealthResponse,
         example = json!({"status": "ok"}))
    ),
    extensions(("x-permission" = json!("public")))
)]
pub async fn get_health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_owned(),
    })
}
