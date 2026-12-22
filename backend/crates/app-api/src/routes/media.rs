//! Penyajian gambar produk untuk umum (SPEC-011 C5, Requirement 8). Tanpa Session dan tanpa cookie.

use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::admin_uploads::image_response;
use crate::errors::ApiError;
use crate::extract::{ApiPath, Validate};
use crate::state::AppState;

/// Parameter jalur id gambar; teks apa pun diterima agar id tak sah menjadi 404, bukan 422.
#[derive(Debug, Deserialize)]
pub struct MediaId(pub String);

impl Validate for MediaId {}

/// Cache tanpa batas: id gambar tidak pernah dipakai ulang dan isinya tidak berubah.
const IMMUTABLE: &str = "public, max-age=31536000, immutable";

fn etag_matches(headers: &HeaderMap, etag: &str) -> bool {
    headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| {
            v.split(',')
                .any(|t| t.trim().trim_start_matches("W/") == etag)
        })
}

/// `GET /media/images/{id}`.
#[utoipa::path(
    get, path = "/media/images/{id}", operation_id = "getImage", tag = "media",
    summary = "Berkas gambar produk (cache imutabel, ETag)",
    params(("id" = String, Path, description = "Id gambar")),
    responses((status = 200, description = "Berkas gambar", content_type = "image/jpeg", body = Vec<u8>),
              (status = 304, description = "If-None-Match cocok; tanpa badan"),
              (status = 404, description = "Tidak ada, id tak sah, atau masih Staged_Image (NOT_FOUND)")),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn get_image(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiPath(MediaId(raw)): ApiPath<MediaId>,
) -> Result<Response, ApiError> {
    let id = shared_kernel::ImageId::parse(&raw).map_err(|_| ApiError::generic("NOT_FOUND"))?;
    let etag = format!("\"{id}\"");
    // 304 hanya bila gambar benar-benar tersaji (terlampir); periksa dulu keberadaannya.
    let (meta, data) = state
        .catalog
        .images
        .serve(id)
        .await
        .map_err(ApiError::from)?;
    let mut response = if etag_matches(&headers, &etag) {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        image_response(meta.content_type, data)
    };
    let h = response.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(IMMUTABLE));
    if let Ok(value) = HeaderValue::from_str(&etag) {
        h.insert(header::ETAG, value);
    }
    Ok(response)
}

/// Rute media publik.
#[must_use]
pub fn router(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    router.routes(routes!(get_image))
}
