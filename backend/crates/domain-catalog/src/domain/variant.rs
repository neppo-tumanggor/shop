//! Varian: pilihan, label, SKU, validasi daftar varian, dan harga ringkasan (SPEC-011 R4, R5).
//!
//! Semua fungsi murni. [`validate_variants`] mengumpulkan **semua** kesalahan dengan jalur kolom
//! (`variants[2].price`) agar layar admin bisa menandai banyak sel sekaligus.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use shared_kernel::{Rupiah, Timestamp, ValidationError, VariantId};
use unicode_normalization::UnicodeNormalization;

use super::product::PathError;

/// Jumlah varian maksimum per produk.
pub const MAX_VARIANTS: usize = 100;
/// Jumlah pilihan (sumbu) maksimum per varian.
pub const MAX_OPTIONS: usize = 3;
/// Panjang maksimum nama pilihan (titik kode).
pub const OPTION_NAME_MAX: usize = 30;
/// Panjang maksimum nilai pilihan (titik kode).
pub const OPTION_VALUE_MAX: usize = 40;
/// Berat maksimum varian (gram).
pub const WEIGHT_MAX: u32 = 100_000;
/// Panjang dasar SKU otomatis (dipotong dari slug).
const SKU_BASE_MAX: usize = 28;
/// Label varian tanpa pilihan.
pub const STANDARD_LABEL: &str = "Standar";

/// Satu pilihan: nama sumbu dan nilainya.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OptionPair {
    /// Nama pilihan, mis. `Ukuran`.
    pub name: String,
    /// Nilai pilihan, mis. `M`.
    pub value: String,
}

/// Pilihan sebuah varian menurut urutan sumbu (urutan sumbu varian pertama).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Options(pub Vec<OptionPair>);

impl Options {
    /// Dari pasangan `(nama, nilai)` apa adanya.
    #[must_use]
    pub fn from_pairs<N: Into<String>, V: Into<String>>(
        pairs: impl IntoIterator<Item = (N, V)>,
    ) -> Self {
        Self(
            pairs
                .into_iter()
                .map(|(name, value)| OptionPair {
                    name: name.into(),
                    value: value.into(),
                })
                .collect(),
        )
    }

    /// Pasangan menurut urutan.
    #[must_use]
    pub fn pairs(&self) -> &[OptionPair] {
        &self.0
    }

    /// Tidak ada pilihan.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Himpunan nama pilihan dalam bentuk kanonik (NFC, huruf kecil), terurut.
    #[must_use]
    pub fn canonical_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.0.iter().map(|p| canon(&p.name)).collect();
        names.sort();
        names
    }

    /// Kunci kanonik kombinasi: pasangan terurut menurut nama, huruf kecil, dipisah baris baru.
    /// Dua varian satu produk tidak boleh punya kunci sama.
    #[must_use]
    pub fn key(&self) -> String {
        let mut pairs: Vec<(String, String)> = self
            .0
            .iter()
            .map(|p| (canon(&p.name), canon(&p.value)))
            .collect();
        pairs.sort();
        pairs
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Label tampilan: nilai berurutan dipisah ` / `, atau `Standar` bila tanpa pilihan.
    #[must_use]
    pub fn label(&self) -> String {
        variant_label(self)
    }
}

/// Bentuk kanonik untuk perbandingan: NFC lalu huruf kecil.
fn canon(text: &str) -> String {
    text.nfc().collect::<String>().to_lowercase()
}

/// Label varian (Requirement 4.9).
#[must_use]
pub fn variant_label(options: &Options) -> String {
    if options.is_empty() {
        return STANDARD_LABEL.to_owned();
    }
    options
        .0
        .iter()
        .map(|p| p.value.as_str())
        .collect::<Vec<_>>()
        .join(" / ")
}

/// Varian tersimpan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    /// Id varian (juga kunci stok).
    pub id: VariantId,
    /// SKU unik, huruf besar.
    pub sku: String,
    /// Pilihan.
    pub options: Options,
    /// Label turunan.
    pub label: String,
    /// Harga.
    pub price: Rupiah,
    /// Berat (gram).
    pub weight_gram: u32,
    /// Dapat dibeli.
    pub active: bool,
    /// Urutan tampil `0..n`.
    pub position: i32,
    /// Waktu dibuat.
    pub created_at: Timestamp,
    /// Waktu terakhir diubah.
    pub updated_at: Timestamp,
}

