//! Payload event `StokDiubah` dan `StokMenipis`, versi 1 (SPEC-012 Requirement 13).
//!
//! Payload hanya memuat id dan angka; tanpa `note` atau data pribadi.

use outbox::{Actor, NewEvent, OutboxError};
use serde_json::json;
use shared_kernel::{AdminUserId, Clock};

use super::stock::{AdjustedItem, LowStock};

/// Jenis event penyesuaian stok.
pub const STOCK_CHANGED: &str = "StokDiubah";
/// Jenis event stok menipis.
pub const LOW_STOCK: &str = "StokMenipis";
/// Versi payload kedua event.
pub const EVENT_VERSION: u16 = 1;

/// Event `StokDiubah` untuk satu butir penyesuaian, aktor admin.
///
/// # Errors
///
/// [`OutboxError`] bila amplop tidak sah (tidak terjadi untuk payload ini).
pub fn stock_changed_event(
    clock: &dyn Clock,
    admin: AdminUserId,
    item: &AdjustedItem,
) -> Result<NewEvent, OutboxError> {
    NewEvent::new(
        clock,
        STOCK_CHANGED,
        EVENT_VERSION,
        Actor::admin(admin),
        json!({
            "variant_id": item.variant_id.to_string(),
            "delta": item.delta,
            "on_hand_before": item.on_hand_before,
            "on_hand_after": item.on_hand_after,
        }),
    )
}

/// Event `StokMenipis`; aktor admin untuk penyesuaian, `system` untuk lainnya.
///
/// # Errors
///
/// [`OutboxError`] bila amplop tidak sah (tidak terjadi untuk payload ini).
pub fn low_stock_event(
    clock: &dyn Clock,
    actor: Actor,
    low: &LowStock,
) -> Result<NewEvent, OutboxError> {
    NewEvent::new(
        clock,
        LOW_STOCK,
        EVENT_VERSION,
        actor,
        json!({
            "variant_id": low.variant_id.to_string(),
            "available": low.available,
            "threshold": low.threshold,
        }),
    )
}
