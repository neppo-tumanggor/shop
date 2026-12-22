//! Produk: kolom, normalisasi nama dan deskripsi, masukan pembuatan dan perubahan (SPEC-011 R2).

use shared_kernel::{CategoryId, FieldError, ProductId, Rupiah, Timestamp, ValidationError};
use unicode_normalization::UnicodeNormalization;

use super::image::{ImageRef, ProductImage};
use super::variant::{Variant, VariantInput};

/// Panjang maksimum nama produk (titik kode).
pub const NAME_MAX: usize = 120;
/// Panjang maksimum deskripsi produk (titik kode).
pub const DESCRIPTION_MAX: usize = 5000;

/// Kode error validasi keseluruhan; sama dengan kode umum API.
const VALIDATION_CODE: &str = "VALIDATION_FAILED";

/// Kesalahan pada satu kolom dengan jalur lengkap, mis. `variants[2].price`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathError {
    /// Jalur kolom.
    pub path: String,
    /// Kode kesalahan stabil, mis. `INVALID`.
    pub code: &'static str,
}

impl PathError {
    /// Membuat kesalahan kolom.
    #[must_use]
    pub fn new(path: impl Into<String>, code: &'static str) -> Self {
        Self {
            path: path.into(),
            code,
        }
    }
}

impl From<FieldError> for PathError {
    fn from(error: FieldError) -> Self {
        Self::new(error.field, error.code)
    }
}

/// Alasan sebuah rencana produk ditolak.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProductError {
    /// Kolom tidak sah (semua kesalahan dikumpulkan).
    #[error("masukan produk tidak sah")]
    Invalid(Vec<PathError>),
    /// Slug eksplisit sudah dipakai produk lain.
    #[error("slug produk sudah dipakai")]
    SlugTaken,
    /// SKU sudah dipakai varian produk lain; berisi SKU yang bentrok.
    #[error("SKU sudah dipakai")]
    SkuTaken(Vec<String>),
    /// Produk tidak ada.
    #[error("produk tidak ditemukan")]
    NotFound,
}

/// Satu produk beserta varian dan gambarnya (agregat).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Product {
    /// Id (UUID v7).
    pub id: ProductId,
    /// Kategori.
    pub category_id: CategoryId,
    /// Nama (NFC, 1–120 titik kode).
    pub name: String,
    /// Slug unik di antara produk.
    pub slug: String,
    /// Deskripsi teks polos (≤ 5000 titik kode).
    pub description: Option<String>,
    /// Tampil di toko (bila punya varian aktif dan kategori aktif).
    pub active: bool,
    /// Harga terendah varian aktif (turunan).
    pub price_min: Option<Rupiah>,
    /// Harga tertinggi varian aktif (turunan).
    pub price_max: Option<Rupiah>,
    /// Varian terurut menurut `position`.
    pub variants: Vec<Variant>,
    /// Gambar terurut menurut `position`.
    pub images: Vec<ProductImage>,
    /// Waktu dibuat.
    pub created_at: Timestamp,
    /// Waktu terakhir diubah.
    pub updated_at: Timestamp,
}

impl Product {
    /// Sama dalam semua kolom bermakna, termasuk varian dan gambar, tanpa stempel waktu.
    #[must_use]
    pub fn same_content(&self, other: &Self) -> bool {
        self.id == other.id
            && self.category_id == other.category_id
            && self.name == other.name
            && self.slug == other.slug
            && self.description == other.description
            && self.active == other.active
            && self.price_min == other.price_min
            && self.price_max == other.price_max
            && self.images == other.images
            && self.variants.len() == other.variants.len()
            && self
                .variants
                .iter()
                .zip(&other.variants)
                .all(|(a, b)| a.same_content(b))
    }
}

/// Masukan pembuatan produk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewProduct {
    /// Nama.
    pub name: String,
    /// Kategori.
    pub category_id: CategoryId,
    /// Slug eksplisit; `None` membuat slug dari nama.
    pub slug: Option<String>,
    /// Deskripsi; kosong dianggap tidak ada.
    pub description: Option<String>,
    /// Status aktif awal.
    pub active: bool,
    /// Varian (minimal satu).
    pub variants: Vec<VariantInput>,
    /// Gambar terurut.
    pub images: Vec<ImageRef>,
}