impl Variant {
    /// Sama dalam semua kolom bermakna (tanpa stempel waktu).
    #[must_use]
    pub fn same_content(&self, other: &Self) -> bool {
        self.id == other.id
            && self.sku == other.sku
            && self.options == other.options
            && self.label == other.label
            && self.price == other.price
            && self.weight_gram == other.weight_gram
            && self.active == other.active
            && self.position == other.position
    }
}

/// Masukan satu varian dari permintaan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantInput {
    /// Id varian lama yang dipertahankan; `None` untuk varian baru.
    pub id: Option<VariantId>,
    /// SKU eksplisit; `None` atau kosong berarti pertahankan (lama) atau buat otomatis (baru).
    pub sku: Option<String>,
    /// Pilihan.
    pub options: Options,
    /// Harga (harus lebih dari 0).
    pub price: Rupiah,
    /// Berat (gram).
    pub weight_gram: u32,
    /// Dapat dibeli.
    pub active: bool,
}

/// Memangkas, memeriksa pola, dan mengubah SKU ke huruf besar (Requirement 4.6): `^[A-Z0-9][A-Z0-9._-]{0,39}$`.
///
/// # Errors
///
/// [`ValidationError`] pada kolom `sku` dengan kode `INVALID_FORMAT`.
pub fn normalize_sku(raw: &str) -> Result<String, ValidationError> {
    let sku = raw.trim().to_ascii_uppercase();
    let mut bytes = sku.bytes();
    let ok = sku.len() <= 40
        && bytes
            .next()
            .is_some_and(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && bytes.all(|b| {
            b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        });
    if ok {
        Ok(sku)
    } else {
        Err(ValidationError::new(
            "VALIDATION_FAILED",
            vec![shared_kernel::FieldError {
                field: "sku",
                code: "INVALID_FORMAT",
            }],
        ))
    }
}

/// SKU otomatis (Requirement 4.7): slug huruf besar dipotong 28 karakter, diikuti `-1`, `-2`, …
/// sampai tidak ada di `taken`. Deterministik untuk masukan yang sama.
#[must_use]
#[allow(clippy::implicit_hasher)] // Himpunan kecil hasil kueri `LIKE`; API sederhana lebih berharga.
pub fn generate_sku(product_slug: &str, taken: &HashSet<String>) -> String {
    let upper = product_slug.to_ascii_uppercase();
    let head: String = upper.chars().take(SKU_BASE_MAX).collect();
    let base = head.trim_end_matches('-');
    let base = if base.is_empty() { "SKU" } else { base };
    (1_u32..=u32::MAX)
        .map(|n| format!("{base}-{n}"))
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| base.to_owned())
}

/// Harga terendah dan tertinggi di antara varian aktif; `(None, None)` bila tidak ada
/// (Requirement 5.1).
#[must_use]
pub fn price_range(variants: &[Variant]) -> (Option<Rupiah>, Option<Rupiah>) {
    let mut active = variants.iter().filter(|v| v.active).map(|v| v.price);
    let Some(first) = active.next() else {
        return (None, None);
    };
    let (min, max) = active.fold((first, first), |(min, max), price| {
        (min.min(price), max.max(price))
    });
    (Some(min), Some(max))
}

fn path(index: usize, field: &str) -> String {
    format!("variants[{index}].{field}")
}

fn has_control(text: &str) -> bool {
    text.chars().any(char::is_control)
}

/// Menormalkan satu pilihan; mengembalikan pasangan atau kode kesalahan.
fn normalize_pair(pair: &OptionPair) -> Result<OptionPair, &'static str> {
    let name: String = pair.name.trim().nfc().collect();
    let value: String = pair.value.trim().nfc().collect();
    let name_len = name.chars().count();
    let value_len = value.chars().count();
    if name_len == 0 || name_len > OPTION_NAME_MAX || has_control(&name) {
        return Err("INVALID_NAME");
    }
    if value_len == 0 || value_len > OPTION_VALUE_MAX || has_control(&value) {
        return Err("INVALID_VALUE");
    }
    Ok(OptionPair { name, value })
}

