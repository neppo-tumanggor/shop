//! Rute admin kategori produk (SPEC-010 C3, Requirement 8). Semuanya lewat `admin_route`.

use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use domain_admin_access::{AuthContext, Permission};
use domain_catalog::{AdminCategory, CategoryPatch, NewCategory};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use shared_kernel::CategoryId;
use time::format_description::well_known::Rfc3339;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::admin_route::{Access, admin_route};
use crate::errors::ApiError;
use crate::extract::{ApiJson, ApiPath, Validate};
use crate::state::AppState;

impl Validate for CategoryId {}

/// Satu kategori untuk admin.
#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryView {
    /// Id kategori.
    pub id: String,
    /// Id induk; `null` untuk kategori utama.
    pub parent_id: Option<String>,
    /// Nama.
    pub name: String,
    /// Slug (unik di seluruh toko).
    pub slug: String,
    /// Deskripsi; `null` bila kosong.
    pub description: Option<String>,
    /// Urutan di antara saudara, mulai 0.
    pub position: i32,
    /// Tampil di toko.
    pub active: bool,
    /// Jumlah subkategori langsung.
    pub children_count: u32,
    /// Waktu dibuat (RFC 3339, UTC).
    pub created_at: String,
    /// Waktu terakhir diubah (RFC 3339, UTC).
    pub updated_at: String,
}

impl From<&AdminCategory> for CategoryView {
    fn from(item: &AdminCategory) -> Self {
        let c = &item.category;
        Self {
            id: c.id.to_string(),
            parent_id: c.parent_id.map(|p| p.to_string()),
            name: c.name.clone(),
            slug: c.slug.clone(),
            description: c.description.clone(),
            position: c.position,
            active: c.active,
            children_count: u32::try_from(item.children_count).unwrap_or(u32::MAX),
            created_at: c.created_at.format(&Rfc3339).unwrap_or_default(),
            updated_at: c.updated_at.format(&Rfc3339).unwrap_or_default(),
        }
    }
}

/// Daftar kategori datar: kategori utama terurut, masing-masing diikuti subkategorinya.
#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryListResponse {
    /// Semua kategori.
    pub items: Vec<CategoryView>,
}

/// Masukan kategori baru.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateCategoryRequest {
    /// Nama (1–80 karakter, unik di antara saudara tanpa membedakan huruf).
    pub name: String,
    /// Slug; bila kosong dibuat dari nama.
    pub slug: Option<String>,
    /// Deskripsi (≤ 500 karakter).
    pub description: Option<String>,
    /// Id induk; kosong untuk kategori utama.
    #[schema(value_type = Option<String>, format = "uuid")]
    pub parent_id: Option<CategoryId>,
    /// Status aktif; bawaan `true`.
    pub active: Option<bool>,
}

impl Validate for CreateCategoryRequest {}

/// `null` dibedakan dari "tidak ada kolom": `Some(None)` berarti `null`.
#[allow(clippy::option_option)] // Tiga keadaan (ada, null, tidak ada) memang perlu dua lapis.
fn double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Perubahan sebagian; kolom yang tidak dikirim tidak diubah.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateCategoryRequest {
    /// Nama baru.
    pub name: Option<String>,
    /// Slug baru.
    pub slug: Option<String>,
    /// Deskripsi baru; `null` mengosongkan.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>, nullable)]
    pub description: Option<Option<String>>,
    /// Induk baru; `null` menjadikannya kategori utama.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>, format = "uuid", nullable)]
    pub parent_id: Option<Option<CategoryId>>,
    /// Status aktif baru.
    pub active: Option<bool>,
}

impl Validate for UpdateCategoryRequest {}

/// Daftar lengkap id saudara dalam urutan yang diinginkan.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReorderRequest {
    /// Induk yang anaknya diurutkan; `null` untuk kategori utama.
    #[schema(value_type = Option<String>, format = "uuid", nullable)]
    pub parent_id: Option<CategoryId>,
    /// Semua id saudara tepat sekali, dalam urutan baru.
    #[schema(value_type = Vec<String>)]
    pub ids: Vec<CategoryId>,
}

impl Validate for ReorderRequest {}

fn example_category() -> serde_json::Value {
    json!({"id": "0193a1b2-0000-7000-8000-0000000000c1", "parent_id": null, "name": "Pakaian",
           "slug": "pakaian", "description": "Semua pakaian", "position": 0, "active": true,
           "children_count": 2, "created_at": "2026-12-21T03:00:00Z",
           "updated_at": "2026-12-21T03:00:00Z"})
}

/// `GET /admin/categories`.
#[utoipa::path(
    get, path = "/admin/categories", operation_id = "adminListCategories", tag = "admin-categories",
    summary = "Daftar semua kategori (datar, terurut)",
    responses((status = 200, description = "Semua kategori beserta status aktif", body = CategoryListResponse,
        example = json!({"items": [example_category()]})))
)]
pub(crate) async fn list_categories(
    State(state): State<AppState>,
) -> Result<Json<CategoryListResponse>, ApiError> {
    let items = state.catalog.categories.list().await?;
    Ok(Json(CategoryListResponse {
        items: items.iter().map(CategoryView::from).collect(),
    }))
}

