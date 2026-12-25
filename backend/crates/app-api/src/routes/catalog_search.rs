//! Rute publik pencarian, saran, dan sitemap untuk toko (SPEC-013 C2, Requirement 5, 6, dan 11.5).
//! Tanpa Session dan tanpa cookie; kata kunci tidak pernah dicatat (log memakai templat rute).

use axum::Json;
use axum::extract::State;
use serde::{Deserialize, Serialize};
use shared_kernel::ValidationError;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::catalog_products_public::{
    PublicProductListResponse, example_card, filter_of, list_response, parse_price,
};
use crate::errors::ApiError;
use crate::extract::{ApiQuery, Validate};
use crate::state::AppState;

/// Parameter kueri pencarian.
#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub struct SearchQueryParams {
    /// Kata kunci, 2 sampai 80 karakter dan paling banyak 8 kata; setiap kata harus muncul di nama
    /// produk, kategori, atau kategori induknya.
    pub q: Option<String>,
    /// Slug kategori; kategori utama mencakup subkategori aktifnya.
    pub category: Option<String>,
    /// Harga terendah (rupiah bulat ≥ 0, inklusif).
    pub price_min: Option<String>,
    /// Harga tertinggi (rupiah bulat ≥ 0, inklusif).
    pub price_max: Option<String>,
    /// `relevance` (bawaan), `newest`, `price_asc`, atau `price_desc`.
    pub sort: Option<String>,
    /// Jumlah per halaman (bawaan 24, maksimal 60).
    pub limit: Option<u16>,
    /// Kursor dari `next_cursor`; hanya berlaku untuk `sort` yang sama.
    pub cursor: Option<String>,
}

impl Validate for SearchQueryParams {
    fn validate(&self) -> Result<(), ValidationError> {
        parse_price("price_min", self.price_min.as_deref())?;
        parse_price("price_max", self.price_max.as_deref())?;
        Ok(())
    }
}

/// Parameter kueri saran.
#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub struct SuggestQueryParams {
    /// Kata kunci dengan aturan yang sama seperti pencarian.
    pub q: Option<String>,
}

impl Validate for SuggestQueryParams {}

/// Satu saran.
#[derive(Debug, Serialize, ToSchema)]
pub struct SuggestionView {
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
}

/// Saran saat mengetik.
#[derive(Debug, Serialize, ToSchema)]
pub struct SuggestionsResponse {
    /// Paling banyak 6 produk.
    pub products: Vec<SuggestionView>,
    /// Paling banyak 3 kategori aktif.
    pub categories: Vec<SuggestionView>,
}

/// Slug yang tampil untuk sitemap.
#[derive(Debug, Serialize, ToSchema)]
pub struct SitemapResponse {
    /// Slug kategori aktif.
    pub categories: Vec<String>,
    /// Slug produk yang tampil, terbaru lebih dulu (paling banyak 45.000).
    pub products: Vec<String>,
}

fn view(s: &domain_catalog::Suggestion) -> SuggestionView {
    SuggestionView {
        name: s.name.clone(),
        slug: s.slug.clone(),
    }
}

/// `GET /search`.
#[utoipa::path(
    get, path = "/search", operation_id = "searchProducts", tag = "products",
    summary = "Mencari produk yang tampil di toko",
    params(SearchQueryParams),
    responses((status = 200, description = "Satu halaman kartu produk yang cocok", body = PublicProductListResponse,
        example = json!({"items": [example_card()], "next_cursor": null}))),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn search_products(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<SearchQueryParams>,
) -> Result<Json<PublicProductListResponse>, ApiError> {
    let filter = filter_of(
        query.category,
        query.price_min.as_deref(),
        query.price_max.as_deref(),
    )?;
    let page = state
        .catalog
        .products
        .search(
            query.q.as_deref().unwrap_or(""),
            filter,
            query.sort.as_deref(),
            query.limit,
            query.cursor.as_deref(),
        )
        .await?;
    Ok(Json(list_response(&state, &page).await?))
}

/// `GET /search/suggestions`.
#[utoipa::path(
    get, path = "/search/suggestions", operation_id = "suggestSearch", tag = "products",
    summary = "Saran produk dan kategori saat mengetik",
    params(SuggestQueryParams),
    responses((status = 200, description = "Paling banyak 6 produk dan 3 kategori", body = SuggestionsResponse,
        example = json!({"products": [{"name": "Kaos Polos", "slug": "kaos-polos"}],
            "categories": [{"name": "Kaos", "slug": "kaos"}]}))),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn suggest(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<SuggestQueryParams>,
) -> Result<Json<SuggestionsResponse>, ApiError> {
    let found = state
        .catalog
        .products
        .suggest(query.q.as_deref().unwrap_or(""))
        .await?;
    Ok(Json(SuggestionsResponse {
        products: found.products.iter().map(view).collect(),
        categories: found.categories.iter().map(view).collect(),
    }))
}

/// `GET /sitemap`.
#[utoipa::path(
    get, path = "/sitemap", operation_id = "getSitemap", tag = "products",
    summary = "Slug kategori dan produk yang tampil, untuk sitemap",
    responses((status = 200, description = "Slug kategori aktif dan produk yang tampil", body = SitemapResponse,
        example = json!({"categories": ["kaos"], "products": ["kaos-polos"]}))),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn sitemap(
    State(state): State<AppState>,
) -> Result<Json<SitemapResponse>, ApiError> {
    let slugs = state.catalog.products.sitemap().await?;
    Ok(Json(SitemapResponse {
        categories: slugs.categories,
        products: slugs.products,
    }))
}

/// Rute publik pencarian.
#[must_use]
pub fn router(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    router
        .routes(routes!(search_products))
        .routes(routes!(suggest))
        .routes(routes!(sitemap))
}
