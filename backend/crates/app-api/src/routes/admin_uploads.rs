//! Rute unggah dan pratinjau gambar admin (SPEC-011 C5, Requirement 6, 11.1).
//!
//! Badan dibaca sebagai aliran dan berhenti begitu melewati 5 MB; batas badan rute ini
//! (`UPLOAD_LIMITS`) hanya berlaku untuk templat rute unggahan.

use axum::body::Bytes;
use axum::extract::multipart::MultipartRejection;
use axum::extract::{Multipart, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use domain_admin_access::{AuthContext, Permission};
use domain_catalog::CatalogError;
use domain_catalog::domain::image::MAX_UPLOAD_BYTES;
use serde::Serialize;
use shared_kernel::ImageId;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::admin_route::{Access, admin_route};
use crate::errors::{ApiError, FieldErrorBody};
use crate::state::AppState;

/// Templat rute unggahan (dipakai pembatas badan dan waktu; lihat `middleware::limits`).
pub const UPLOAD_PATH: &str = "/api/v1/admin/uploads/images";

/// Hasil unggahan: `Staged_Image` yang dapat dilampirkan ke produk.
#[derive(Debug, Serialize, ToSchema)]
pub struct StagedImageResponse {
    /// Id gambar.
    pub id: String,
    /// URL relatif `/api/v1/media/images/{id}` (publik setelah dilampirkan).
    pub url: String,
    /// Lebar akhir (piksel).
    pub width: u32,
    /// Tinggi akhir (piksel).
    pub height: u32,
    /// Ukuran berkas akhir (byte).
    pub bytes: u32,
    /// `image/jpeg` atau `image/png`.
    pub content_type: String,
}

fn file_error(code: &str) -> ApiError {
    ApiError::generic("VALIDATION_FAILED").with_fields(vec![FieldErrorBody {
        field: "file".to_owned(),
        code: code.to_owned(),
    }])
}

/// Membaca bagian `file` sebagai aliran; berhenti begitu melewati batas.
async fn read_file_part(mut multipart: Multipart) -> Result<Bytes, ApiError> {
    loop {
        let field = match multipart.next_field().await {
            Ok(Some(field)) => field,
            Ok(None) => return Err(file_error("REQUIRED")),
            Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                return Err(ApiError::generic("PAYLOAD_TOO_LARGE"));
            }
            Err(_) => return Err(file_error("INVALID_VALUE")),
        };
        if field.name() != Some("file") {
            continue;
        }
        let mut field = field;
        let mut data: Vec<u8> = Vec::new();
        loop {
            match field.chunk().await {
                Ok(Some(chunk)) => {
                    if data.len() + chunk.len() > MAX_UPLOAD_BYTES {
                        return Err(ApiError::generic("PAYLOAD_TOO_LARGE"));
                    }
                    data.extend_from_slice(&chunk);
                }
                Ok(None) => return Ok(Bytes::from(data)),
                Err(error) if error.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                    return Err(ApiError::generic("PAYLOAD_TOO_LARGE"));
                }
                Err(_) => return Err(file_error("INVALID_VALUE")),
            }
        }
    }
}

/// `POST /admin/uploads/images`.
#[utoipa::path(
    post, path = "/admin/uploads/images", operation_id = "adminUploadImage", tag = "admin-uploads",
    summary = "Mengunggah gambar produk (multipart, satu bagian `file`)",
    request_body(content = String, content_type = "multipart/form-data",
        description = "Satu bagian bernama `file`: JPEG, PNG, atau WebP, paling besar 5 MB"),
    responses((status = 201, description = "Gambar diproses dan disimpan sebagai Staged_Image",
                body = StagedImageResponse,
                example = json!({"id": "0193a1b2-0000-7000-8000-0000000000f1",
                    "url": "/api/v1/media/images/0193a1b2-0000-7000-8000-0000000000f1",
                    "width": 800, "height": 600, "bytes": 52311, "content_type": "image/jpeg"})),
              (status = 413, description = "Berkas lebih dari 5 MB (PAYLOAD_TOO_LARGE)"),
              (status = 415, description = "Bukan multipart/form-data (UNSUPPORTED_MEDIA_TYPE)"))
)]
pub(crate) async fn upload_image(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Response, ApiError> {
    let multipart = multipart.map_err(|_| ApiError::generic("UNSUPPORTED_MEDIA_TYPE"))?;
    let bytes = read_file_part(multipart).await?;
    let staged = state
        .catalog
        .images
        .upload(ctx.principal.id, bytes)
        .await
        .map_err(ApiError::from)?;
    let location = format!("/api/v1/admin/uploads/images/{}", staged.id);
    let body = StagedImageResponse {
        id: staged.id.to_string(),
        url: staged.url,
        width: staged.width,
        height: staged.height,
        bytes: staged.bytes,
        content_type: staged.content_type.to_owned(),
    };
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    if let Ok(value) = HeaderValue::from_str(&location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    Ok(response)
}

/// Respons berkas gambar dengan `Content-Type` dari tipe tersimpan.
pub(crate) fn image_response(content_type: &'static str, data: Bytes) -> Response {
    let mut response = (StatusCode::OK, data).into_response();
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    response
}

/// `GET /admin/uploads/images/{id}`.
#[utoipa::path(
    get, path = "/admin/uploads/images/{id}", operation_id = "adminGetStagedImage", tag = "admin-uploads",
    summary = "Berkas Staged_Image untuk pratinjau admin",
    params(("id" = String, Path, description = "Id gambar")),
    responses((status = 200, description = "Berkas gambar", content_type = "image/jpeg", body = Vec<u8>),
              (status = 404, description = "Tidak ada atau sudah terlampir ke produk (NOT_FOUND)"))
)]
pub(crate) async fn get_staged_image(
    State(state): State<AppState>,
    crate::extract::ApiPath(id): crate::extract::ApiPath<ImageId>,
) -> Result<Response, ApiError> {
    let (meta, data) = state
        .catalog
        .images
        .staged(id)
        .await
        .map_err(|e: CatalogError| ApiError::from(e))?;
    Ok(image_response(meta.content_type, data))
}

/// Rute unggahan admin; semuanya lewat `admin_route`.
#[must_use]
pub fn router(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    let router = admin_route(
        router,
        Access::Permission(Permission::ProductsWrite),
        routes!(upload_image),
    );
    admin_route(
        router,
        Access::Permission(Permission::ProductsRead),
        routes!(get_staged_image),
    )
}
