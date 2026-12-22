//! Rute admin produk, varian, dan gambar produk (SPEC-011 C5, Requirement 11). Semuanya lewat
//! `admin_route`.

use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use domain_admin_access::{AuthContext, Permission};
use domain_catalog::{
    AdminProductFilter, AdminProductSummary, ImageRef, NewProduct, Options, Product, ProductPatch,
    VariantInput,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use shared_kernel::{CategoryId, ImageId, ProductId, Rupiah, Timestamp, VariantId};
use time::format_description::well_known::Rfc3339;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::admin_route::{Access, admin_route};
use crate::errors::ApiError;
use crate::extract::{ApiJson, ApiPath, ApiQuery, Validate};
use crate::state::AppState;

impl Validate for ProductId {}
impl Validate for ImageId {}

fn rfc3339(value: Timestamp) -> String {
    value.format(&Rfc3339).unwrap_or_default()
}

/// Satu pasang pilihan varian.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OptionPairBody {
    /// Nama pilihan, mis. `Ukuran`.
    pub name: String,
    /// Nilai pilihan, mis. `M`.
    pub value: String,
}

/// Gambar produk pada respons admin.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProductImageView {
    /// Id gambar.
    pub id: String,
    /// URL relatif `/api/v1/media/images/{id}`.
    pub url: String,
    /// Teks alternatif; `null` bila kosong.
    pub alt: Option<String>,
    /// Urutan mulai 0; 0 adalah gambar utama.
    pub position: i32,
    /// Lebar (piksel).
    pub width: u32,
    /// Tinggi (piksel).
    pub height: u32,
}

/// Varian pada respons admin.
#[derive(Debug, Serialize, ToSchema)]
pub struct VariantView {
    /// Id varian.
    pub id: String,
    /// SKU (huruf besar).
    pub sku: String,
    /// Pilihan terurut.
    pub options: Vec<OptionPairBody>,
    /// Label tampilan turunan.
    pub label: String,
    /// Harga (rupiah).
    pub price: i64,
    /// Berat (gram).
    pub weight_gram: u32,
    /// Dapat dibeli.
    pub active: bool,
    /// Urutan mulai 0.
    pub position: i32,
}

/// Produk lengkap untuk admin.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdminProductView {
    /// Id produk.
    pub id: String,
    /// Id kategori.
    pub category_id: String,
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Deskripsi; `null` bila kosong.
    pub description: Option<String>,
    /// Status aktif yang diatur admin.
    pub active: bool,
    /// Harga terendah varian aktif; `null` bila tidak ada varian aktif.
    pub price_min: Option<i64>,
    /// Harga tertinggi varian aktif; `null` bila tidak ada varian aktif.
    pub price_max: Option<i64>,
    /// Varian terurut.
    pub variants: Vec<VariantView>,
    /// Gambar terurut.
    pub images: Vec<ProductImageView>,
    /// Waktu dibuat (RFC 3339, UTC).
    pub created_at: String,
    /// Waktu terakhir diubah (RFC 3339, UTC).
    pub updated_at: String,
}

impl From<&Product> for AdminProductView {
    fn from(p: &Product) -> Self {
        Self {
            id: p.id.to_string(),
            category_id: p.category_id.to_string(),
            name: p.name.clone(),
            slug: p.slug.clone(),
            description: p.description.clone(),
            active: p.active,
            price_min: p.price_min.map(Rupiah::value),
            price_max: p.price_max.map(Rupiah::value),
            variants: p
                .variants
                .iter()
                .map(|v| VariantView {
                    id: v.id.to_string(),
                    sku: v.sku.clone(),
                    options: v
                        .options
                        .pairs()
                        .iter()
                        .map(|o| OptionPairBody {
                            name: o.name.clone(),
                            value: o.value.clone(),
                        })
                        .collect(),
                    label: v.label.clone(),
                    price: v.price.value(),
                    weight_gram: v.weight_gram,
                    active: v.active,
                    position: v.position,
                })
                .collect(),
            images: p
                .images
                .iter()
                .map(|i| ProductImageView {
                    id: i.id.to_string(),
                    url: format!("{}{}", domain_catalog::domain::listing::MEDIA_PREFIX, i.id),
                    alt: i.alt.clone(),
                    position: i.position,
                    width: i.width,
                    height: i.height,
                })
                .collect(),
            created_at: rfc3339(p.created_at),
            updated_at: rfc3339(p.updated_at),
        }
    }
}

