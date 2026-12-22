//! Model referensi `RefInventory` untuk uji properti (SPEC-012 design, Correctness Properties).
//!
//! Sengaja ditulis sederhana dan terpisah dari `plan_*`: angka dihitung dengan penjumlahan
//! langsung dan tanpa optimasi, sehingga selisih dengan implementasi menunjukkan bug.

use std::collections::BTreeMap;

use super::quantity::{DEFAULT_LOW_STOCK_THRESHOLD, MAX_ON_HAND, MAX_RESERVE_QTY};

/// Operasi acak pada sistem; varian dan pesanan berupa indeks kecil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Penyesuaian admin: butir (varian, selisih).
    Adjust(Vec<(u8, i64)>),
    /// Reservasi: (pesanan, baris (varian, jumlah)).
    Reserve(u8, Vec<(u8, u32)>),
    /// Konfirmasi pesanan.
    Commit(u8),
    /// Pelepasan pesanan.
    Release(u8),
    /// Pengembalian pesanan.
    Restock(u8),
}

/// Hasil operasi, dibandingkan antara model dan implementasi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Berhasil (termasuk no-op).
    Ok,
    /// Kekurangan: (varian, diminta, tersedia) terurut menurut varian.
    Short(Vec<(u8, u32, u32)>),
    /// Himpunan baris berbeda.
    Mismatch,
    /// Status reservasi tidak sah.
    State,
    /// Pesanan tanpa reservasi.
    NoReservation,
    /// Stok akan lebih kecil dari yang ditahan: varian penyebab menurut urutan butir.
    Below(Vec<u8>),
    /// Masukan tidak sah.
    Invalid,
}

/// Status reservasi pada model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefStatus {
    /// Ditahan.
    Reserved,
    /// Dikonfirmasi.
    Committed,
    /// Dilepas.
    Released,
    /// Dikembalikan.
    Restocked,
}

/// Stok satu varian pada model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefStock {
    /// Unit fisik.
    pub on_hand: i64,
    /// Unit ditahan.
    pub reserved: i64,
    /// Batas khusus.
    pub threshold: Option<u32>,
}

/// Model referensi.
#[derive(Debug, Clone)]
pub struct RefInventory {
    /// Stok per varian.
    pub stocks: BTreeMap<u8, RefStock>,
    /// Reservasi per (pesanan, varian).
    pub reservations: BTreeMap<(u8, u8), (u32, RefStatus)>,
}

impl RefInventory {
    /// Model dengan `variants` varian, semuanya stok 0.
    pub fn new(variants: u8) -> Self {
        Self {
            stocks: (0..variants)
                .map(|v| {
                    (
                        v,
                        RefStock {
                            on_hand: 0,
                            reserved: 0,
                            threshold: None,
                        },
                    )
                })
                .collect(),
            reservations: BTreeMap::new(),
        }
    }

    fn available(&self, variant: u8) -> i64 {
        self.stocks
            .get(&variant)
            .map_or(0, |s| s.on_hand - s.reserved)
    }

    fn threshold(&self, variant: u8) -> i64 {
        self.stocks
            .get(&variant)
            .and_then(|s| s.threshold)
            .map_or(i64::from(DEFAULT_LOW_STOCK_THRESHOLD), i64::from)
    }

    /// Menjalankan `op`; mengembalikan hasil dan varian yang melintasi batas menipis.
    pub fn apply(&mut self, op: &Op) -> (Outcome, Vec<u8>) {
        let before: BTreeMap<u8, i64> = self
            .stocks
            .keys()
            .map(|v| (*v, self.available(*v)))
            .collect();
        let outcome = match op {
            Op::Adjust(items) => self.adjust(items),
            Op::Reserve(order, rows) => self.reserve(*order, rows),
            Op::Commit(order) => self.transition(*order, RefStatus::Reserved, RefStatus::Committed),
            Op::Release(order) => self.transition(*order, RefStatus::Reserved, RefStatus::Released),
            Op::Restock(order) => {
                self.transition(*order, RefStatus::Committed, RefStatus::Restocked)
            }
        };
        let crossed = self
            .stocks
            .keys()
            .copied()
            .filter(|v| before[v] > self.threshold(*v) && self.available(*v) <= self.threshold(*v))
            .collect();
        (outcome, crossed)
    }

