//! Rute publik produk untuk toko (SPEC-011 C5, Requirement 12). Tanpa Session dan tanpa cookie.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use domain_catalog::domain::listing::{PublicImage, PublicVariant};
use domain_catalog::{CategoryRef, PublicFilter, PublicPage, PublicProduct, PublicProductCard};
use serde::{Deserialize, Serialize};
use serde_json::json;
use shared_kernel::{FieldError, Rupiah, ValidationError, VariantId};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::admin_products::OptionPairBody;
use super::catalog_public::SlugPath;
use crate::errors::ApiError;
use crate::extract::{ApiPath, ApiQuery, Validate};
use crate::state::AppState;

/// Gambar untuk toko.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicImageView {
    /// URL relatif `/api/v1/media/images/{id}`.
    pub url: String,
    /// Teks alternatif; `null` berarti penampil memakai nama produk.
    pub alt: Option<String>,
    /// Lebar (piksel).
    pub width: u32,
    /// Tinggi (piksel).
    pub height: u32,
}

impl From<&PublicImage> for PublicImageView {
    fn from(i: &PublicImage) -> Self {
        Self {
            url: i.url.clone(),
            alt: i.alt.clone(),
            width: i.width,
            height: i.height,
        }
    }
}

/// Rujukan kategori.
#[derive(Debug, Serialize, ToSchema)]
pub struct CategoryRefView {
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
}

impl From<&CategoryRef> for CategoryRefView {
    fn from(c: &CategoryRef) -> Self {
        Self {
            name: c.name.clone(),
            slug: c.slug.clone(),
        }
    }
}

/// Kartu produk di daftar toko.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicProductCardView {
    /// Id produk.
    pub id: String,
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Harga terendah varian aktif (rupiah).
    pub price_min: i64,
    /// Harga tertinggi varian aktif (rupiah).
    pub price_max: i64,
    /// Gambar utama; `null` bila belum ada.
    pub image: Option<PublicImageView>,
    /// Kategori.
    pub category: CategoryRefView,
    /// Benar bila ada varian aktif dengan stok tersedia; produk habis tetap tampil.
    pub in_stock: bool,
}

impl PublicProductCardView {
    fn new(c: &PublicProductCard, available: &HashMap<VariantId, u32>) -> Self {
        Self {
            id: c.id.to_string(),
            name: c.name.clone(),
            slug: c.slug.clone(),
            price_min: c.price_min.value(),
            price_max: c.price_max.value(),
            image: c.image.as_ref().map(PublicImageView::from),
            category: CategoryRefView::from(&c.category),
            in_stock: c
                .active_variant_ids
                .iter()
                .any(|id| available.get(id).copied().unwrap_or(0) > 0),
        }
    }
}

/// Satu halaman daftar produk.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicProductListResponse {
    /// Kartu produk.
    pub items: Vec<PublicProductCardView>,
    /// Kursor buram halaman berikutnya; `null` bila habis.
    pub next_cursor: Option<String>,
}

impl PublicProductListResponse {
    pub(crate) fn new(page: &PublicPage, available: &HashMap<VariantId, u32>) -> Self {
        Self {
            items: page
                .items
                .iter()
                .map(|c| PublicProductCardView::new(c, available))
                .collect(),
            next_cursor: page.next_cursor.clone(),
        }
    }
}

/// Sumbu pilihan beserta nilainya.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicOptionView {
    /// Nama pilihan.
    pub name: String,
    /// Nilai menurut urutan kemunculan.
    pub values: Vec<String>,
}

/// Varian aktif untuk toko.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicVariantView {
    /// Id varian.
    pub id: String,
    /// Label tampilan.
    pub label: String,
    /// Pilihan terurut.
    pub options: Vec<OptionPairBody>,
    /// Harga (rupiah).
    pub price: i64,
    /// Stok tersedia (bilangan bulat, 0 bila habis); petunjuk, keputusan akhir ada pada checkout.
    pub available: u32,
}