/// Gambar utama pada ringkasan.
#[derive(Debug, Serialize, ToSchema)]
pub struct SummaryImageView {
    /// Id gambar.
    pub id: String,
    /// URL relatif.
    pub url: String,
    /// Teks alternatif; `null` bila kosong.
    pub alt: Option<String>,
}

/// Ringkasan produk di daftar admin.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdminProductSummaryView {
    /// Id produk.
    pub id: String,
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Id kategori.
    pub category_id: String,
    /// Status aktif.
    pub active: bool,
    /// Harga terendah varian aktif; `null` bila tidak ada.
    pub price_min: Option<i64>,
    /// Harga tertinggi varian aktif; `null` bila tidak ada.
    pub price_max: Option<i64>,
    /// Jumlah varian.
    pub variant_count: i64,
    /// Gambar utama; `null` bila belum ada.
    pub image: Option<SummaryImageView>,
    /// Waktu terakhir diubah (RFC 3339, UTC).
    pub updated_at: String,
}

impl From<&AdminProductSummary> for AdminProductSummaryView {
    fn from(s: &AdminProductSummary) -> Self {
        Self {
            id: s.id.to_string(),
            name: s.name.clone(),
            slug: s.slug.clone(),
            category_id: s.category_id.to_string(),
            active: s.active,
            price_min: s.price_min.map(Rupiah::value),
            price_max: s.price_max.map(Rupiah::value),
            variant_count: s.variant_count,
            image: s.image.as_ref().map(|i| SummaryImageView {
                id: i.id.to_string(),
                url: i.url.clone(),
                alt: i.alt.clone(),
            }),
            updated_at: rfc3339(s.updated_at),
        }
    }
}

/// Satu halaman daftar produk admin.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdminProductListResponse {
    /// Ringkasan produk.
    pub items: Vec<AdminProductSummaryView>,
    /// Kursor buram halaman berikutnya; `null` bila habis.
    pub next_cursor: Option<String>,
}

/// Parameter kueri daftar admin.
#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
#[serde(deny_unknown_fields)]
pub struct ListProductsQuery {
    /// Substring nama atau SKU, tanpa membedakan huruf.
    pub q: Option<String>,
    /// Kategori; kategori utama mencakup subkategorinya.
    #[param(value_type = Option<String>, format = "uuid")]
    #[schema(value_type = Option<String>, format = "uuid")]
    pub category_id: Option<CategoryId>,
    /// Hanya aktif atau tidak aktif.
    pub active: Option<bool>,
    /// Jumlah per halaman (bawaan 25, maksimal 100).
    pub limit: Option<u16>,
    /// Kursor dari `next_cursor`.
    pub cursor: Option<String>,
}

impl Validate for ListProductsQuery {}

/// Varian pada permintaan buat atau ubah.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VariantRequest {
    /// Id varian lama yang dipertahankan; kosong untuk varian baru.
    #[schema(value_type = Option<String>, format = "uuid")]
    pub id: Option<VariantId>,
    /// SKU; kosong berarti pertahankan (lama) atau buat otomatis (baru).
    pub sku: Option<String>,
    /// Pilihan terurut; kosong untuk produk tanpa pilihan.
    #[serde(default)]
    pub options: Vec<OptionPairBody>,
    /// Harga dalam rupiah (lebih dari 0).
    pub price: i64,
    /// Berat dalam gram.
    pub weight_gram: u32,
    /// Dapat dibeli; bawaan `true`.
    pub active: Option<bool>,
}

/// Gambar pada permintaan.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ImageRequest {
    /// Id gambar (hasil unggahan atau gambar produk ini).
    #[schema(value_type = String, format = "uuid")]
    pub id: ImageId,
    /// Teks alternatif (≤ 125 karakter).
    pub alt: Option<String>,
}

fn to_variants(items: Vec<VariantRequest>) -> Vec<VariantInput> {
    items
        .into_iter()
        .map(|v| VariantInput {
            id: v.id,
            sku: v.sku,
            options: Options::from_pairs(v.options.into_iter().map(|o| (o.name, o.value))),
            // Harga negatif ditolak domain sebagai kolom `price` (nol tidak sah).
            price: Rupiah::new(v.price).unwrap_or(Rupiah::ZERO),
            weight_gram: v.weight_gram,
            active: v.active.unwrap_or(true),
        })
        .collect()
}

