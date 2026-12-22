//! Mesin status reservasi dan rencana konfirmasi, pelepasan, serta pengembalian
//! (SPEC-012 Requirement 5 dan 6).

use std::collections::HashMap;

use shared_kernel::{OrderId, VariantId};

use super::movement::{Movement, MovementKind};
use super::quantity::Quantity;
use super::stock::{LowStock, Stock, StockUpdate, low_stock_between};

/// Status reservasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReservationStatus {
    /// Ditahan untuk pesanan yang belum dibayar.
    Reserved,
    /// Pesanan dibayar; stok berkurang permanen.
    Committed,
    /// Dilepas sebelum dibayar.
    Released,
    /// Dikembalikan ke stok setelah dibayar.
    Restocked,
}

impl ReservationStatus {
    /// Nilai teks di basis data.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Reserved => "reserved",
            Self::Committed => "committed",
            Self::Released => "released",
            Self::Restocked => "restocked",
        }
    }

    /// Kebalikan [`ReservationStatus::as_str`].
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "reserved" => Self::Reserved,
            "committed" => Self::Committed,
            "released" => Self::Released,
            "restocked" => Self::Restocked,
            _ => return None,
        })
    }
}

/// Satu baris reservasi (pesanan, varian, jumlah, status).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reservation {
    /// Pesanan pemilik.
    pub order_id: OrderId,
    /// Varian yang ditahan.
    pub variant_id: VariantId,
    /// Jumlah unit.
    pub quantity: Quantity,
    /// Status saat ini.
    pub status: ReservationStatus,
}

/// Operasi yang mengubah status reservasi yang sudah ada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    /// `reserved → committed`.
    Commit,
    /// `reserved → released`.
    Release,
    /// `committed → restocked`.
    Restock,
}

impl Transition {
    /// Status asal yang sah.
    #[must_use]
    pub const fn from_status(self) -> ReservationStatus {
        match self {
            Self::Commit | Self::Release => ReservationStatus::Reserved,
            Self::Restock => ReservationStatus::Committed,
        }
    }

    /// Status tujuan (juga status yang membuat operasi menjadi no-op).
    #[must_use]
    pub const fn to_status(self) -> ReservationStatus {
        match self {
            Self::Commit => ReservationStatus::Committed,
            Self::Release => ReservationStatus::Released,
            Self::Restock => ReservationStatus::Restocked,
        }
    }

    const fn kind(self) -> MovementKind {
        match self {
            Self::Commit => MovementKind::Commit,
            Self::Release => MovementKind::Release,
            Self::Restock => MovementKind::Restock,
        }
    }
}

/// Alasan operasi ditolak.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReservationError {
    /// Pesanan tidak punya reservasi.
    NoReservation,
    /// Ada reservasi yang statusnya tidak sah untuk operasi ini.
    ReservationState,
    /// Stok tidak konsisten dengan reservasi (tidak mungkin bila invarian terjaga).
    Inconsistent(VariantId),
}

/// Perubahan status satu reservasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusChange {
    /// Varian reservasi.
    pub variant_id: VariantId,
    /// Status baru.
    pub status: ReservationStatus,
}

/// Rencana konfirmasi, pelepasan, atau pengembalian; kosong berarti no-op.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TransitionPlan {
    /// Nilai akhir stok (hanya varian yang Stock-nya masih ada).
    pub stock_updates: Vec<StockUpdate>,
    /// Perubahan status reservasi.
    pub status_changes: Vec<StatusChange>,
    /// Mutasi baru (hanya untuk stok yang berubah).
    pub movements: Vec<Movement>,
    /// Peringatan stok menipis.
    pub low_stock: Vec<LowStock>,
}

impl TransitionPlan {
    /// Tidak ada yang perlu ditulis.
    #[must_use]
    pub fn is_noop(&self) -> bool {
        self.status_changes.is_empty()
    }
}

/// Rencana `commit_reservation`.
pub type CommitPlan = TransitionPlan;
/// Rencana `release_reservation`.
pub type ReleasePlan = TransitionPlan;
/// Rencana `restock`.
pub type RestockPlan = TransitionPlan;

