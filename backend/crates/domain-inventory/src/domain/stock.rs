//! Keadaan stok, batas stok menipis, penyesuaian admin, dan pembuangan stok varian
//! (SPEC-012 Requirement 2, 7, 9, 10).

use std::collections::{HashMap, HashSet};

use shared_kernel::{AdminUserId, Timestamp, VariantId};

use super::movement::{Movement, MovementKind};
use super::quantity::{
    DEFAULT_LOW_STOCK_THRESHOLD, FieldIssue, MAX_LOW_STOCK_THRESHOLD, MAX_ON_HAND,
};

/// Batas butir pada satu permintaan penyesuaian.
pub const MAX_ADJUST_ITEMS: usize = 100;
/// Panjang catatan paling banyak (titik kode).
pub const NOTE_MAX_CHARS: usize = 200;

/// Stok satu varian.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stock {
    /// Varian pemilik stok.
    pub variant_id: VariantId,
    /// Unit fisik yang dimiliki.
    pub on_hand: u32,
    /// Unit yang ditahan pesanan yang belum dibayar.
    pub reserved: u32,
    /// Batas stok menipis khusus; kosong berarti bawaan.
    pub low_stock_threshold: Option<u32>,
}

impl Stock {
    /// Stok tersedia: `on_hand - reserved` (0 bila data rusak, invarian menjaga `reserved ≤ on_hand`).
    #[must_use]
    pub fn available(&self) -> u32 {
        self.on_hand.saturating_sub(self.reserved)
    }

    /// Batas efektif: nilai khusus atau bawaan (Requirement 9.1).
    #[must_use]
    pub fn effective_threshold(&self) -> u32 {
        self.low_stock_threshold
            .unwrap_or(DEFAULT_LOW_STOCK_THRESHOLD)
    }

    /// Benar bila tersedia pada atau di bawah batas efektif.
    #[must_use]
    pub fn is_low(&self) -> bool {
        self.available() <= self.effective_threshold()
    }
}

/// Stok beserta waktu catat, untuk dibaca admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockRecord {
    /// Keadaan stok.
    pub stock: Stock,
    /// Saat stok dibuat.
    pub created_at: Timestamp,
    /// Saat stok terakhir berubah.
    pub updated_at: Timestamp,
}

/// Nilai akhir stok yang harus ditulis (baris sudah terkunci).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockUpdate {
    /// Varian yang diubah.
    pub variant_id: VariantId,
    /// `on_hand` baru.
    pub on_hand: u32,
    /// `reserved` baru.
    pub reserved: u32,
}

/// Peringatan stok menipis yang harus ditulis sebagai event (Requirement 9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LowStock {
    /// Varian yang menipis.
    pub variant_id: VariantId,
    /// Stok tersedia sesudah operasi.
    pub available: u32,
    /// Batas yang dilintasi.
    pub threshold: u32,
}

/// Benar bila tersedia turun dari di atas batas ke pada atau di bawah batas (Requirement 9.2).
#[must_use]
pub fn crossed_low(before_available: u32, after_available: u32, threshold: u32) -> bool {
    before_available > threshold && after_available <= threshold
}

/// Menyusun `LowStock` bila batas dilintasi antara `before` dan `after`.
#[must_use]
pub fn low_stock_between(before: &Stock, after: &Stock) -> Option<LowStock> {
    let threshold = after.effective_threshold();
    crossed_low(before.available(), after.available(), threshold).then_some(LowStock {
        variant_id: after.variant_id,
        available: after.available(),
        threshold,
    })
}

/// Id varian unik dan terurut naik: urutan kunci baris di semua jalur (Requirement 4.4, 14.4).
#[must_use]
pub fn lock_order(ids: &[VariantId]) -> Vec<VariantId> {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Memeriksa batas stok menipis yang diatur admin (Requirement 2.3).
///
/// # Errors
///
/// `OUT_OF_RANGE` bila lebih dari 100.000.
pub fn validate_threshold(threshold: Option<u32>) -> Result<Option<u32>, &'static str> {
    match threshold {
        Some(value) if value > MAX_LOW_STOCK_THRESHOLD => Err("OUT_OF_RANGE"),
        other => Ok(other),
    }
}

/// Satu butir penyesuaian masukan admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdjustItem {
    /// Varian yang disesuaikan.
    pub variant_id: VariantId,
    /// Selisih `on_hand` (bukan nol).
    pub delta: i64,
    /// Catatan opsional.
    pub note: Option<String>,
}

/// Perubahan `on_hand` satu butir, untuk event `StokDiubah`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdjustedItem {
    /// Varian yang berubah.
    pub variant_id: VariantId,
    /// Selisih.
    pub delta: i64,
    /// `on_hand` sebelum.
    pub on_hand_before: u32,
    /// `on_hand` sesudah.
    pub on_hand_after: u32,
}

/// Rencana penyesuaian yang sudah lolos semua pemeriksaan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdjustPlan {
    /// Nilai akhir stok per butir.
    pub updates: Vec<StockUpdate>,
    /// Satu mutasi `adjust` per butir.
    pub movements: Vec<Movement>,
    /// Perubahan per butir untuk event.
    pub adjusted: Vec<AdjustedItem>,
    /// Peringatan stok menipis.
    pub low_stock: Vec<LowStock>,
}

/// Alasan penyesuaian ditolak.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdjustError {
    /// Kesalahan kolom (semuanya dikumpulkan); tidak ada yang diterapkan.
    Invalid(Vec<FieldIssue>),
    /// `on_hand + delta` lebih kecil dari `reserved`; berisi varian penyebab.
    BelowReserved(Vec<VariantId>),
}

