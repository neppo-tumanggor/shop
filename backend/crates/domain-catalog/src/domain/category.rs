//! Model Category dan validasi masukan (SPEC-010 Requirement 2).

use shared_kernel::{CategoryId, FieldError, Timestamp, ValidationError};
use unicode_normalization::UnicodeNormalization;

use super::slug::validate_slug;

/// Panjang maksimum nama (titik kode).
pub const NAME_MAX: usize = 80;
/// Panjang maksimum deskripsi (titik kode).
pub const DESCRIPTION_MAX: usize = 500;
/// Jumlah maksimum seluruh kategori.
pub const MAX_CATEGORIES: usize = 500;

/// Kode error validasi keseluruhan; sama dengan kode umum API.
const VALIDATION_CODE: &str = "VALIDATION_FAILED";

/// Satu kategori produk (kategori utama atau subkategori).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    /// Id (UUID v7).
    pub id: CategoryId,
    /// Induk; `None` untuk kategori utama.
    pub parent_id: Option<CategoryId>,
    /// Nama tampilan (NFC, 1–80 titik kode).
    pub name: String,
    /// Slug unik di seluruh toko.
    pub slug: String,
    /// Deskripsi opsional (≤ 500 titik kode).
    pub description: Option<String>,
    /// Urutan di antara saudara, mulai 0.
    pub position: i32,
    /// Tampil di toko.
    pub active: bool,
    /// Waktu dibuat.
    pub created_at: Timestamp,
    /// Waktu terakhir diubah.
    pub updated_at: Timestamp,
}

/// Masukan pembuatan kategori. Panggil [`NewCategory::validated`] sebelum direncanakan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCategory {
    /// Nama.
    pub name: String,
    /// Slug eksplisit; `None` membuat slug dari nama.
    pub slug: Option<String>,
    /// Deskripsi; kosong dianggap tidak ada.
    pub description: Option<String>,
    /// Induk, bila subkategori.
    pub parent_id: Option<CategoryId>,
    /// Status aktif awal.
    pub active: bool,
}

/// Perubahan sebagian; `None` berarti kolom tidak disentuh.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CategoryPatch {
    /// Nama baru.
    pub name: Option<String>,
    /// Slug baru.
    pub slug: Option<String>,
    /// Deskripsi baru; `Some(None)` mengosongkan.
    pub description: Option<Option<String>>,
    /// Induk baru; `Some(None)` menjadikan kategori utama.
    pub parent_id: Option<Option<CategoryId>>,
    /// Status aktif baru.
    pub active: Option<bool>,
}

fn field_error(field: &'static str, code: &'static str) -> FieldError {
    FieldError { field, code }
}

fn name_error(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        Some("REQUIRED")
    } else if name.chars().count() > NAME_MAX {
        Some("TOO_LONG")
    } else if name.chars().any(char::is_control) {
        Some("INVALID_CHARS")
    } else {
        None
    }
}

/// Memangkas, menormalkan NFC, dan memeriksa nama: 1–80 titik kode tanpa karakter kontrol.
///
/// # Errors
///
/// [`ValidationError`] pada kolom `name` dengan kode `REQUIRED`, `TOO_LONG`, atau `INVALID_CHARS`.
pub fn normalize_name(raw: &str) -> Result<String, ValidationError> {
    let name: String = raw.trim().nfc().collect();
    match name_error(&name) {
        None => Ok(name),
        Some(code) => Err(ValidationError::new(
            VALIDATION_CODE,
            vec![field_error("name", code)],
        )),
    }
}

/// Memangkas, menormalkan NFC, dan memeriksa deskripsi: paling banyak 500 titik kode, karakter
/// kontrol selain baris baru ditolak. Hasil boleh kosong (pemanggil menganggapnya tidak ada).
///
/// # Errors
///
/// [`ValidationError`] pada kolom `description` dengan kode `TOO_LONG` atau `INVALID_CHARS`.
pub fn normalize_description(raw: &str) -> Result<String, ValidationError> {
    let text: String = raw.trim().nfc().collect();
    let code = if text.chars().count() > DESCRIPTION_MAX {
        "TOO_LONG"
    } else if text.chars().any(|c| c.is_control() && c != '\n') {
        "INVALID_CHARS"
    } else {
        return Ok(text);
    };
    Err(ValidationError::new(
        VALIDATION_CODE,
        vec![field_error("description", code)],
    ))
}

/// Menggabungkan hasil pemeriksaan per kolom menjadi satu `ValidationError` bila ada yang gagal.
fn collect(errors: Vec<ValidationError>) -> Result<(), ValidationError> {
    if errors.is_empty() {
        return Ok(());
    }
    Err(ValidationError::new(
        VALIDATION_CODE,
        errors.into_iter().flat_map(|e| e.fields).collect(),
    ))
}

fn description_value(raw: &str) -> Result<Option<String>, ValidationError> {
    normalize_description(raw).map(|text| (!text.is_empty()).then_some(text))
}