impl PublicVariantView {
    fn new(v: &PublicVariant, available: &HashMap<VariantId, u32>) -> Self {
        Self {
            id: v.id.to_string(),
            label: v.label.clone(),
            options: v
                .options
                .iter()
                .map(|o| OptionPairBody {
                    name: o.name.clone(),
                    value: o.value.clone(),
                })
                .collect(),
            price: v.price.value(),
            available: available.get(&v.id).copied().unwrap_or(0),
        }
    }
}

/// Detail produk untuk toko.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicProductView {
    /// Id produk.
    pub id: String,
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Deskripsi teks polos; `null` bila kosong.
    pub description: Option<String>,
    /// Harga terendah varian aktif.
    pub price_min: i64,
    /// Harga tertinggi varian aktif.
    pub price_max: i64,
    /// Gambar terurut.
    pub images: Vec<PublicImageView>,
    /// Sumbu pilihan.
    pub options: Vec<PublicOptionView>,
    /// Varian aktif terurut.
    pub variants: Vec<PublicVariantView>,
    /// Kategori.
    pub category: CategoryRefView,
    /// Leluhur kategori untuk jejak navigasi, dari yang teratas.
    pub ancestors: Vec<CategoryRefView>,
}

impl PublicProductView {
    fn new(p: &PublicProduct, available: &HashMap<VariantId, u32>) -> Self {
        Self {
            id: p.id.to_string(),
            name: p.name.clone(),
            slug: p.slug.clone(),
            description: p.description.clone(),
            price_min: Rupiah::value(p.price_min),
            price_max: Rupiah::value(p.price_max),
            images: p.images.iter().map(PublicImageView::from).collect(),
            options: p
                .options
                .iter()
                .map(|o| PublicOptionView {
                    name: o.name.clone(),
                    values: o.values.clone(),
                })
                .collect(),
            variants: p
                .variants
                .iter()
                .map(|v| PublicVariantView::new(v, available))
                .collect(),
            category: CategoryRefView::from(&p.category),
            ancestors: p.ancestors.iter().map(CategoryRefView::from).collect(),
        }
    }
}

/// Parameter kueri daftar publik.
#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
#[serde(deny_unknown_fields)]
pub struct ListPublicProductsQuery {
    /// Slug kategori; kategori utama mencakup subkategori aktifnya.
    pub category: Option<String>,
    /// `newest` (bawaan), `price_asc`, atau `price_desc`.
    pub sort: Option<String>,
    /// Jumlah per halaman (bawaan 24, maksimal 60).
    pub limit: Option<u16>,
    /// Kursor dari `next_cursor`; hanya berlaku untuk `sort` yang sama.
    pub cursor: Option<String>,
    /// Harga terendah (rupiah bulat ≥ 0, inklusif): hanya produk yang punya sedikitnya satu varian
    /// aktif dengan harga dalam rentang.
    pub price_min: Option<String>,
    /// Harga tertinggi (rupiah bulat ≥ 0, inklusif).
    pub price_max: Option<String>,
}

impl Validate for ListPublicProductsQuery {
    fn validate(&self) -> Result<(), ValidationError> {
        parse_price("price_min", self.price_min.as_deref())?;
        parse_price("price_max", self.price_max.as_deref())?;
        Ok(())
    }
}

/// Membaca harga dari alamat: bilangan bulat tanpa tanda plus; selain itu `INVALID` pada kolomnya.
/// Negatif dan `price_min > price_max` diperiksa domain (`OUT_OF_RANGE`/`INVALID`).
pub(crate) fn parse_price(
    field: &'static str,
    raw: Option<&str>,
) -> Result<Option<i64>, ValidationError> {
    let Some(text) = raw else { return Ok(None) };
    let digits = text.strip_prefix('-').unwrap_or(text);
    let ok = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    text.parse::<i64>()
        .ok()
        .filter(|_| ok)
        .map(Some)
        .ok_or_else(|| {
            ValidationError::new(
                "VALIDATION_FAILED",
                vec![FieldError {
                    field,
                    code: "INVALID",
                }],
            )
        })
}

