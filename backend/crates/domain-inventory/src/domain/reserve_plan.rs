//! Penggabungan baris dan rencana reservasi semua-atau-tidak (SPEC-012 Requirement 4).

use std::collections::{BTreeMap, HashMap};

use shared_kernel::{OrderId, VariantId};

use super::movement::{Movement, MovementKind};
use super::quantity::{FieldIssue, MAX_RESERVE_QTY, Quantity};
use super::reservation::Reservation;
use super::reservation::ReservationStatus;
use super::stock::{LowStock, Stock, StockUpdate, low_stock_between};

/// Masukan mentah satu baris reservasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReserveItem {
    /// Varian yang ditahan.
    pub variant_id: VariantId,
    /// Jumlah unit (divalidasi).
    pub quantity: u32,
}

/// Baris kekurangan stok (Requirement 4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortage {
    /// Varian yang kurang.
    pub variant_id: VariantId,
    /// Jumlah gabungan yang diminta.
    pub requested: u32,
    /// Stok tersedia (0 bila Stock tidak ada).
    pub available: u32,
}

/// Alasan reservasi ditolak.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReserveError {
    /// Satu atau lebih varian kurang; berisi **semua** kekurangan, terurut menurut varian.
    InsufficientStock(Vec<Shortage>),
    /// `order_id` sama dengan himpunan baris berbeda.
    ReservationMismatch,
    /// Pesanan sudah punya reservasi yang bukan `reserved`.
    ReservationState,
}

/// Reservasi baru yang akan ditulis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewReservation {
    /// Pesanan pemilik.
    pub order_id: OrderId,
    /// Varian yang ditahan.
    pub variant_id: VariantId,
    /// Jumlah unit.
    pub quantity: Quantity,
}

/// Rencana reservasi; kosong berarti no-op (panggilan ulang yang idempoten).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReservePlan {
    /// Nilai akhir stok.
    pub stock_updates: Vec<StockUpdate>,
    /// Reservasi baru.
    pub reservations: Vec<NewReservation>,
    /// Mutasi `reserve` per varian.
    pub movements: Vec<Movement>,
    /// Peringatan stok menipis.
    pub low_stock: Vec<LowStock>,
}

impl ReservePlan {
    /// Tidak ada yang perlu ditulis.
    #[must_use]
    pub fn is_noop(&self) -> bool {
        self.reservations.is_empty()
    }
}

/// Menggabungkan baris varian sama, memvalidasi (Requirement 4.2), dan mengurutkan menurut varian.
///
/// # Errors
///
/// Daftar [`FieldIssue`]: `items` `REQUIRED` bila kosong; `items[i].quantity` `OUT_OF_RANGE`
/// untuk jumlah 0 atau jumlah gabungan di atas 1.000 (indeks butir pertama varian itu).
pub fn merge_items(items: &[ReserveItem]) -> Result<Vec<(VariantId, Quantity)>, Vec<FieldIssue>> {
    if items.is_empty() {
        return Err(vec![FieldIssue::new("items", "REQUIRED")]);
    }
    let mut issues = Vec::new();
    let mut merged: BTreeMap<VariantId, (usize, u64)> = BTreeMap::new();
    for (index, item) in items.iter().enumerate() {
        if item.quantity == 0 {
            issues.push(FieldIssue::new(
                format!("items[{index}].quantity"),
                "OUT_OF_RANGE",
            ));
        }
        let entry = merged.entry(item.variant_id).or_insert((index, 0));
        entry.1 += u64::from(item.quantity);
    }
    let mut out = Vec::with_capacity(merged.len());
    for (variant_id, (index, total)) in merged {
        match u32::try_from(total)
            .ok()
            .and_then(|t| Quantity::new(t).ok())
        {
            Some(quantity) => out.push((variant_id, quantity)),
            None if total > u64::from(MAX_RESERVE_QTY) => issues.push(FieldIssue::new(
                format!("items[{index}].quantity"),
                "OUT_OF_RANGE",
            )),
            None => {} // Jumlah 0 sudah dilaporkan di atas.
        }
    }
    if issues.is_empty() {
        Ok(out)
    } else {
        Err(issues)
    }
}

/// Menyusun reservasi semua-atau-tidak untuk `items` yang sudah digabung dan terurut.
///
/// # Errors
///
/// [`ReserveError::ReservationState`] bila pesanan punya reservasi bukan `reserved`,
/// [`ReserveError::ReservationMismatch`] bila himpunan baris berbeda, atau
/// [`ReserveError::InsufficientStock`] dengan semua kekurangan.
pub fn plan_reserve(
    stocks: &[Stock],
    existing: &[Reservation],
    order: OrderId,
    items: &[(VariantId, Quantity)],
) -> Result<ReservePlan, ReserveError> {
    if !existing.is_empty() {
        if existing
            .iter()
            .any(|r| r.status != ReservationStatus::Reserved)
        {
            return Err(ReserveError::ReservationState);
        }
        let mut have: Vec<(VariantId, Quantity)> = existing
            .iter()
            .map(|r| (r.variant_id, r.quantity))
            .collect();
        have.sort_unstable();
        let mut want = items.to_vec();
        want.sort_unstable();
        return if have == want {
            Ok(ReservePlan::default())
        } else {
            Err(ReserveError::ReservationMismatch)
        };
    }
    let by_id: HashMap<VariantId, &Stock> = stocks.iter().map(|s| (s.variant_id, s)).collect();
    let mut sorted = items.to_vec();
    sorted.sort_unstable();
    let mut shortages = Vec::new();
    let mut plan = ReservePlan::default();
    for (variant_id, quantity) in sorted {
        match by_id.get(&variant_id) {
            Some(before) if quantity.get() <= before.available() => {
                let after = Stock {
                    reserved: before.reserved + quantity.get(),
                    ..(*before).clone()
                };
                plan.stock_updates.push(StockUpdate {
                    variant_id,
                    on_hand: after.on_hand,
                    reserved: after.reserved,
                });
                plan.reservations.push(NewReservation {
                    order_id: order,
                    variant_id,
                    quantity,
                });
                plan.movements.push(Movement {
                    variant_id,
                    kind: MovementKind::Reserve,
                    delta_on_hand: 0,
                    delta_reserved: i64::from(quantity.get()),
                    on_hand_after: after.on_hand,
                    reserved_after: after.reserved,
                    order_id: Some(order),
                    admin_id: None,
                    note: None,
                });
                plan.low_stock.extend(low_stock_between(before, &after));
            }
            other => shortages.push(Shortage {
                variant_id,
                requested: quantity.get(),
                available: other.map_or(0, |s| s.available()),
            }),
        }
    }
    if shortages.is_empty() {
        Ok(plan)
    } else {
        Err(ReserveError::InsufficientStock(shortages))
    }
}