impl NewCategory {
    /// Menormalkan dan memeriksa semua kolom; deskripsi kosong menjadi `None`.
    ///
    /// # Errors
    ///
    /// [`ValidationError`] berisi kesalahan semua kolom yang tidak sah (`name`, `slug`,
    /// `description`).
    pub fn validated(self) -> Result<Self, ValidationError> {
        let mut errors = Vec::new();
        let name = normalize_name(&self.name).map_err(|e| errors.push(e)).ok();
        if let Some(Err(e)) = self.slug.as_deref().map(validate_slug) {
            errors.push(e);
        }
        let description = match self.description.as_deref().map(description_value) {
            Some(Ok(value)) => value,
            Some(Err(e)) => {
                errors.push(e);
                None
            }
            None => None,
        };
        collect(errors)?;
        Ok(Self {
            name: name.unwrap_or_default(),
            description,
            ..self
        })
    }
}

impl CategoryPatch {
    /// Menormalkan dan memeriksa kolom yang disertakan; deskripsi kosong menjadi `Some(None)`.
    ///
    /// # Errors
    ///
    /// [`ValidationError`] berisi kesalahan semua kolom yang tidak sah.
    pub fn validated(self) -> Result<Self, ValidationError> {
        let mut errors = Vec::new();
        let name = match self.name.as_deref().map(normalize_name) {
            Some(Ok(name)) => Some(name),
            Some(Err(e)) => {
                errors.push(e);
                None
            }
            None => None,
        };
        if let Some(Err(e)) = self.slug.as_deref().map(validate_slug) {
            errors.push(e);
        }
        let description = match self
            .description
            .as_ref()
            .map(|d| d.as_deref().map(description_value))
        {
            Some(Some(Ok(value))) => Some(value),
            Some(Some(Err(e))) => {
                errors.push(e);
                None
            }
            Some(None) => Some(None),
            None => None,
        };
        collect(errors)?;
        Ok(Self {
            name,
            description,
            ..self
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;

    fn code(result: Result<String, ValidationError>) -> &'static str {
        result.unwrap_err().fields[0].code
    }

    #[test]
    fn name_is_trimmed_nfc_and_bounded() {
        assert_eq!(normalize_name("  Baju  ").unwrap(), "Baju");
        // "e" + combining acute menjadi satu titik kode é.
        assert_eq!(normalize_name("Cafe\u{301}").unwrap(), "Caf\u{e9}");
        assert_eq!(code(normalize_name("   ")), "REQUIRED");
        assert_eq!(code(normalize_name("a\tb")), "INVALID_CHARS");
        assert_eq!(code(normalize_name("a\nb")), "INVALID_CHARS");
        assert!(normalize_name(&"é".repeat(80)).is_ok());
        assert_eq!(code(normalize_name(&"é".repeat(81))), "TOO_LONG");
    }

    #[test]
    fn description_allows_newlines_but_no_other_control_characters() {
        assert_eq!(normalize_description(" a\nb ").unwrap(), "a\nb");
        assert_eq!(normalize_description("   ").unwrap(), "");
        assert_eq!(code(normalize_description("a\u{7}b")), "INVALID_CHARS");
        assert_eq!(code(normalize_description("a\r\nb")), "INVALID_CHARS");
        assert!(normalize_description(&"x".repeat(500)).is_ok());
        assert_eq!(code(normalize_description(&"x".repeat(501))), "TOO_LONG");
    }

    #[test]
    fn new_category_reports_every_bad_field_and_empties_blank_description() {
        let input = NewCategory {
            name: " ".to_owned(),
            slug: Some("Bad Slug".to_owned()),
            description: Some("x".repeat(501)),
            parent_id: None,
            active: true,
        };
        let error = input.validated().unwrap_err();
        let fields: Vec<_> = error.fields.iter().map(|f| f.field).collect();
        assert_eq!(fields, ["name", "slug", "description"]);

        let ok = NewCategory {
            name: " Baju ".to_owned(),
            slug: Some("baju".to_owned()),
            description: Some("  ".to_owned()),
            parent_id: None,
            active: false,
        }
        .validated()
        .unwrap();
        assert_eq!(
            (ok.name.as_str(), ok.description, ok.active),
            ("Baju", None, false)
        );
    }

    #[test]
    fn patch_keeps_untouched_fields_and_maps_blank_description_to_clear() {
        let untouched = CategoryPatch::default().validated().unwrap();
        assert_eq!(untouched, CategoryPatch::default());
        let patch = CategoryPatch {
            name: Some(" Baru ".to_owned()),
            description: Some(Some("  ".to_owned())),
            ..CategoryPatch::default()
        }
        .validated()
        .unwrap();
        assert_eq!(patch.name.as_deref(), Some("Baru"));
        assert_eq!(patch.description, Some(None));
        let clear = CategoryPatch {
            description: Some(None),
            ..CategoryPatch::default()
        }
        .validated()
        .unwrap();
        assert_eq!(clear.description, Some(None));
        let set = CategoryPatch {
            description: Some(Some(" Isi ".to_owned())),
            ..CategoryPatch::default()
        }
        .validated()
        .unwrap();
        assert_eq!(set.description, Some(Some("Isi".to_owned())));
        let bad = CategoryPatch {
            name: Some(String::new()),
            slug: Some("-".to_owned()),
            description: Some(Some("\u{7}".to_owned())),
            ..CategoryPatch::default()
        };
        assert_eq!(bad.validated().unwrap_err().fields.len(), 3);
    }
}