/// Saring harga dan kategori dari parameter alamat (sudah lolos `validate`).
pub(crate) fn filter_of(
    category: Option<String>,
    price_min: Option<&str>,
    price_max: Option<&str>,
) -> Result<PublicFilter, ValidationError> {
    Ok(PublicFilter {
        category,
        price_min: parse_price("price_min", price_min)?,
        price_max: parse_price("price_max", price_max)?,
    })
}

/// Menyusun respons daftar: satu panggilan ketersediaan untuk seluruh halaman (tanpa N+1).
pub(crate) async fn list_response(
    state: &AppState,
    page: &PublicPage,
) -> Result<PublicProductListResponse, ApiError> {
    let ids: Vec<VariantId> = page
        .items
        .iter()
        .flat_map(|c| c.active_variant_ids.iter().copied())
        .collect();
    let available = state.inventory.available(&ids).await?;
    Ok(PublicProductListResponse::new(page, &available))
}

pub(crate) fn example_card() -> serde_json::Value {
    json!({"id": "0193a1b2-0000-7000-8000-0000000000d1", "name": "Kaos Polos", "slug": "kaos-polos",
        "price_min": 50000, "price_max": 60000,
        "image": {"url": "/api/v1/media/images/0193a1b2-0000-7000-8000-0000000000f1", "alt": null,
                  "width": 800, "height": 600},
        "category": {"name": "Kaos", "slug": "kaos"}, "in_stock": true})
}

/// `GET /products`.
#[utoipa::path(
    get, path = "/products", operation_id = "listProducts", tag = "products",
    summary = "Daftar produk yang tampil di toko",
    params(ListPublicProductsQuery),
    responses((status = 200, description = "Satu halaman kartu produk", body = PublicProductListResponse,
        example = json!({"items": [example_card()], "next_cursor": null}))),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn list_products(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListPublicProductsQuery>,
) -> Result<Json<PublicProductListResponse>, ApiError> {
    let filter = filter_of(
        query.category,
        query.price_min.as_deref(),
        query.price_max.as_deref(),
    )?;
    let page = state
        .catalog
        .products
        .public_list(
            filter,
            query.sort.as_deref(),
            query.limit,
            query.cursor.as_deref(),
        )
        .await?;
    Ok(Json(list_response(&state, &page).await?))
}

/// `GET /products/{slug}`.
#[utoipa::path(
    get, path = "/products/{slug}", operation_id = "getProduct", tag = "products",
    summary = "Detail produk menurut slug",
    params(("slug" = String, Path, description = "Slug produk")),
    responses((status = 200, description = "Produk tampil", body = PublicProductView,
        example = json!({"id": "0193a1b2-0000-7000-8000-0000000000d1", "name": "Kaos Polos",
            "slug": "kaos-polos", "description": null, "price_min": 50000, "price_max": 60000,
            "images": [], "options": [{"name": "Ukuran", "values": ["M", "L"]}],
            "variants": [{"id": "0193a1b2-0000-7000-8000-0000000000e1", "label": "M",
                "options": [{"name": "Ukuran", "value": "M"}], "price": 50000, "available": 9}],
            "category": {"name": "Kaos", "slug": "kaos"}, "ancestors": []})),
        (status = 404, description = "Tidak ada atau tidak tampil (NOT_FOUND); sama untuk slug tidak sah")),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn get_product(
    State(state): State<AppState>,
    ApiPath(SlugPath(slug)): ApiPath<SlugPath>,
) -> Result<Json<PublicProductView>, ApiError> {
    let product = state.catalog.products.public_by_slug(&slug).await?;
    let ids: Vec<VariantId> = product.variants.iter().map(|v| v.id).collect();
    let available = state.inventory.available(&ids).await?;
    Ok(Json(PublicProductView::new(&product, &available)))
}

/// Rute publik produk.
#[must_use]
pub fn router(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    router
        .routes(routes!(list_products))
        .routes(routes!(get_product))
}