/// Menormalkan satu varian dan memeriksa aturan lokalnya (pilihan, harga, berat, SKU).
fn normalize_one(index: usize, input: &VariantInput, errors: &mut Vec<PathError>) -> VariantInput {
    let mut pairs = Vec::with_capacity(input.options.0.len());
    if input.options.0.len() > MAX_OPTIONS {
        errors.push(PathError::new(path(index, "options"), "TOO_MANY"));
    }
    for pair in &input.options.0 {
        match normalize_pair(pair) {
            Ok(pair) => pairs.push(pair),
            Err(code) => errors.push(PathError::new(path(index, "options"), code)),
        }
    }
    let mut seen = HashSet::new();
    if !pairs.iter().all(|p| seen.insert(canon(&p.name))) {
        errors.push(PathError::new(path(index, "options"), "DUPLICATE_NAME"));
    }
    if input.price.value() <= 0 {
        errors.push(PathError::new(path(index, "price"), "INVALID"));
    }
    if input.weight_gram == 0 || input.weight_gram > WEIGHT_MAX {
        errors.push(PathError::new(path(index, "weight_gram"), "OUT_OF_RANGE"));
    }
    let raw_sku = input
        .sku
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let sku = raw_sku.and_then(|raw| {
        normalize_sku(raw)
            .map_err(|_| errors.push(PathError::new(path(index, "sku"), "INVALID_FORMAT")))
            .ok()
    });
    VariantInput {
        id: input.id,
        sku,
        options: Options(pairs),
        price: input.price,
        weight_gram: input.weight_gram,
        active: input.active,
    }
}

/// Memastikan himpunan nama pilihan sama di semua varian dan menyusun pilihan menurut urutan
/// sumbu varian pertama, memakai ejaan nama varian pertama.
fn align_options(normalized: &mut [VariantInput], errors: &mut Vec<PathError>) {
    let first: Vec<OptionPair> = normalized[0].options.0.clone();
    let mut first_sorted: Vec<String> = first.iter().map(|p| canon(&p.name)).collect();
    first_sorted.sort();
    for (index, input) in normalized.iter_mut().enumerate() {
        if input.options.canonical_names() != first_sorted {
            if index > 0 {
                errors.push(PathError::new(path(index, "options"), "MISMATCH"));
            }
            continue;
        }
        input.options = Options(
            first
                .iter()
                .filter_map(|axis| {
                    input
                        .options
                        .0
                        .iter()
                        .find(|p| canon(&p.name) == canon(&axis.name))
                        .map(|p| OptionPair {
                            name: axis.name.clone(),
                            value: p.value.clone(),
                        })
                })
                .collect(),
        );
    }
}

/// Keunikan kombinasi, SKU, dan id di dalam permintaan.
fn check_uniqueness(normalized: &[VariantInput], errors: &mut Vec<PathError>) {
    let mut combos = HashSet::new();
    let mut skus = HashSet::new();
    let mut ids = HashSet::new();
    for (index, input) in normalized.iter().enumerate() {
        if !combos.insert(input.options.key()) {
            errors.push(PathError::new(
                path(index, "options"),
                "DUPLICATE_COMBINATION",
            ));
        }
        if let Some(sku) = &input.sku
            && !skus.insert(sku.clone())
        {
            errors.push(PathError::new(path(index, "sku"), "DUPLICATE"));
        }
        if let Some(id) = input.id
            && !ids.insert(id)
        {
            errors.push(PathError::new(path(index, "id"), "DUPLICATE"));
        }
    }
}

/// Memeriksa seluruh daftar varian dan mengembalikan salinan yang dinormalisasi: nama dan nilai
/// pilihan dipangkas dan NFC, pilihan disusun menurut urutan sumbu varian pertama (ejaan nama
/// varian pertama dipakai bersama), SKU huruf besar (kosong menjadi `None`).
///
/// Aturan (Requirement 4.1 sampai 4.6): 1 sampai 100 varian; 0 sampai 3 pilihan per varian dengan
/// nama unik tanpa membedakan huruf besar-kecil; himpunan nama sama di semua varian; kombinasi
/// unik; harga lebih dari 0; berat 1 sampai 100.000; SKU berpola dan tidak ganda di dalam
/// permintaan; `id` tidak ganda.
///
/// # Errors
///
/// Semua [`PathError`] yang ditemukan, dengan jalur `variants` atau `variants[i].kolom`.
pub fn validate_variants(inputs: &[VariantInput]) -> Result<Vec<VariantInput>, Vec<PathError>> {
    if inputs.is_empty() {
        return Err(vec![PathError::new("variants", "REQUIRED")]);
    }
    let mut errors = Vec::new();
    if inputs.len() > MAX_VARIANTS {
        errors.push(PathError::new("variants", "TOO_MANY"));
    }
    let mut normalized: Vec<VariantInput> = inputs
        .iter()
        .enumerate()
        .map(|(index, input)| normalize_one(index, input, &mut errors))
        .collect();
    align_options(&mut normalized, &mut errors);
    check_uniqueness(&normalized, &mut errors);
    if errors.is_empty() {
        Ok(normalized)
    } else {
        Err(errors)
    }
}