/// Menyusun transisi untuk seluruh reservasi satu pesanan. Seluruh pesanan dievaluasi dulu; satu
/// baris bersatus tak sah menolak semuanya (tanpa penulisan sebagian).
fn plan_transition(
    op: Transition,
    stocks: &[Stock],
    existing: &[Reservation],
) -> Result<TransitionPlan, ReservationError> {
    if existing.is_empty() {
        return Err(ReservationError::NoReservation);
    }
    if existing
        .iter()
        .any(|r| r.status != op.from_status() && r.status != op.to_status())
    {
        return Err(ReservationError::ReservationState);
    }
    let by_id: HashMap<VariantId, &Stock> = stocks.iter().map(|s| (s.variant_id, s)).collect();
    let mut todo: Vec<&Reservation> = existing
        .iter()
        .filter(|r| r.status == op.from_status())
        .collect();
    todo.sort_by_key(|r| r.variant_id);
    let mut plan = TransitionPlan::default();
    for reservation in todo {
        plan.status_changes.push(StatusChange {
            variant_id: reservation.variant_id,
            status: op.to_status(),
        });
        let Some(before) = by_id.get(&reservation.variant_id) else {
            continue; // Stock sudah dihapus: hanya status yang berubah (Requirement 5.5, 6.5).
        };
        let qty = reservation.quantity.get();
        let inconsistent = || ReservationError::Inconsistent(reservation.variant_id);
        let after = match op {
            Transition::Commit => Stock {
                on_hand: before.on_hand.checked_sub(qty).ok_or_else(inconsistent)?,
                reserved: before.reserved.checked_sub(qty).ok_or_else(inconsistent)?,
                ..(*before).clone()
            },
            Transition::Release => Stock {
                reserved: before.reserved.checked_sub(qty).ok_or_else(inconsistent)?,
                ..(*before).clone()
            },
            Transition::Restock => Stock {
                on_hand: before.on_hand.checked_add(qty).ok_or_else(inconsistent)?,
                ..(*before).clone()
            },
        };
        plan.stock_updates.push(StockUpdate {
            variant_id: after.variant_id,
            on_hand: after.on_hand,
            reserved: after.reserved,
        });
        plan.movements.push(Movement {
            variant_id: after.variant_id,
            kind: op.kind(),
            delta_on_hand: i64::from(after.on_hand) - i64::from(before.on_hand),
            delta_reserved: i64::from(after.reserved) - i64::from(before.reserved),
            on_hand_after: after.on_hand,
            reserved_after: after.reserved,
            order_id: Some(reservation.order_id),
            admin_id: None,
            note: None,
        });
        plan.low_stock.extend(low_stock_between(before, &after));
    }
    Ok(plan)
}

/// Konfirmasi: `reserved → committed`, mengurangi `on_hand` dan `reserved` (Requirement 5).
///
/// # Errors
///
/// [`ReservationError::NoReservation`], [`ReservationError::ReservationState`], atau
/// [`ReservationError::Inconsistent`].
pub fn plan_commit(
    stocks: &[Stock],
    existing: &[Reservation],
) -> Result<CommitPlan, ReservationError> {
    plan_transition(Transition::Commit, stocks, existing)
}

/// Pelepasan: `reserved → released`, mengurangi `reserved` (Requirement 6.1).
///
/// # Errors
///
/// Sama dengan [`plan_commit`].
pub fn plan_release(
    stocks: &[Stock],
    existing: &[Reservation],
) -> Result<ReleasePlan, ReservationError> {
    plan_transition(Transition::Release, stocks, existing)
}

/// Pengembalian: `committed → restocked`, menambah `on_hand` (Requirement 6.2).
///
/// # Errors
///
/// Sama dengan [`plan_commit`].
pub fn plan_restock(
    stocks: &[Stock],
    existing: &[Reservation],
) -> Result<RestockPlan, ReservationError> {
    plan_transition(Transition::Restock, stocks, existing)
}