/// Merapikan catatan: pangkas spasi tepi, kosong menjadi `None`.
fn normalize_note(note: Option<&str>) -> Result<Option<String>, &'static str> {
    let Some(text) = note.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    if text.chars().any(char::is_control) {
        return Err("INVALID");
    }
    if text.chars().count() > NOTE_MAX_CHARS {
        return Err("TOO_LONG");
    }
    Ok(Some(text.to_owned()))
}

/// Menyusun penyesuaian atomik: semua butir diperiksa dulu, lalu semuanya diterapkan atau tidak
/// ada (Requirement 7).
///
/// # Errors
///
/// [`AdjustError::Invalid`] untuk kesalahan kolom (indeks butir pada jalur `items[i]...`),
/// [`AdjustError::BelowReserved`] bila stok akan lebih kecil dari yang ditahan.
pub fn plan_adjust(
    stocks: &[Stock],
    items: &[AdjustItem],
    admin: AdminUserId,
) -> Result<AdjustPlan, AdjustError> {
    if items.is_empty() {
        return Err(AdjustError::Invalid(vec![FieldIssue::new(
            "items", "REQUIRED",
        )]));
    }
    if items.len() > MAX_ADJUST_ITEMS {
        return Err(AdjustError::Invalid(vec![FieldIssue::new(
            "items", "TOO_MANY",
        )]));
    }
    let by_id: HashMap<VariantId, &Stock> = stocks.iter().map(|s| (s.variant_id, s)).collect();
    let mut seen = HashSet::new();
    let mut issues = Vec::new();
    let mut below = Vec::new();
    let mut plan = AdjustPlan {
        updates: Vec::new(),
        movements: Vec::new(),
        adjusted: Vec::new(),
        low_stock: Vec::new(),
    };
    for (index, item) in items.iter().enumerate() {
        let path = |field: &str| format!("items[{index}].{field}");
        let delta_ok = item.delta != 0 && item.delta.unsigned_abs() <= u64::from(MAX_ON_HAND);
        if !delta_ok {
            let code = if item.delta == 0 {
                "INVALID"
            } else {
                "OUT_OF_RANGE"
            };
            issues.push(FieldIssue::new(path("delta"), code));
        }
        let note = normalize_note(item.note.as_deref()).unwrap_or_else(|code| {
            issues.push(FieldIssue::new(path("note"), code));
            None
        });
        if !seen.insert(item.variant_id) {
            issues.push(FieldIssue::new(path("variant_id"), "DUPLICATE"));
            continue;
        }
        let Some(stock) = by_id.get(&item.variant_id) else {
            issues.push(FieldIssue::new(path("variant_id"), "NOT_FOUND"));
            continue;
        };
        if !delta_ok {
            continue;
        }
        match u32::try_from(i64::from(stock.on_hand) + item.delta) {
            Ok(after) if after > MAX_ON_HAND => {
                issues.push(FieldIssue::new(path("delta"), "OUT_OF_RANGE"));
            }
            Ok(after) if after >= stock.reserved => {
                let next = Stock {
                    on_hand: after,
                    ..(*stock).clone()
                };
                plan.updates.push(StockUpdate {
                    variant_id: item.variant_id,
                    on_hand: after,
                    reserved: stock.reserved,
                });
                plan.movements.push(Movement {
                    variant_id: item.variant_id,
                    kind: MovementKind::Adjust,
                    delta_on_hand: item.delta,
                    delta_reserved: 0,
                    on_hand_after: after,
                    reserved_after: stock.reserved,
                    order_id: None,
                    admin_id: Some(admin),
                    note,
                });
                plan.adjusted.push(AdjustedItem {
                    variant_id: item.variant_id,
                    delta: item.delta,
                    on_hand_before: stock.on_hand,
                    on_hand_after: after,
                });
                plan.low_stock.extend(low_stock_between(stock, &next));
            }
            // Negatif atau lebih kecil dari yang ditahan.
            _ => below.push(item.variant_id),
        }
    }
    if !issues.is_empty() {
        return Err(AdjustError::Invalid(issues));
    }
    if !below.is_empty() {
        return Err(AdjustError::BelowReserved(below));
    }
    Ok(plan)
}

/// Rencana pembuangan stok saat varian dihapus (Requirement 10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovePlan {
    /// Stok yang dihapus.
    pub deletes: Vec<VariantId>,
    /// Mutasi `removed` per stok yang dihapus.
    pub movements: Vec<Movement>,
}

/// Menyusun pembuangan stok. `reserved_variants` adalah varian yang punya reservasi `reserved`.
///
/// # Errors
///
/// Daftar varian yang masih ditahan (terurut naik) bila ada.
pub fn plan_remove(
    stocks: &[Stock],
    ids: &[VariantId],
    reserved_variants: &[VariantId],
) -> Result<RemovePlan, Vec<VariantId>> {
    let busy: HashSet<VariantId> = reserved_variants.iter().copied().collect();
    let order = lock_order(ids);
    let in_use: Vec<VariantId> = order
        .iter()
        .copied()
        .filter(|id| busy.contains(id))
        .collect();
    if !in_use.is_empty() {
        return Err(in_use);
    }
    let by_id: HashMap<VariantId, &Stock> = stocks.iter().map(|s| (s.variant_id, s)).collect();
    let mut plan = RemovePlan {
        deletes: Vec::new(),
        movements: Vec::new(),
    };
    for id in order {
        let Some(stock) = by_id.get(&id) else {
            continue;
        };
        plan.deletes.push(id);
        plan.movements.push(Movement {
            variant_id: id,
            kind: MovementKind::Removed,
            delta_on_hand: -i64::from(stock.on_hand),
            delta_reserved: -i64::from(stock.reserved),
            on_hand_after: 0,
            reserved_after: 0,
            order_id: None,
            admin_id: None,
            note: None,
        });
    }
    Ok(plan)
}
