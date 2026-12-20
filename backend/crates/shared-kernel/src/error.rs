//! Kontrak error dasar (SPEC-002 C6, Requirement 7).

use std::fmt;

/// Jenis error yang dipakai `app-api` untuk memilih status HTTP (`sad.md` 8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    /// Masukan tidak sah.
    Validation,
    /// Objek tidak ditemukan.
    NotFound,
    /// Bertabrakan dengan keadaan saat ini (mis. stok habis, transisi tidak sah).
    Conflict,
    /// Belum masuk (autentikasi).
    Unauthorized,
    /// Tidak punya izin.
    Forbidden,
    /// Terlalu banyak permintaan.
    RateLimited,
    /// Kesalahan internal.
    Internal,
}

/// Kontrak untuk semua error domain: kode stabil dan jenisnya.
///
/// Pesan (`Display`) tidak boleh memuat data pribadi (Requirement 7.4).
pub trait DomainError: std::error::Error + Send + Sync + 'static {
    /// Kode stabil `SCREAMING_SNAKE_CASE`, mis. `INSUFFICIENT_STOCK`.
    fn code(&self) -> &'static str;
    /// Jenis error untuk pemetaan ke HTTP.
    fn kind(&self) -> ErrorKind;
}

/// Satu kesalahan pada satu kolom: nama kolom dan kode, tanpa nilai masukan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldError {
    /// Nama kolom, mis. `postal_code`.
    pub field: &'static str,
    /// Kode kesalahan, mis. `INVALID_FORMAT`.
    pub code: &'static str,
}

/// Kumpulan kesalahan validasi; satu kolom boleh punya lebih dari satu kesalahan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    /// Kode error keseluruhan, mis. `ADDRESS_INVALID`.
    pub code: &'static str,
    /// Kesalahan per kolom.
    pub fields: Vec<FieldError>,
}

impl ValidationError {
    /// Membuat error validasi dari kode dan daftar kesalahan kolom.
    #[must_use]
    pub fn new(code: &'static str, fields: Vec<FieldError>) -> Self {
        Self { code, fields }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code)?;
        for (index, error) in self.fields.iter().enumerate() {
            let separator = if index == 0 { ": " } else { ", " };
            write!(f, "{separator}{}={}", error.field, error.code)?;
        }
        Ok(())
    }
}

impl std::error::Error for ValidationError {}

impl DomainError for ValidationError {
    fn code(&self) -> &'static str {
        self.code
    }

    fn kind(&self) -> ErrorKind {
        ErrorKind::Validation
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;

    #[test]
    fn display_lists_fields_without_values() {
        let error = ValidationError::new(
            "ADDRESS_INVALID",
            vec![
                FieldError {
                    field: "phone",
                    code: "INVALID_FORMAT",
                },
                FieldError {
                    field: "street",
                    code: "REQUIRED",
                },
            ],
        );
        assert_eq!(
            error.to_string(),
            "ADDRESS_INVALID: phone=INVALID_FORMAT, street=REQUIRED"
        );
    }

    #[test]
    fn display_without_fields_is_only_code() {
        assert_eq!(ValidationError::new("X", vec![]).to_string(), "X");
    }

    #[test]
    fn validation_error_is_validation_kind() {
        let error = ValidationError::new("X", vec![]);
        assert_eq!(error.code(), "X");
        assert_eq!(error.kind(), ErrorKind::Validation);
    }

    #[test]
    fn one_field_may_have_several_errors() {
        let error = ValidationError::new(
            "X",
            vec![
                FieldError {
                    field: "a",
                    code: "REQUIRED",
                },
                FieldError {
                    field: "a",
                    code: "TOO_LONG",
                },
            ],
        );
        assert_eq!(error.fields.len(), 2);
    }
}