fn to_images(items: Vec<ImageRequest>) -> Vec<ImageRef> {
    items
        .into_iter()
        .map(|i| ImageRef {
            id: i.id,
            alt: i.alt,
        })
        .collect()
}

/// Masukan produk baru.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProductRequest {
    /// Nama (1–120 karakter).
    pub name: String,
    /// Id kategori.
    #[schema(value_type = String, format = "uuid")]
    pub category_id: CategoryId,
    /// Slug; bila kosong dibuat dari nama.
    pub slug: Option<String>,
    /// Deskripsi teks polos (≤ 5000 karakter).
    pub description: Option<String>,
    /// Status aktif; bawaan `true`.
    pub active: Option<bool>,
    /// Varian (minimal satu).
    pub variants: Vec<VariantRequest>,
    /// Gambar terurut (maksimal 10).
    #[serde(default)]
    pub images: Vec<ImageRequest>,
}

impl Validate for CreateProductRequest {}

/// `null` dibedakan dari "tidak ada kolom": `Some(None)` berarti `null`.
#[allow(clippy::option_option)] // Tiga keadaan (ada, null, tidak ada) memang perlu dua lapis.
fn double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Perubahan sebagian; kolom yang tidak dikirim tidak diubah. `variants` dan `images` bila
/// dikirim adalah daftar lengkap yang menggantikan seluruhnya.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateProductRequest {
    /// Nama baru.
    pub name: Option<String>,
    /// Kategori baru.
    #[schema(value_type = Option<String>, format = "uuid")]
    pub category_id: Option<CategoryId>,
    /// Slug baru.
    pub slug: Option<String>,
    /// Deskripsi baru; `null` mengosongkan.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<String>, nullable)]
    pub description: Option<Option<String>>,
    /// Status aktif baru.
    pub active: Option<bool>,
    /// Daftar varian lengkap.
    pub variants: Option<Vec<VariantRequest>>,
    /// Daftar gambar lengkap.
    pub images: Option<Vec<ImageRequest>>,
}

impl Validate for UpdateProductRequest {}

fn example_product() -> serde_json::Value {
    json!({
        "id": "0193a1b2-0000-7000-8000-0000000000d1",
        "category_id": "0193a1b2-0000-7000-8000-0000000000c1",
        "name": "Kaos Polos", "slug": "kaos-polos", "description": null, "active": true,
        "price_min": 50000, "price_max": 60000,
        "variants": [{"id": "0193a1b2-0000-7000-8000-0000000000e1", "sku": "KAOS-POLOS-1",
            "options": [{"name": "Ukuran", "value": "M"}], "label": "M", "price": 50000,
            "weight_gram": 200, "active": true, "position": 0}],
        "images": [{"id": "0193a1b2-0000-7000-8000-0000000000f1",
            "url": "/api/v1/media/images/0193a1b2-0000-7000-8000-0000000000f1",
            "alt": null, "position": 0, "width": 800, "height": 600}],
        "created_at": "2026-12-21T03:00:00Z", "updated_at": "2026-12-21T03:00:00Z"
    })
}

/// `GET /admin/products`.
#[utoipa::path(
    get, path = "/admin/products", operation_id = "adminListProducts", tag = "admin-products",
    summary = "Daftar produk (kursor, terbaru diubah lebih dulu)",
    params(ListProductsQuery),
    responses((status = 200, description = "Satu halaman ringkasan produk", body = AdminProductListResponse,
        example = json!({"items": [{"id": "0193a1b2-0000-7000-8000-0000000000d1", "name": "Kaos Polos",
            "slug": "kaos-polos", "category_id": "0193a1b2-0000-7000-8000-0000000000c1", "active": true,
            "price_min": 50000, "price_max": 60000, "variant_count": 2, "image": null,
            "updated_at": "2026-12-21T03:00:00Z"}], "next_cursor": null})))
)]
pub(crate) async fn list_products(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListProductsQuery>,
) -> Result<Json<AdminProductListResponse>, ApiError> {
    let page = state
        .catalog
        .products
        .list(
            AdminProductFilter {
                q: query.q,
                category_id: query.category_id,
                active: query.active,
            },
            query.limit,
            query.cursor.as_deref(),
        )
        .await?;
    Ok(Json(AdminProductListResponse {
        items: page
            .items
            .iter()
            .map(AdminProductSummaryView::from)
            .collect(),
        next_cursor: page.next_cursor,
    }))
}

