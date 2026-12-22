//! `impl VariantLifecycle for Inventory`: stok awal dan penjaga hapus varian
//! (SPEC-012 Requirement 3 dan 10).

use async_trait::async_trait;
use domain_catalog::{VariantLifecycle, VariantLifecycleError};
use outbox::Actor;
use shared_kernel::VariantId;
use sqlx::PgConnection;

use super::inventory::Inventory;
use crate::domain::movement::{Movement, MovementKind};
use crate::domain::stock::{lock_order, plan_remove};
use crate::error::InventoryError;
use crate::infrastructure::stock_repo as repo;

fn lifecycle_error(error: InventoryError) -> VariantLifecycleError {
    VariantLifecycleError::Database(Box::new(error))
}

#[async_trait]
impl VariantLifecycle for Inventory {
    async fn variants_created(
        &self,
        conn: &mut PgConnection,
        ids: &[VariantId],
    ) -> Result<(), VariantLifecycleError> {
        let created = repo::insert_initial_stock(conn, ids, self.now())
            .await
            .map_err(lifecycle_error)?;
        let movements: Vec<Movement> = created
            .into_iter()
            .map(|variant_id| Movement {
                variant_id,
                kind: MovementKind::Initial,
                delta_on_hand: 0,
                delta_reserved: 0,
                on_hand_after: 0,
                reserved_after: 0,
                order_id: None,
                admin_id: None,
                note: None,
            })
            .collect();
        self.write_effects(conn, &movements, &[], Actor::system())
            .await
            .map_err(lifecycle_error)
    }

    async fn variants_removing(
        &self,
        conn: &mut PgConnection,
        ids: &[VariantId],
    ) -> Result<(), VariantLifecycleError> {
        let order = lock_order(ids);
        let stocks = repo::lock_stocks(conn, &order)
            .await
            .map_err(lifecycle_error)?;
        // Dibaca sesudah kunci baris: `reserve` yang menang menahan kunci lebih dulu dan
        // reservasinya terlihat di sini (Requirement 10.5).
        let busy = repo::variants_with_open_reservation(conn, &order)
            .await
            .map_err(lifecycle_error)?;
        let plan = plan_remove(&stocks, &order, &busy).map_err(VariantLifecycleError::InUse)?;
        if plan.deletes.is_empty() {
            return Ok(());
        }
        self.write_effects(conn, &plan.movements, &[], Actor::system())
            .await
            .map_err(lifecycle_error)?;
        repo::delete_stocks(conn, &plan.deletes)
            .await
            .map_err(lifecycle_error)
    }
}
