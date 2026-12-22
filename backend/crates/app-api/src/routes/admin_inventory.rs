//! Rute admin inventori: stok, penyesuaian, ambang, dan riwayat (SPEC-012 C6, Requirement 11).
//! Semuanya lewat `admin_route`; komposisi dengan Katalog terjadi di sini, bukan lewat join.

use std::collections::HashMap;

use axum::extract::State;
use axum::{Extension, Json};
use domain_admin_access::{AuthContext, Permission};
use domain_catalog::VariantBrief;
use domain_inventory::{
    AdjustItem, MovementKind, StockFilter, StockRecord, StockStatus,
    domain::movement::MovementRecord,
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::json;
use shared_kernel::{FieldError, ProductId, Timestamp, ValidationError, VariantId};
use time::format_description::well_known::Rfc3339;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::admin_route::{Access, admin_route};
use crate::errors::ApiError;
use crate::extract::{ApiJson, ApiPath, ApiQuery, Validate};
use crate::state::AppState;

impl Validate for VariantId {}

fn rfc3339(value: Timestamp) -> String {
    value.format(&Rfc3339).unwrap_or_default()
}

/// Produk pemilik varian (keterangan dari Katalog).
#[derive(Debug, Serialize, ToSchema)]
pub struct ProductRefView {
    /// Id produk.
    pub id: String,
    /// Nama produk.
    pub name: String,
}

/// Keadaan stok satu varian beserta keterangan Katalog.
#[derive(Debug, Serialize, ToSchema)]
pub struct StockView {
    /// Id varian.
    pub variant_id: String,
    /// Unit fisik yang dimiliki.
    pub on_hand: u32,
    /// Unit yang ditahan pesanan yang belum dibayar.
    pub reserved: u32,
    /// Stok tersedia (`on_hand - reserved`).
    pub available: u32,
    /// Batas stok menipis yang diatur; `null` berarti bawaan.
    pub low_stock_threshold: Option<u32>,
    /// Batas yang berlaku (bawaan 5).
    pub effective_threshold: u32,
    /// Benar bila tersedia pada atau di bawah batas efektif.
    pub low: bool,
    /// Terakhir berubah (RFC 3339, UTC).
    pub updated_at: String,
    /// SKU varian; `null` bila Katalog tidak lagi mengenalnya.
    pub sku: Option<String>,
    /// Label varian; `null` bila Katalog tidak lagi mengenalnya.
    pub label: Option<String>,
    /// Varian aktif; `null` bila Katalog tidak lagi mengenalnya.
    pub variant_active: Option<bool>,
    /// Produk pemilik; `null` bila Katalog tidak lagi mengenalnya.
    pub product: Option<ProductRefView>,
}

fn stock_view(record: &StockRecord, brief: Option<&VariantBrief>) -> StockView {
    let s = &record.stock;
    StockView {
        variant_id: s.variant_id.to_string(),
        on_hand: s.on_hand,
        reserved: s.reserved,
        available: s.available(),
        low_stock_threshold: s.low_stock_threshold,
        effective_threshold: s.effective_threshold(),
        low: s.is_low(),
        updated_at: rfc3339(record.updated_at),
        sku: brief.map(|b| b.sku.clone()),
        label: brief.map(|b| b.label.clone()),
        variant_active: brief.map(|b| b.active),
        product: brief.map(|b| ProductRefView {
            id: b.product_id.to_string(),
            name: b.product_name.clone(),
        }),
    }
}

/// Mengambil keterangan Katalog untuk semua varian sekaligus (satu kueri).
async fn compose(state: &AppState, records: &[StockRecord]) -> Result<Vec<StockView>, ApiError> {
    let ids: Vec<VariantId> = records.iter().map(|r| r.stock.variant_id).collect();
    let briefs: HashMap<VariantId, VariantBrief> = state
        .catalog
        .products
        .variant_briefs(&ids)
        .await?
        .into_iter()
        .map(|b| (b.variant_id, b))
        .collect();
    Ok(records
        .iter()
        .map(|r| stock_view(r, briefs.get(&r.stock.variant_id)))
        .collect())
}

/// Satu halaman daftar stok.
#[derive(Debug, Serialize, ToSchema)]
pub struct StockListResponse {
    /// Isi halaman (Available menaik, lalu id varian).
    pub items: Vec<StockView>,
    /// Kursor halaman berikutnya; `null` bila habis.
    pub next_cursor: Option<String>,
}

/// Daftar stok yang berisi respons penyesuaian.
#[derive(Debug, Serialize, ToSchema)]
pub struct AdjustmentResponse {
    /// Keadaan stok terkini, urut seperti butir permintaan.
    pub items: Vec<StockView>,
}

/// Satu baris riwayat stok.
#[derive(Debug, Serialize, ToSchema)]
pub struct MovementView {
    /// Id mutasi.
    pub id: String,
    /// `initial`, `adjust`, `reserve`, `release`, `commit`, `restock`, atau `removed`.
    pub kind: String,
    /// Perubahan `on_hand`.
    pub delta_on_hand: i64,
    /// Perubahan `reserved`.
    pub delta_reserved: i64,
    /// `on_hand` sesudah mutasi.
    pub on_hand_after: u32,
    /// `reserved` sesudah mutasi.
    pub reserved_after: u32,
    /// Pesanan pemicu; `null` bila tidak ada.
    pub order_id: Option<String>,
    /// Admin pemicu; `null` bila tidak ada.
    pub admin_id: Option<String>,
    /// Catatan admin; `null` bila tidak ada.
    pub note: Option<String>,
    /// Saat dicatat (RFC 3339, UTC).
    pub created_at: String,
}

impl From<&MovementRecord> for MovementView {
    fn from(r: &MovementRecord) -> Self {
        let m = &r.movement;
        Self {
            id: r.id.to_string(),
            kind: MovementKind::as_str(m.kind).to_owned(),
            delta_on_hand: m.delta_on_hand,
            delta_reserved: m.delta_reserved,
            on_hand_after: m.on_hand_after,
            reserved_after: m.reserved_after,
            order_id: m.order_id.map(|o| o.to_string()),
            admin_id: m.admin_id.map(|a| a.to_string()),
            note: m.note.clone(),
            created_at: rfc3339(r.created_at),
        }
    }
}

/// Satu halaman riwayat.
#[derive(Debug, Serialize, ToSchema)]
pub struct MovementListResponse {
    /// Isi halaman, terbaru lebih dulu.
    pub items: Vec<MovementView>,
    /// Kursor halaman berikutnya; `null` bila habis.
    pub next_cursor: Option<String>,
}

/// Parameter kueri daftar stok.
#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
#[serde(deny_unknown_fields)]
pub struct ListStockQuery {
    /// Hanya varian produk ini; produk yang tidak ada memberi daftar kosong.
    #[param(value_type = Option<String>, format = "uuid")]
    #[schema(value_type = Option<String>, format = "uuid")]
    pub product_id: Option<ProductId>,
    /// `low` atau `out`.
    pub status: Option<String>,
    /// Jumlah per halaman (bawaan 50, maksimal 100).
    pub limit: Option<u16>,
    /// Kursor dari halaman sebelumnya.
    pub cursor: Option<String>,
}

impl ListStockQuery {
    fn status_filter(&self) -> Result<Option<StockStatus>, ValidationError> {
        match self.status.as_deref() {
            None => Ok(None),
            Some("low") => Ok(Some(StockStatus::Low)),
            Some("out") => Ok(Some(StockStatus::Out)),
            Some(_) => Err(ValidationError::new(
                "VALIDATION_FAILED",
                vec![FieldError {
                    field: "status",
                    code: "INVALID",
                }],
            )),
        }
    }
}

impl Validate for ListStockQuery {
    fn validate(&self) -> Result<(), ValidationError> {
        self.status_filter().map(|_| ())
    }
}

/// Parameter kueri riwayat.
#[derive(Debug, Deserialize, ToSchema, utoipa::IntoParams)]
#[serde(deny_unknown_fields)]
pub struct ListMovementsQuery {
    /// Jumlah per halaman (bawaan 50, maksimal 200).
    pub limit: Option<u16>,
    /// Kursor dari halaman sebelumnya.
    pub cursor: Option<String>,
}

impl Validate for ListMovementsQuery {}

/// Satu butir penyesuaian.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AdjustItemRequest {
    /// Varian yang disesuaikan.
    #[schema(value_type = String, format = "uuid")]
    pub variant_id: VariantId,
    /// Selisih `on_hand`, bukan nol, nilai mutlak paling banyak 1.000.000.
    pub delta: i64,
    /// Catatan (paling banyak 200 karakter).
    pub note: Option<String>,
}

