//! Alat bantu uji integrasi inventori.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use std::sync::Arc;

use shared_kernel::{AdminUserId, ManualClock, OrderId, Timestamp, VariantId};
use sqlx::PgPool;

use crate::{Inventory, InventoryError, ReserveItem};
use domain_catalog::VariantLifecycle;

pub(super) fn t0() -> Timestamp {
    Timestamp::from_unix_timestamp(1_800_000_000).unwrap()
}

pub(super) struct Env {
    pub pool: PgPool,
    pub inv: Inventory,
    pub clock: ManualClock,
    pub admin: AdminUserId,
}

pub(super) fn env(pool: PgPool) -> Env {
    let clock = ManualClock::at(t0());
    Env {
        inv: Inventory::new(pool.clone(), Arc::new(clock.clone())),
        pool,
        clock,
        admin: AdminUserId::new(),
    }
}

pub(super) fn row(variant: VariantId, quantity: u32) -> ReserveItem {
    ReserveItem {
        variant_id: variant,
        quantity,
    }
}

impl Env {
    /// Membuat `n` varian dengan stok awal 0 lewat hook siklus hidup.
    pub async fn variants(&self, n: usize) -> Vec<VariantId> {
        let ids: Vec<VariantId> = (0..n).map(|_| VariantId::new()).collect();
        let mut conn = self.pool.acquire().await.unwrap();
        self.inv.variants_created(&mut conn, &ids).await.unwrap();
        ids
    }

    /// Membuat satu varian dengan `on_hand` tertentu.
    pub async fn variant_with(&self, on_hand: i64) -> VariantId {
        let id = self.variants(1).await[0];
        if on_hand != 0 {
            self.adjust(id, on_hand).await;
        }
        id
    }

    pub async fn adjust(&self, id: VariantId, delta: i64) {
        self.inv
            .adjust(
                self.admin,
                vec![crate::AdjustItem {
                    variant_id: id,
                    delta,
                    note: None,
                }],
            )
            .await
            .unwrap();
    }

    pub async fn reserve(
        &self,
        order: OrderId,
        items: &[ReserveItem],
    ) -> Result<(), InventoryError> {
        let mut tx = self.pool.begin().await.unwrap();
        self.inv.reserve(&mut tx, order, items).await?;
        tx.commit().await.unwrap();
        Ok(())
    }

    pub async fn commit(&self, order: OrderId) -> Result<(), InventoryError> {
        let mut tx = self.pool.begin().await.unwrap();
        self.inv.commit_reservation(&mut tx, order).await?;
        tx.commit().await.unwrap();
        Ok(())
    }

    pub async fn release(&self, order: OrderId) -> Result<(), InventoryError> {
        let mut tx = self.pool.begin().await.unwrap();
        self.inv.release_reservation(&mut tx, order).await?;
        tx.commit().await.unwrap();
        Ok(())
    }

    pub async fn restock(&self, order: OrderId) -> Result<(), InventoryError> {
        let mut tx = self.pool.begin().await.unwrap();
        self.inv.restock(&mut tx, order).await?;
        tx.commit().await.unwrap();
        Ok(())
    }

    /// (`on_hand`, `reserved`, `available`) satu varian.
    pub async fn numbers(&self, id: VariantId) -> (u32, u32, u32) {
        let s = self.inv.get(id).await.unwrap().unwrap().stock;
        (s.on_hand, s.reserved, s.available())
    }

    /// Jumlah event outbox menurut jenis.
    pub async fn events(&self, kind: &str) -> Vec<serde_json::Value> {
        sqlx::query_scalar!(
            "SELECT payload FROM outbox_events WHERE event_type = $1 ORDER BY id",
            kind
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }

    /// P6 di basis data: jumlah mutasi = keadaan, `reserved` = jumlah reservasi `reserved`.
    pub async fn assert_conserved(&self) {
        let bad = sqlx::query_scalar!(
            "SELECT count(*) AS \"n!\" FROM inventory_stock s
             WHERE s.on_hand <> COALESCE((SELECT sum(delta_on_hand) FROM inventory_movements m WHERE m.variant_id = s.variant_id), 0)
                OR s.reserved <> COALESCE((SELECT sum(delta_reserved) FROM inventory_movements m WHERE m.variant_id = s.variant_id), 0)
                OR s.reserved <> COALESCE((SELECT sum(quantity) FROM inventory_reservations r WHERE r.variant_id = s.variant_id AND r.status = 'reserved'), 0)"
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        assert_eq!(bad, 0, "buku mutasi dan reservasi harus sama dengan stok");
    }
}
