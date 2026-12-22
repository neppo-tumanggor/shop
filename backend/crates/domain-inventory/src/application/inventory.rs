//! Use case `Inventory`: reservasi (kontrak R2), penyesuaian admin, dan pembacaan
//! (SPEC-012 design C2).

use std::collections::HashMap;
use std::sync::Arc;

use outbox::Actor;
use shared_kernel::{AdminUserId, Clock, Cursor, OrderId, Timestamp, VariantId};
use sqlx::{PgConnection, PgPool};

use crate::domain::events::{low_stock_event, stock_changed_event};
use crate::domain::movement::{Movement, MovementRecord};
use crate::domain::quantity::FieldIssue;
use crate::domain::reservation::{
    Transition, TransitionPlan, plan_commit, plan_release, plan_restock,
};
use crate::domain::reserve_plan::{ReserveItem, ReservePlan, merge_items, plan_reserve};
use crate::domain::stock::{
    AdjustItem, LowStock, Stock, StockRecord, lock_order, plan_adjust, validate_threshold,
};
use crate::error::InventoryError;
use crate::infrastructure::stock_repo::{self as repo, ListQuery};

/// Batas bawaan dan maksimum daftar stok.
const STOCK_DEFAULT_LIMIT: u16 = 50;
const STOCK_MAX_LIMIT: u16 = 100;
/// Batas bawaan dan maksimum riwayat mutasi (Requirement 8.4).
const MOVEMENT_DEFAULT_LIMIT: u16 = 50;
const MOVEMENT_MAX_LIMIT: u16 = 200;

/// Penyaring daftar stok (Requirement 11.1).
#[derive(Debug, Clone, Default)]
pub struct StockFilter {
    /// Hanya varian ini bila diisi (id varian satu produk, dari Katalog).
    pub variant_ids: Option<Vec<VariantId>>,
    /// `low` atau `out` bila diisi.
    pub status: Option<StockStatus>,
}

/// Status penyaring daftar stok.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockStatus {
    /// Tersedia pada atau di bawah batas efektif.
    Low,
    /// Tersedia 0.
    Out,
}

/// Satu halaman daftar stok.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockPage {
    /// Isi halaman.
    pub items: Vec<StockRecord>,
    /// Kursor halaman berikutnya; `None` bila habis.
    pub next_cursor: Option<String>,
}

/// Satu halaman riwayat mutasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovementPage {
    /// Isi halaman, terbaru lebih dulu.
    pub items: Vec<MovementRecord>,
    /// Kursor halaman berikutnya; `None` bila habis.
    pub next_cursor: Option<String>,
}

/// Use case inventori.
#[derive(Clone)]
pub struct Inventory {
    pool: PgPool,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for Inventory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Inventory(..)")
    }
}

fn issue(path: &str, code: &'static str) -> InventoryError {
    InventoryError::Validation(vec![FieldIssue::new(path, code)])
}