/// Penyesuaian atomik 1 sampai 100 butir.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AdjustRequest {
    /// Butir penyesuaian.
    pub items: Vec<AdjustItemRequest>,
}

impl Validate for AdjustRequest {}

#[allow(clippy::option_option)] // Tiga keadaan (ada, null, tidak ada) memang perlu dua lapis.
fn double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

/// Mengubah batas stok menipis.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PatchStockRequest {
    /// Bilangan bulat 0 sampai 100.000, atau `null` untuk memakai bawaan.
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<u32>, nullable)]
    #[allow(clippy::option_option)]
    pub low_stock_threshold: Option<Option<u32>>,
}

impl Validate for PatchStockRequest {
    fn validate(&self) -> Result<(), ValidationError> {
        if self.low_stock_threshold.is_none() {
            return Err(ValidationError::new(
                "VALIDATION_FAILED",
                vec![FieldError {
                    field: "low_stock_threshold",
                    code: "REQUIRED",
                }],
            ));
        }
        Ok(())
    }
}

fn example_stock() -> serde_json::Value {
    json!({"variant_id": "0193a1b2-0000-7000-8000-0000000000e1", "on_hand": 12, "reserved": 3,
        "available": 9, "low_stock_threshold": null, "effective_threshold": 5, "low": false,
        "updated_at": "2026-12-22T08:00:00Z", "sku": "KAOS-M-HITAM", "label": "M / Hitam",
        "variant_active": true,
        "product": {"id": "0193a1b2-0000-7000-8000-0000000000d1", "name": "Kaos Polos"}})
}