/// `GET /admin/categories/{id}`.
#[utoipa::path(
    get, path = "/admin/categories/{id}", operation_id = "adminGetCategory", tag = "admin-categories",
    summary = "Satu kategori",
    params(("id" = String, Path, description = "Id kategori")),
    responses((status = 200, description = "Kategori", body = CategoryView, example = json!(example_category())),
              (status = 404, description = "Kategori tidak ditemukan (NOT_FOUND)"))
)]
pub(crate) async fn get_category(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<CategoryId>,
) -> Result<Json<CategoryView>, ApiError> {
    let item = state.catalog.categories.get(id).await?;
    Ok(Json(CategoryView::from(&item)))
}

/// `POST /admin/categories`.
#[utoipa::path(
    post, path = "/admin/categories", operation_id = "adminCreateCategory", tag = "admin-categories",
    summary = "Membuat kategori",
    request_body = CreateCategoryRequest,
    responses((status = 201, description = "Kategori dibuat; header Location menunjuk kategori itu",
                body = CategoryView, example = json!(example_category())),
              (status = 409, description = "CATEGORY_NAME_TAKEN, CATEGORY_SLUG_TAKEN, CATEGORY_PARENT_INVALID, atau CATEGORY_LIMIT_REACHED"))
)]
pub(crate) async fn create_category(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiJson(input): ApiJson<CreateCategoryRequest>,
) -> Result<Response, ApiError> {
    let created = state
        .catalog
        .categories
        .create(
            ctx.principal.id,
            NewCategory {
                name: input.name,
                slug: input.slug,
                description: input.description,
                parent_id: input.parent_id,
                active: input.active.unwrap_or(true),
            },
        )
        .await?;
    let location = format!("/api/v1/admin/categories/{}", created.category.id);
    let mut response = (StatusCode::CREATED, Json(CategoryView::from(&created))).into_response();
    if let Ok(value) = HeaderValue::from_str(&location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    Ok(response)
}

/// `PATCH /admin/categories/{id}`.
#[utoipa::path(
    patch, path = "/admin/categories/{id}", operation_id = "adminUpdateCategory", tag = "admin-categories",
    summary = "Mengubah sebagian kolom kategori",
    params(("id" = String, Path, description = "Id kategori")),
    request_body = UpdateCategoryRequest,
    responses((status = 200, description = "Kategori diperbarui", body = CategoryView, example = json!(example_category())),
              (status = 404, description = "Kategori tidak ditemukan (NOT_FOUND)"),
              (status = 409, description = "CATEGORY_NAME_TAKEN, CATEGORY_SLUG_TAKEN, atau CATEGORY_PARENT_INVALID"))
)]
pub(crate) async fn update_category(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiPath(id): ApiPath<CategoryId>,
    ApiJson(input): ApiJson<UpdateCategoryRequest>,
) -> Result<Json<CategoryView>, ApiError> {
    let updated = state
        .catalog
        .categories
        .update(
            ctx.principal.id,
            id,
            CategoryPatch {
                name: input.name,
                slug: input.slug,
                description: input.description,
                parent_id: input.parent_id,
                active: input.active,
            },
        )
        .await?;
    Ok(Json(CategoryView::from(&updated)))
}

/// `PUT /admin/categories/order`.
#[utoipa::path(
    put, path = "/admin/categories/order", operation_id = "adminReorderCategories", tag = "admin-categories",
    summary = "Mengatur ulang urutan saudara di bawah satu induk",
    request_body = ReorderRequest,
    responses((status = 200, description = "Saudara dalam urutan baru", body = CategoryListResponse,
                example = json!({"items": [example_category()]})),
              (status = 404, description = "Induk tidak ditemukan (NOT_FOUND)"))
)]
pub(crate) async fn reorder_categories(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiJson(input): ApiJson<ReorderRequest>,
) -> Result<Json<CategoryListResponse>, ApiError> {
    let items = state
        .catalog
        .categories
        .reorder(ctx.principal.id, input.parent_id, input.ids)
        .await?;
    Ok(Json(CategoryListResponse {
        items: items.iter().map(CategoryView::from).collect(),
    }))
}

/// `DELETE /admin/categories/{id}`.
#[utoipa::path(
    delete, path = "/admin/categories/{id}", operation_id = "adminDeleteCategory", tag = "admin-categories",
    summary = "Menghapus kategori (hanya bila tanpa subkategori dan produk)",
    params(("id" = String, Path, description = "Id kategori")),
    responses((status = 204, description = "Kategori dihapus"),
              (status = 404, description = "Kategori tidak ditemukan (NOT_FOUND)"),
              (status = 409, description = "CATEGORY_NOT_EMPTY: masih punya subkategori atau produk"))
)]
pub(crate) async fn delete_category(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiPath(id): ApiPath<CategoryId>,
) -> Result<StatusCode, ApiError> {
    state
        .catalog
        .categories
        .delete(ctx.principal.id, id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Rute kategori admin; semuanya lewat `admin_route`.
#[must_use]
pub fn router(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    let read = Access::Permission(Permission::ProductsRead);
    let write = Access::Permission(Permission::ProductsWrite);
    // `/order` didaftarkan sebelum `/{id}`; `order` bukan UUID sehingga tidak ambigu.
    let router = admin_route(router, write, routes!(reorder_categories));
    let router = admin_route(router, read, routes!(list_categories));
    let router = admin_route(router, write, routes!(create_category));
    let router = admin_route(router, read, routes!(get_category));
    let router = admin_route(router, write, routes!(update_category));
    admin_route(router, write, routes!(delete_category))
}
