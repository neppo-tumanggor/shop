//! Jumlah unit dan batas-batas stok (SPEC-012 Requirement 2.3, 2.4, 4.2).

use serde::Serialize;

/// Jumlah paling banyak satu baris reservasi (Requirement 4.2).
pub const MAX_RESERVE_QTY: u32 = 1_000;
/// `on_hand` paling banyak yang boleh diatur admin per varian (Requirement 2.3).
pub const MAX_ON_HAND: u32 = 1_000_000;
/// Batas stok menipis bila varian tidak mengaturnya (Requirement 9.1).
pub const DEFAULT_LOW_STOCK_THRESHOLD: u32 = 5;
/// Batas stok menipis terbesar yang boleh diatur (Requirement 2.3).
pub const MAX_LOW_STOCK_THRESHOLD: u32 = 100_000;

/// Satu kesalahan masukan dengan jalur kolom lengkap, mis. `items[2].delta`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldIssue {
    /// Jalur kolom.
    pub path: String,
    /// Kode kesalahan stabil.
    pub code: &'static str,
}

impl FieldIssue {
    /// Membuat kesalahan kolom.
    #[must_use]
    pub fn new(path: impl Into<String>, code: &'static str) -> Self {
        Self {
            path: path.into(),
            code,
        }
    }
}

/// Jumlah unit pada satu baris reservasi: bilangan bulat 1 sampai 1.000.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Quantity(u32);

impl Quantity {
    /// Membuat Quantity.
    ///
    /// # Errors
    ///
    /// `OUT_OF_RANGE` bila di luar 1 sampai 1.000.
    pub fn new(value: u32) -> Result<Self, &'static str> {
        if (1..=MAX_RESERVE_QTY).contains(&value) {
            Ok(Self(value))
        } else {
            Err("OUT_OF_RANGE")
        }
    }

    /// Nilai angkanya.
    #[must_use]
    pub fn get(self) -> u32 {
        self.0
    }
}