#[utoipa::path(
    get, path = "/admin/inventory/stock", operation_id = "adminListStock", tag = "admin-inventory",
    summary = "Daftar stok (Available menaik, lalu id varian), dapat disaring",
    params(ListStockQuery),
    responses((status = 200, description = "Satu halaman stok", body = StockListResponse,
        example = json!({"items": [example_stock()], "next_cursor": null})))
)]
pub(crate) async fn list_stock(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListStockQuery>,
) -> Result<Json<StockListResponse>, ApiError> {
    let variant_ids = match query.product_id {
        Some(product_id) => Some(
            state
                .catalog
                .products
                .variant_ids_of_product(product_id)
                .await?,
        ),
        None => None,
    };
    let page = state
        .inventory
        .list(
            StockFilter {
                variant_ids,
                status: query.status_filter()?,
            },
            query.limit,
            query.cursor.as_deref(),
        )
        .await?;
    Ok(Json(StockListResponse {
        items: compose(&state, &page.items).await?,
        next_cursor: page.next_cursor,
    }))
}

#[utoipa::path(
    get, path = "/admin/inventory/stock/{variant_id}", operation_id = "adminGetStock",
    tag = "admin-inventory", summary = "Stok satu varian",
    params(("variant_id" = String, Path, description = "Id varian")),
    responses((status = 200, description = "Stok", body = StockView, example = json!(example_stock())),
              (status = 404, description = "Stok tidak ditemukan (NOT_FOUND)"))
)]
pub(crate) async fn get_stock(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<VariantId>,
) -> Result<Json<StockView>, ApiError> {
    let record = state
        .inventory
        .get(id)
        .await?
        .ok_or(domain_inventory::InventoryError::NotFound)?;
    let mut views = compose(&state, std::slice::from_ref(&record)).await?;
    views
        .pop()
        .map(Json)
        .ok_or_else(|| ApiError::generic("NOT_FOUND"))
}