/// Perubahan sebagian; `None` berarti bagian itu tidak disentuh.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProductPatch {
    /// Nama baru.
    pub name: Option<String>,
    /// Kategori baru.
    pub category_id: Option<CategoryId>,
    /// Slug baru.
    pub slug: Option<String>,
    /// Deskripsi baru; `Some(None)` mengosongkan.
    pub description: Option<Option<String>>,
    /// Status aktif baru.
    pub active: Option<bool>,
    /// Daftar varian lengkap (menggantikan seluruhnya).
    pub variants: Option<Vec<VariantInput>>,
    /// Daftar gambar lengkap (menggantikan seluruhnya).
    pub images: Option<Vec<ImageRef>>,
}

fn single(field: &'static str, code: &'static str) -> ValidationError {
    ValidationError::new(VALIDATION_CODE, vec![FieldError { field, code }])
}

/// Memangkas, menormalkan NFC, dan memeriksa nama: 1–120 titik kode tanpa karakter kontrol.
///
/// # Errors
///
/// [`ValidationError`] pada kolom `name` dengan kode `REQUIRED`, `TOO_LONG`, atau `INVALID_CHARS`.
pub fn normalize_product_name(raw: &str) -> Result<String, ValidationError> {
    let name: String = raw.trim().nfc().collect();
    let code = if name.is_empty() {
        "REQUIRED"
    } else if name.chars().count() > NAME_MAX {
        "TOO_LONG"
    } else if name.chars().any(char::is_control) {
        "INVALID_CHARS"
    } else {
        return Ok(name);
    };
    Err(single("name", code))
}

/// Memangkas, menormalkan NFC, dan memeriksa deskripsi: paling banyak 5.000 titik kode, karakter
/// kontrol selain baris baru ditolak. Hasil boleh kosong (pemanggil menganggapnya tidak ada).
///
/// # Errors
///
/// [`ValidationError`] pada kolom `description` dengan kode `TOO_LONG` atau `INVALID_CHARS`.
pub fn normalize_product_description(raw: &str) -> Result<String, ValidationError> {
    let text: String = raw.trim().nfc().collect();
    let code = if text.chars().count() > DESCRIPTION_MAX {
        "TOO_LONG"
    } else if text.chars().any(|c| c.is_control() && c != '\n') {
        "INVALID_CHARS"
    } else {
        return Ok(text);
    };
    Err(single("description", code))
}

/// Deskripsi ternormalisasi; teks kosong menjadi `None`.
pub(crate) fn description_value(raw: &str) -> Result<Option<String>, ValidationError> {
    normalize_product_description(raw).map(|text| (!text.is_empty()).then_some(text))
}

/// Mengubah hasil validasi kolom tunggal menjadi daftar [`PathError`].
pub(crate) fn into_paths(error: ValidationError) -> Vec<PathError> {
    error.fields.into_iter().map(PathError::from).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn name_rules() {
        assert_eq!(
            normalize_product_name("  Kaos Polos  ").unwrap(),
            "Kaos Polos"
        );
        assert_eq!(normalize_product_name("e\u{301}").unwrap(), "\u{e9}");
        for (raw, code) in [
            ("", "REQUIRED"),
            ("   ", "REQUIRED"),
            ("a\u{0}b", "INVALID_CHARS"),
            ("a\nb", "INVALID_CHARS"),
        ] {
            let error = normalize_product_name(raw).unwrap_err();
            assert_eq!(
                (error.fields[0].field, error.fields[0].code),
                ("name", code)
            );
        }
        assert!(normalize_product_name(&"a".repeat(120)).is_ok());
        assert_eq!(
            normalize_product_name(&"a".repeat(121)).unwrap_err().fields[0].code,
            "TOO_LONG"
        );
    }

    #[test]
    fn description_rules() {
        assert_eq!(
            normalize_product_description(" baris\nkedua ").unwrap(),
            "baris\nkedua"
        );
        assert_eq!(description_value("   ").unwrap(), None);
        assert_eq!(
            normalize_product_description("a\u{7}b").unwrap_err().fields[0].code,
            "INVALID_CHARS"
        );
        assert!(normalize_product_description(&"a".repeat(5000)).is_ok());
        assert_eq!(
            normalize_product_description(&"a".repeat(5001))
                .unwrap_err()
                .fields[0],
            FieldError {
                field: "description",
                code: "TOO_LONG"
            }
        );
        assert_eq!(
            into_paths(single("name", "REQUIRED")),
            vec![PathError::new("name", "REQUIRED")]
        );
    }

    proptest! {
        #[test]
        fn normalized_names_are_idempotent(raw in "\\PC{0,150}") {
            if let Ok(name) = normalize_product_name(&raw) {
                prop_assert!(!name.is_empty() && name.chars().count() <= NAME_MAX);
                prop_assert_eq!(normalize_product_name(&name).unwrap(), name);
            }
        }
    }
}