    fn adjust(&mut self, items: &[(u8, i64)]) -> Outcome {
        if items.is_empty() || items.len() > 100 {
            return Outcome::Invalid;
        }
        let mut seen = Vec::new();
        let mut invalid = false;
        let mut below = Vec::new();
        for (variant, delta) in items {
            let dup = seen.contains(variant);
            seen.push(*variant);
            let range_bad = *delta == 0 || delta.unsigned_abs() > u64::from(MAX_ON_HAND);
            match self.stocks.get(variant) {
                _ if dup || range_bad => invalid = true,
                None => invalid = true,
                Some(s) => {
                    let after = s.on_hand + delta;
                    if after > i64::from(MAX_ON_HAND) {
                        invalid = true;
                    } else if after < s.reserved {
                        below.push(*variant);
                    }
                }
            }
        }
        if invalid {
            return Outcome::Invalid;
        }
        if !below.is_empty() {
            return Outcome::Below(below);
        }
        for (variant, delta) in items {
            if let Some(s) = self.stocks.get_mut(variant) {
                s.on_hand += delta;
            }
        }
        Outcome::Ok
    }

    fn reserve(&mut self, order: u8, rows: &[(u8, u32)]) -> Outcome {
        let mut merged: BTreeMap<u8, u32> = BTreeMap::new();
        for (variant, qty) in rows {
            *merged.entry(*variant).or_default() += qty;
        }
        if rows.is_empty()
            || rows.iter().any(|(_, q)| *q == 0)
            || merged.values().any(|q| *q > MAX_RESERVE_QTY)
        {
            return Outcome::Invalid;
        }
        let mine: BTreeMap<u8, (u32, RefStatus)> = self
            .reservations
            .iter()
            .filter(|((o, _), _)| *o == order)
            .map(|((_, v), value)| (*v, *value))
            .collect();
        if !mine.is_empty() {
            if mine.values().any(|(_, st)| *st != RefStatus::Reserved) {
                return Outcome::State;
            }
            let same = mine.len() == merged.len()
                && merged
                    .iter()
                    .all(|(v, q)| mine.get(v).is_some_and(|(mq, _)| mq == q));
            return if same { Outcome::Ok } else { Outcome::Mismatch };
        }
        let short: Vec<(u8, u32, u32)> = merged
            .iter()
            .filter(|(v, q)| i64::from(**q) > self.available(**v))
            .map(|(v, q)| (*v, *q, u32::try_from(self.available(*v)).unwrap_or(0)))
            .collect();
        if !short.is_empty() {
            return Outcome::Short(short);
        }
        for (variant, qty) in merged {
            if let Some(s) = self.stocks.get_mut(&variant) {
                s.reserved += i64::from(qty);
            }
            self.reservations
                .insert((order, variant), (qty, RefStatus::Reserved));
        }
        Outcome::Ok
    }

    fn transition(&mut self, order: u8, from: RefStatus, to: RefStatus) -> Outcome {
        let rows: Vec<(u8, u32, RefStatus)> = self
            .reservations
            .iter()
            .filter(|((o, _), _)| *o == order)
            .map(|((_, v), (q, st))| (*v, *q, *st))
            .collect();
        if rows.is_empty() {
            return Outcome::NoReservation;
        }
        if rows.iter().any(|(_, _, st)| *st != from && *st != to) {
            return Outcome::State;
        }
        for (variant, qty, status) in rows {
            if status != from {
                continue;
            }
            if let Some(s) = self.stocks.get_mut(&variant) {
                let qty = i64::from(qty);
                match to {
                    RefStatus::Committed => {
                        s.on_hand -= qty;
                        s.reserved -= qty;
                    }
                    RefStatus::Released => s.reserved -= qty,
                    _ => s.on_hand += qty,
                }
            }
            if let Some(entry) = self.reservations.get_mut(&(order, variant)) {
                entry.1 = to;
            }
        }
        Outcome::Ok
    }
}
