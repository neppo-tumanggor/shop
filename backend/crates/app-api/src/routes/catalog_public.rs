//! Rute publik kategori untuk toko (SPEC-010 C3, Requirement 9). Tanpa Session dan tanpa cookie.

use axum::Json;
use axum::extract::State;
use domain_catalog::{PublicCategory, PublicCategoryDetail, PublicNode};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::errors::ApiError;
use crate::extract::{ApiPath, Validate};
use crate::state::AppState;

/// Satu kategori tanpa data internal.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicNodeView {
    /// Id kategori.
    pub id: String,
    /// Nama.
    pub name: String,
    /// Slug untuk alamat halaman.
    pub slug: String,
    /// Deskripsi; `null` bila kosong.
    pub description: Option<String>,
}

impl From<&PublicNode> for PublicNodeView {
    fn from(node: &PublicNode) -> Self {
        Self {
            id: node.id.to_string(),
            name: node.name.clone(),
            slug: node.slug.clone(),
            description: node.description.clone(),
        }
    }
}

/// Kategori utama aktif beserta subkategori aktifnya.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicCategoryView {
    /// Id kategori.
    pub id: String,
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Deskripsi; `null` bila kosong.
    pub description: Option<String>,
    /// Subkategori aktif, terurut.
    pub children: Vec<PublicNodeView>,
}

impl From<&PublicCategory> for PublicCategoryView {
    fn from(category: &PublicCategory) -> Self {
        Self {
            id: category.id.to_string(),
            name: category.name.clone(),
            slug: category.slug.clone(),
            description: category.description.clone(),
            children: category.children.iter().map(PublicNodeView::from).collect(),
        }
    }
}

/// Pohon kategori aktif.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicCategoryListResponse {
    /// Kategori utama aktif, terurut.
    pub items: Vec<PublicCategoryView>,
}

/// Halaman satu kategori.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicCategoryDetailResponse {
    /// Kategori yang diminta.
    pub category: PublicNodeView,
    /// Leluhur untuk jejak navigasi (induk, bila ada).
    pub ancestors: Vec<PublicNodeView>,
    /// Subkategori aktif, terurut.
    pub children: Vec<PublicNodeView>,
}

impl From<&PublicCategoryDetail> for PublicCategoryDetailResponse {
    fn from(detail: &PublicCategoryDetail) -> Self {
        Self {
            category: PublicNodeView::from(&detail.category),
            ancestors: detail.ancestors.iter().map(PublicNodeView::from).collect(),
            children: detail.children.iter().map(PublicNodeView::from).collect(),
        }
    }
}

/// Parameter jalur slug; selalu berhasil di-parse supaya slug tak sah menjadi 404, bukan 422.
#[derive(Debug, Deserialize)]
pub struct SlugPath(pub String);

impl Validate for SlugPath {}

fn example_node() -> serde_json::Value {
    json!({"id": "0193a1b2-0000-7000-8000-0000000000c2", "name": "Kaos", "slug": "kaos", "description": null})
}

/// `GET /categories`.
#[utoipa::path(
    get, path = "/categories", operation_id = "listCategories", tag = "categories",
    summary = "Pohon kategori aktif untuk toko",
    responses((status = 200, description = "Kategori utama aktif beserta subkategori aktifnya",
        body = PublicCategoryListResponse,
        example = json!({"items": [{"id": "0193a1b2-0000-7000-8000-0000000000c1", "name": "Pakaian",
            "slug": "pakaian", "description": "Semua pakaian", "children": [example_node()]}]}))),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn list_categories(
    State(state): State<AppState>,
) -> Result<Json<PublicCategoryListResponse>, ApiError> {
    let tree = state.catalog.categories.public_tree().await?;
    Ok(Json(PublicCategoryListResponse {
        items: tree.iter().map(PublicCategoryView::from).collect(),
    }))
}

/// `GET /categories/{slug}`.
#[utoipa::path(
    get, path = "/categories/{slug}", operation_id = "getCategory", tag = "categories",
    summary = "Satu kategori menurut slug, dengan leluhur dan anak",
    params(("slug" = String, Path, description = "Slug kategori")),
    responses((status = 200, description = "Kategori tampil", body = PublicCategoryDetailResponse,
        example = json!({"category": example_node(), "ancestors": [], "children": []})),
              (status = 404, description = "Tidak ada atau tidak tampil (NOT_FOUND); sama untuk slug tidak sah")),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn get_category(
    State(state): State<AppState>,
    ApiPath(SlugPath(slug)): ApiPath<SlugPath>,
) -> Result<Json<PublicCategoryDetailResponse>, ApiError> {
    let detail = state.catalog.categories.public_by_slug(&slug).await?;
    Ok(Json(PublicCategoryDetailResponse::from(&detail)))
}

/// Rute publik kategori.
#[must_use]
pub fn router(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    router
        .routes(routes!(list_categories))
        .routes(routes!(get_category))
}