impl Inventory {
    /// Merakit dari pool dan jam.
    #[must_use]
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>) -> Self {
        Self { pool, clock }
    }

    pub(crate) fn now(&self) -> Timestamp {
        self.clock.now()
    }

    pub(crate) fn clock(&self) -> &dyn Clock {
        self.clock.as_ref()
    }

    /// Menulis mutasi, lalu event `StokMenipis` dalam transaksi pemanggil.
    pub(crate) async fn write_effects(
        &self,
        conn: &mut PgConnection,
        movements: &[Movement],
        low_stock: &[LowStock],
        actor: Actor,
    ) -> Result<(), InventoryError> {
        repo::insert_movements(conn, movements, self.now()).await?;
        for low in low_stock {
            let event = low_stock_event(self.clock(), actor, low)?;
            outbox::write_event(conn, event).await?;
        }
        Ok(())
    }

    /// Menahan stok untuk pesanan baru, semua-atau-tidak, dalam transaksi pemanggil
    /// (Requirement 4). Idempoten per `order_id`.
    ///
    /// # Errors
    ///
    /// [`InventoryError::Validation`], [`InventoryError::InsufficientStock`] (semua kekurangan),
    /// [`InventoryError::ReservationMismatch`], [`InventoryError::ReservationState`]; kesalahan
    /// database atau event.
    pub async fn reserve(
        &self,
        conn: &mut PgConnection,
        order_id: OrderId,
        items: &[ReserveItem],
    ) -> Result<(), InventoryError> {
        let merged = merge_items(items).map_err(InventoryError::Validation)?;
        let ids: Vec<VariantId> = merged.iter().map(|(id, _)| *id).collect();
        // Kunci baris dulu, baru periksa reservasi yang ada: dua panggilan serentak dengan
        // `order_id` sama berebut kunci yang sama (Requirement 4.5).
        let stocks = repo::lock_stocks(conn, &ids).await?;
        let existing = repo::lock_reservations(conn, order_id).await?;
        let plan = plan_reserve(&stocks, &existing, order_id, &merged)?;
        self.apply_reserve(conn, &plan).await
    }

    async fn apply_reserve(
        &self,
        conn: &mut PgConnection,
        plan: &ReservePlan,
    ) -> Result<(), InventoryError> {
        if plan.is_noop() {
            return Ok(());
        }
        let now = self.now();
        repo::apply_stock_updates(conn, &plan.stock_updates, now).await?;
        repo::insert_reservations(conn, &plan.reservations, now).await?;
        self.write_effects(conn, &plan.movements, &plan.low_stock, Actor::system())
            .await
    }

    /// Mengubah tahanan menjadi pengurangan permanen saat pembayaran dikonfirmasi
    /// (Requirement 5). Idempoten.
    ///
    /// # Errors
    ///
    /// [`InventoryError::NoReservation`], [`InventoryError::ReservationState`]; kesalahan
    /// database atau event.
    pub async fn commit_reservation(
        &self,
        conn: &mut PgConnection,
        order_id: OrderId,
    ) -> Result<(), InventoryError> {
        self.transition(conn, order_id, Transition::Commit).await
    }

    /// Melepas tahanan saat pesanan batal sebelum dibayar (Requirement 6.1). Idempoten.
    ///
    /// # Errors
    ///
    /// Sama dengan [`Inventory::commit_reservation`].
    pub async fn release_reservation(
        &self,
        conn: &mut PgConnection,
        order_id: OrderId,
    ) -> Result<(), InventoryError> {
        self.transition(conn, order_id, Transition::Release).await
    }

    /// Mengembalikan stok saat pesanan batal setelah dibayar (Requirement 6.2). Idempoten.
    ///
    /// # Errors
    ///
    /// Sama dengan [`Inventory::commit_reservation`].
    pub async fn restock(
        &self,
        conn: &mut PgConnection,
        order_id: OrderId,
    ) -> Result<(), InventoryError> {
        self.transition(conn, order_id, Transition::Restock).await
    }

    /// Urutan kunci seragam: baris stok (berurut) lebih dulu, baru reservasi pesanan, sehingga
    /// tidak ada siklus tunggu dengan `reserve`.
    async fn transition(
        &self,
        conn: &mut PgConnection,
        order_id: OrderId,
        op: Transition,
    ) -> Result<(), InventoryError> {
        let ids = repo::reservation_variants(conn, order_id).await?;
        let stocks = repo::lock_stocks(conn, &ids).await?;
        let existing = repo::lock_reservations(conn, order_id).await?;
        let plan: TransitionPlan = match op {
            Transition::Commit => plan_commit(&stocks, &existing)?,
            Transition::Release => plan_release(&stocks, &existing)?,
            Transition::Restock => plan_restock(&stocks, &existing)?,
        };
        if plan.is_noop() {
            return Ok(());
        }
        let now = self.now();
        repo::apply_stock_updates(conn, &plan.stock_updates, now).await?;
        repo::update_statuses(conn, order_id, &plan.status_changes, now).await?;
        self.write_effects(conn, &plan.movements, &plan.low_stock, Actor::system())
            .await
    }

    /// Stok tersedia per varian; varian tanpa Stock dilaporkan 0 (Requirement 12.1).
    ///
    /// # Errors
    ///
    /// Kesalahan database.
    pub async fn available(
        &self,
        ids: &[VariantId],
    ) -> Result<HashMap<VariantId, u32>, InventoryError> {
        let mut conn = self.pool.acquire().await?;
        let mut map: HashMap<VariantId, u32> = ids.iter().map(|id| (*id, 0)).collect();
        for (id, available) in repo::available(&mut conn, ids).await? {
            map.insert(id, available);
        }
        Ok(map)
    }

    /// Satu Stock, tanpa kunci.
    ///
    /// # Errors
    ///
    /// Kesalahan database.
    pub async fn get(&self, id: VariantId) -> Result<Option<StockRecord>, InventoryError> {
        let mut conn = self.pool.acquire().await?;
        repo::get_stock(&mut conn, id).await
    }

    /// Daftar stok urut `available` menaik lalu `variant_id` (Requirement 11.1).
    ///
    /// # Errors
    ///
    /// [`InventoryError::Validation`] (kolom `limit` atau `cursor`); kesalahan database.
    pub async fn list(
        &self,
        filter: StockFilter,
        limit: Option<u16>,
        cursor: Option<&str>,
    ) -> Result<StockPage, InventoryError> {
        let limit = limit.unwrap_or(STOCK_DEFAULT_LIMIT);
        if limit == 0 || limit > STOCK_MAX_LIMIT {
            return Err(issue("limit", "OUT_OF_RANGE"));
        }
        let after = cursor
            .map(|text| {
                let cursor = Cursor::decode(text).map_err(|_| issue("cursor", "INVALID"))?;
                let available = cursor
                    .sort_key()
                    .parse::<i32>()
                    .map_err(|_| issue("cursor", "INVALID"))?;
                Ok::<_, InventoryError>((available, VariantId::from_uuid(cursor.id())))
            })
            .transpose()?;
        let query = ListQuery {
            variants: filter.variant_ids,
            status: filter.status.map(|s| match s {
                StockStatus::Low => "low",
                StockStatus::Out => "out",
            }),
            limit: i64::from(limit) + 1,
            after,
        };
        let mut conn = self.pool.acquire().await?;
        let mut items = repo::list_stock(&mut conn, &query).await?;
        let next_cursor = if items.len() > usize::from(limit) {
            items.truncate(usize::from(limit));
            items.last().map(|last| {
                Cursor::new(
                    last.stock.available().to_string(),
                    last.stock.variant_id.as_uuid(),
                )
                .encode()
            })
        } else {
            None
        };
        Ok(StockPage { items, next_cursor })
    }

    /// Riwayat mutasi satu varian, terbaru lebih dulu (Requirement 8.4).
    ///
    /// # Errors
    ///
    /// [`InventoryError::Validation`] (kolom `limit` atau `cursor`); kesalahan database.
    pub async fn movements(
        &self,
        id: VariantId,
        limit: Option<u16>,
        cursor: Option<&str>,
    ) -> Result<MovementPage, InventoryError> {
        let limit = limit.unwrap_or(MOVEMENT_DEFAULT_LIMIT);
        if limit == 0 || limit > MOVEMENT_MAX_LIMIT {
            return Err(issue("limit", "OUT_OF_RANGE"));
        }
        let after = cursor
            .map(|text| {
                let cursor = Cursor::decode(text).map_err(|_| issue("cursor", "INVALID"))?;
                let micros = cursor
                    .sort_key()
                    .parse::<i64>()
                    .map_err(|_| issue("cursor", "INVALID"))?;
                let at = Timestamp::from_unix_timestamp_nanos(i128::from(micros) * 1_000)
                    .map_err(|_| issue("cursor", "INVALID"))?;
                Ok::<_, InventoryError>((at, cursor.id()))
            })
            .transpose()?;
        let mut conn = self.pool.acquire().await?;
        let mut items = repo::list_movements(&mut conn, id, after, i64::from(limit) + 1).await?;
        let next_cursor = if items.len() > usize::from(limit) {
            items.truncate(usize::from(limit));
            items.last().and_then(|last| {
                let micros = i64::try_from(last.created_at.unix_timestamp_nanos() / 1_000).ok()?;
                Some(Cursor::new(micros.to_string(), last.id).encode())
            })
        } else {
            None
        };
        Ok(MovementPage { items, next_cursor })
    }

    /// Penyesuaian admin atomik (Requirement 7); satu percobaan ulang bila `deadlock_detected`.
    ///
    /// # Errors
    ///
    /// [`InventoryError::Validation`] (jalur `items[i].…`), [`InventoryError::StockBelowReserved`];
    /// kesalahan database atau event.
    pub async fn adjust(
        &self,
        actor: AdminUserId,
        items: Vec<AdjustItem>,
    ) -> Result<Vec<StockRecord>, InventoryError> {
        match self.adjust_once(actor, &items).await {
            Err(error) if repo::is_deadlock(&error) => self.adjust_once(actor, &items).await,
            other => other,
        }
    }

    async fn adjust_once(
        &self,
        actor: AdminUserId,
        items: &[AdjustItem],
    ) -> Result<Vec<StockRecord>, InventoryError> {
        let ids: Vec<VariantId> = items.iter().map(|i| i.variant_id).collect();
        let mut tx = self.pool.begin().await?;
        let stocks: Vec<Stock> = repo::lock_stocks(&mut tx, &ids).await?;
        let plan = plan_adjust(&stocks, items, actor)?;
        repo::apply_stock_updates(&mut tx, &plan.updates, self.now()).await?;
        let actor_event = Actor::admin(actor);
        self.write_effects(&mut tx, &plan.movements, &plan.low_stock, actor_event)
            .await?;
        for adjusted in &plan.adjusted {
            let event = stock_changed_event(self.clock(), actor, adjusted)?;
            outbox::write_event(&mut tx, event).await?;
        }
        let records = repo::get_stocks(&mut tx, &lock_order(&ids)).await?;
        tx.commit().await?;
        // Urutan respons mengikuti urutan butir permintaan.
        let by_id: HashMap<VariantId, StockRecord> = records
            .into_iter()
            .map(|r| (r.stock.variant_id, r))
            .collect();
        Ok(ids.iter().filter_map(|id| by_id.get(id).cloned()).collect())
    }

    /// Mengubah batas stok menipis khusus (Requirement 9.4, 11); tidak menulis mutasi atau event.
    ///
    /// # Errors
    ///
    /// [`InventoryError::Validation`] (kolom `low_stock_threshold`), [`InventoryError::NotFound`];
    /// kesalahan database.
    pub async fn set_threshold(
        &self,
        id: VariantId,
        threshold: Option<u32>,
    ) -> Result<StockRecord, InventoryError> {
        validate_threshold(threshold).map_err(|code| issue("low_stock_threshold", code))?;
        let mut conn = self.pool.acquire().await?;
        repo::set_threshold(&mut conn, id, threshold, self.now())
            .await?
            .ok_or(InventoryError::NotFound)
    }
}