#[utoipa::path(
    patch, path = "/admin/inventory/stock/{variant_id}", operation_id = "adminUpdateStock",
    tag = "admin-inventory", summary = "Mengubah batas stok menipis varian",
    params(("variant_id" = String, Path, description = "Id varian")),
    request_body = PatchStockRequest,
    responses((status = 200, description = "Stok diperbarui", body = StockView, example = json!(example_stock())),
              (status = 404, description = "Stok tidak ditemukan (NOT_FOUND)"))
)]
pub(crate) async fn update_stock(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<VariantId>,
    ApiJson(input): ApiJson<PatchStockRequest>,
) -> Result<Json<StockView>, ApiError> {
    let record = state
        .inventory
        .set_threshold(id, input.low_stock_threshold.flatten())
        .await?;
    let mut views = compose(&state, std::slice::from_ref(&record)).await?;
    views
        .pop()
        .map(Json)
        .ok_or_else(|| ApiError::generic("NOT_FOUND"))
}

#[utoipa::path(
    post, path = "/admin/inventory/adjustments", operation_id = "adminAdjustStock",
    tag = "admin-inventory",
    summary = "Penyesuaian stok atomik (1 sampai 100 butir)",
    request_body = AdjustRequest,
    responses((status = 200, description = "Stok terkini tiap butir", body = AdjustmentResponse,
        example = json!({"items": [example_stock()]})),
        (status = 409, description = "STOCK_BELOW_RESERVED: stok akan lebih kecil dari yang ditahan"))
)]
pub(crate) async fn adjust_stock(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiJson(input): ApiJson<AdjustRequest>,
) -> Result<Json<AdjustmentResponse>, ApiError> {
    let items = input
        .items
        .into_iter()
        .map(|i| AdjustItem {
            variant_id: i.variant_id,
            delta: i.delta,
            note: i.note,
        })
        .collect();
    let records = state.inventory.adjust(ctx.principal.id, items).await?;
    Ok(Json(AdjustmentResponse {
        items: compose(&state, &records).await?,
    }))
}

#[utoipa::path(
    get, path = "/admin/inventory/stock/{variant_id}/movements",
    operation_id = "adminListStockMovements", tag = "admin-inventory",
    summary = "Riwayat stok varian (terbaru lebih dulu)",
    params(("variant_id" = String, Path, description = "Id varian"), ListMovementsQuery),
    responses((status = 200, description = "Satu halaman riwayat", body = MovementListResponse,
        example = json!({"items": [{"id": "0193a1b2-0000-7000-8000-0000000000a1", "kind": "adjust",
            "delta_on_hand": 10, "delta_reserved": 0, "on_hand_after": 12, "reserved_after": 3,
            "order_id": null, "admin_id": "0193a1b2-0000-7000-8000-0000000000b1",
            "note": "Barang masuk", "created_at": "2026-12-22T08:00:00Z"}], "next_cursor": null})),
        (status = 404, description = "Stok tidak ditemukan (NOT_FOUND)"))
)]
pub(crate) async fn list_movements(
    State(state): State<AppState>,
    ApiPath(id): ApiPath<VariantId>,
    ApiQuery(query): ApiQuery<ListMovementsQuery>,
) -> Result<Json<MovementListResponse>, ApiError> {
    if state.inventory.get(id).await?.is_none() {
        return Err(domain_inventory::InventoryError::NotFound.into());
    }
    let page = state
        .inventory
        .movements(id, query.limit, query.cursor.as_deref())
        .await?;
    Ok(Json(MovementListResponse {
        items: page.items.iter().map(MovementView::from).collect(),
        next_cursor: page.next_cursor,
    }))
}

/// Rute inventori admin; semuanya lewat `admin_route`.
#[must_use]
pub fn router(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    let read = Access::Permission(Permission::ProductsRead);
    let write = Access::Permission(Permission::ProductsWrite);
    let router = admin_route(router, read, routes!(list_stock));
    let router = admin_route(router, read, routes!(get_stock));
    let router = admin_route(router, write, routes!(update_stock));
    let router = admin_route(router, write, routes!(adjust_stock));
    admin_route(router, read, routes!(list_movements))
}