/// `GET /admin/products/{id}`.
#[utoipa::path(
    get, path = "/admin/products/{id}", operation_id = "adminGetProduct", tag = "admin-products",
    summary = "Satu produk lengkap dengan varian dan gambar",
    params(("id" = String, Path, description = "Id produk")),
    responses((status = 200, description = "Produk", body = AdminProductView, example = json!(example_product())),
              (status = 404, description = "Produk tidak ditemukan (NOT_FOUND)"))
)]
pub(crate) async fn get_product(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<ProductId>,
) -> Result<Json<AdminProductView>, ApiError> {
    let product = state.catalog.products.get(id).await?;
    Ok(Json(AdminProductView::from(&product)))
}

/// `POST /admin/products`.
#[utoipa::path(
    post, path = "/admin/products", operation_id = "adminCreateProduct", tag = "admin-products",
    summary = "Membuat produk beserta varian dan gambar secara atomik",
    request_body = CreateProductRequest,
    responses((status = 201, description = "Produk dibuat; header Location menunjuk produk itu",
                body = AdminProductView, example = json!(example_product())),
              (status = 409, description = "PRODUCT_SLUG_TAKEN atau SKU_TAKEN"))
)]
pub(crate) async fn create_product(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiJson(input): ApiJson<CreateProductRequest>,
) -> Result<Response, ApiError> {
    let created = state
        .catalog
        .products
        .create(
            ctx.principal.id,
            NewProduct {
                name: input.name,
                category_id: input.category_id,
                slug: input.slug,
                description: input.description,
                active: input.active.unwrap_or(true),
                variants: to_variants(input.variants),
                images: to_images(input.images),
            },
        )
        .await?;
    let location = format!("/api/v1/admin/products/{}", created.id);
    let mut response =
        (StatusCode::CREATED, Json(AdminProductView::from(&created))).into_response();
    if let Ok(value) = HeaderValue::from_str(&location) {
        response.headers_mut().insert(header::LOCATION, value);
    }
    Ok(response)
}

/// `PATCH /admin/products/{id}`.
#[utoipa::path(
    patch, path = "/admin/products/{id}", operation_id = "adminUpdateProduct", tag = "admin-products",
    summary = "Mengubah sebagian kolom produk; variants dan images menggantikan seluruhnya bila dikirim",
    params(("id" = String, Path, description = "Id produk")),
    request_body = UpdateProductRequest,
    responses((status = 200, description = "Produk diperbarui", body = AdminProductView, example = json!(example_product())),
              (status = 404, description = "Produk tidak ditemukan (NOT_FOUND)"),
              (status = 409, description = "PRODUCT_SLUG_TAKEN atau SKU_TAKEN"))
)]
pub(crate) async fn update_product(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiPath(id): ApiPath<ProductId>,
    ApiJson(input): ApiJson<UpdateProductRequest>,
) -> Result<Json<AdminProductView>, ApiError> {
    let updated = state
        .catalog
        .products
        .update(
            ctx.principal.id,
            id,
            ProductPatch {
                name: input.name,
                category_id: input.category_id,
                slug: input.slug,
                description: input.description,
                active: input.active,
                variants: input.variants.map(to_variants),
                images: input.images.map(to_images),
            },
        )
        .await?;
    Ok(Json(AdminProductView::from(&updated)))
}

/// `DELETE /admin/products/{id}`.
#[utoipa::path(
    delete, path = "/admin/products/{id}", operation_id = "adminDeleteProduct", tag = "admin-products",
    summary = "Menghapus produk, varian, dan baris gambarnya secara permanen",
    params(("id" = String, Path, description = "Id produk")),
    responses((status = 204, description = "Produk dihapus"),
              (status = 404, description = "Produk tidak ditemukan (NOT_FOUND)"))
)]
pub(crate) async fn delete_product(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiPath(id): ApiPath<ProductId>,
) -> Result<StatusCode, ApiError> {
    state.catalog.products.delete(ctx.principal.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Rute produk admin; semuanya lewat `admin_route`.
#[must_use]
pub fn router(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    let read = Access::Permission(Permission::ProductsRead);
    let write = Access::Permission(Permission::ProductsWrite);
    let router = admin_route(router, read, routes!(list_products));
    let router = admin_route(router, write, routes!(create_product));
    let router = admin_route(router, read, routes!(get_product));
    let router = admin_route(router, write, routes!(update_product));
    admin_route(router, write, routes!(delete_product))
}
