//! Error konteks Akses admin dengan kode stabil dan jenis HTTP (SPEC-006 Error Handling).
//!
//! Pesan `Display` tidak memuat kata sandi, token, kode, email, atau rahasia (Requirement 1.4).

use shared_kernel::{DomainError, ErrorKind, FieldError, ValidationError};

use crate::domain::password::PasswordRule;

/// Semua kegagalan use case akses admin.
#[derive(Debug, thiserror::Error)]
pub enum AccessError {
    /// Tidak ada Session sah atau sudah kedaluwarsa.
    #[error("belum masuk")]
    Unauthenticated,
    /// Email tak dikenal, kata sandi salah, atau akun nonaktif: sengaja tidak dibedakan.
    #[error("kredensial tidak sah")]
    InvalidCredentials,
    /// Kode TOTP salah, kedaluwarsa, sudah dipakai, atau Challenge habis.
    #[error("kode tidak sah")]
    InvalidCode,
    /// Kunci akun atau batas IP terlampaui.
    #[error("terlalu banyak percobaan")]
    TooManyAttempts {
        /// Detik sampai boleh mencoba lagi (untuk `Retry-After`).
        retry_after_secs: u32,
    },
    /// Principal tidak memiliki izin.
    #[error("tidak punya izin")]
    Forbidden,
    /// Token CSRF atau `Origin` salah.
    #[error("csrf tidak sah")]
    CsrfInvalid,
    /// Wajib mengganti kata sandi dulu.
    #[error("wajib mengganti kata sandi")]
    PasswordChangeRequired,
    /// Kata sandi melanggar aturan.
    #[error("kata sandi lemah")]
    PasswordWeak(Vec<PasswordRule>),
    /// Email sudah dipakai akun lain.
    #[error("email sudah dipakai")]
    EmailTaken,
    /// Perubahan akan menghapus Pemilik aktif terakhir.
    #[error("pemilik terakhir")]
    LastOwner,
    /// Mengubah peran atau status akun sendiri.
    #[error("tidak boleh mengubah diri sendiri")]
    SelfChangeForbidden,
    /// Akun tidak ditemukan.
    #[error("akun tidak ditemukan")]
    NotFound,
    /// Masukan tidak sah (email, nama, peran).
    #[error("masukan tidak sah")]
    Invalid(ValidationError),
    /// Sudah ada Pemilik aktif dan `--force` tidak diberikan.
    #[error("pemilik aktif sudah ada")]
    OwnerExists,
    /// Antrean hash kata sandi penuh.
    #[error("hash kata sandi sedang penuh")]
    Overloaded,
    /// Kesalahan database; detail hanya untuk log.
    #[error("kesalahan database")]
    Db(#[source] sqlx::Error),
    /// Kesalahan penulisan event outbox.
    #[error("kesalahan penulisan event")]
    Outbox(#[source] outbox::OutboxError),
    /// Kesalahan internal lain (acak, enkripsi, hash).
    #[error("kesalahan internal")]
    Internal(&'static str),
}

impl PartialEq for AccessError {
    fn eq(&self, other: &Self) -> bool {
        self.code() == other.code()
            && match (self, other) {
                (
                    Self::TooManyAttempts {
                        retry_after_secs: a,
                    },
                    Self::TooManyAttempts {
                        retry_after_secs: b,
                    },
                ) => a == b,
                (Self::PasswordWeak(a), Self::PasswordWeak(b)) => a == b,
                (Self::Invalid(a), Self::Invalid(b)) => a == b,
                _ => true,
            }
    }
}

impl From<sqlx::Error> for AccessError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(error)
    }
}

impl From<outbox::OutboxError> for AccessError {
    fn from(error: outbox::OutboxError) -> Self {
        Self::Outbox(error)
    }
}

impl From<secret_box::SecretBoxError> for AccessError {
    fn from(_: secret_box::SecretBoxError) -> Self {
        Self::Internal("secret_box")
    }
}

impl AccessError {
    /// Kesalahan kolom untuk `PASSWORD_WEAK` (nama aturan, tanpa nilai); kosong untuk lainnya.
    #[must_use]
    pub fn field_errors(&self) -> Vec<FieldError> {
        match self {
            Self::PasswordWeak(rules) => rules
                .iter()
                .map(|rule| FieldError {
                    field: "password",
                    code: rule.code(),
                })
                .collect(),
            Self::Invalid(validation) => validation.fields.clone(),
            _ => Vec::new(),
        }
    }
}

impl DomainError for AccessError {
    fn code(&self) -> &'static str {
        match self {
            Self::Unauthenticated => "AUTH_REQUIRED",
            Self::InvalidCredentials => "AUTH_INVALID_CREDENTIALS",
            Self::InvalidCode => "AUTH_INVALID_CODE",
            Self::TooManyAttempts { .. } => "AUTH_TOO_MANY_ATTEMPTS",
            Self::Forbidden => "FORBIDDEN",
            Self::CsrfInvalid => "CSRF_INVALID",
            Self::PasswordChangeRequired => "PASSWORD_CHANGE_REQUIRED",
            Self::PasswordWeak(_) => "PASSWORD_WEAK",
            Self::EmailTaken => "ADMIN_EMAIL_TAKEN",
            Self::LastOwner => "LAST_OWNER",
            Self::SelfChangeForbidden => "SELF_CHANGE_FORBIDDEN",
            Self::NotFound => "NOT_FOUND",
            Self::Invalid(validation) => validation.code,
            Self::OwnerExists => "OWNER_EXISTS",
            Self::Overloaded => "SERVICE_OVERLOADED",
            Self::Db(_) | Self::Outbox(_) | Self::Internal(_) => "INTERNAL_ERROR",
        }
    }

    fn kind(&self) -> ErrorKind {
        match self {
            Self::Unauthenticated | Self::InvalidCredentials | Self::InvalidCode => {
                ErrorKind::Unauthorized
            }
            Self::TooManyAttempts { .. } => ErrorKind::RateLimited,
            Self::Forbidden | Self::CsrfInvalid | Self::PasswordChangeRequired => {
                ErrorKind::Forbidden
            }
            Self::PasswordWeak(_) | Self::Invalid(_) => ErrorKind::Validation,
            Self::EmailTaken | Self::LastOwner | Self::SelfChangeForbidden | Self::OwnerExists => {
                ErrorKind::Conflict
            }
            Self::NotFound => ErrorKind::NotFound,
            Self::Overloaded | Self::Db(_) | Self::Outbox(_) | Self::Internal(_) => {
                ErrorKind::Internal
            }
        }
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_and_kinds_match_the_design_table() {
        let table: Vec<(AccessError, &str, ErrorKind)> = vec![
            (
                AccessError::Unauthenticated,
                "AUTH_REQUIRED",
                ErrorKind::Unauthorized,
            ),
            (
                AccessError::InvalidCredentials,
                "AUTH_INVALID_CREDENTIALS",
                ErrorKind::Unauthorized,
            ),
            (
                AccessError::InvalidCode,
                "AUTH_INVALID_CODE",
                ErrorKind::Unauthorized,
            ),
            (
                AccessError::TooManyAttempts {
                    retry_after_secs: 5,
                },
                "AUTH_TOO_MANY_ATTEMPTS",
                ErrorKind::RateLimited,
            ),
            (AccessError::Forbidden, "FORBIDDEN", ErrorKind::Forbidden),
            (
                AccessError::CsrfInvalid,
                "CSRF_INVALID",
                ErrorKind::Forbidden,
            ),
            (
                AccessError::PasswordChangeRequired,
                "PASSWORD_CHANGE_REQUIRED",
                ErrorKind::Forbidden,
            ),
            (
                AccessError::PasswordWeak(vec![]),
                "PASSWORD_WEAK",
                ErrorKind::Validation,
            ),
            (
                AccessError::EmailTaken,
                "ADMIN_EMAIL_TAKEN",
                ErrorKind::Conflict,
            ),
            (AccessError::LastOwner, "LAST_OWNER", ErrorKind::Conflict),
            (
                AccessError::SelfChangeForbidden,
                "SELF_CHANGE_FORBIDDEN",
                ErrorKind::Conflict,
            ),
            (AccessError::NotFound, "NOT_FOUND", ErrorKind::NotFound),
            (
                AccessError::OwnerExists,
                "OWNER_EXISTS",
                ErrorKind::Conflict,
            ),
            (
                AccessError::Overloaded,
                "SERVICE_OVERLOADED",
                ErrorKind::Internal,
            ),
            (
                AccessError::Internal("x"),
                "INTERNAL_ERROR",
                ErrorKind::Internal,
            ),
            (
                AccessError::Db(sqlx::Error::PoolClosed),
                "INTERNAL_ERROR",
                ErrorKind::Internal,
            ),
        ];
        for (error, code, kind) in table {
            assert_eq!((error.code(), error.kind()), (code, kind), "{error}");
        }
        let invalid = AccessError::Invalid(ValidationError::new("ADMIN_INVALID", vec![]));
        assert_eq!(invalid.code(), "ADMIN_INVALID");
        assert_eq!(invalid.kind(), ErrorKind::Validation);
    }

    #[test]
    fn field_errors_name_rules_without_values() {
        let weak = AccessError::PasswordWeak(vec![PasswordRule::TooShort, PasswordRule::TooCommon]);
        let fields = weak.field_errors();
        assert_eq!(fields.len(), 2);
        assert!(fields.iter().all(|f| f.field == "password"));
        assert_eq!(
            AccessError::Forbidden.field_errors(),
            Vec::<FieldError>::new()
        );
        let invalid = AccessError::Invalid(ValidationError::new(
            "ADMIN_INVALID",
            vec![FieldError {
                field: "email",
                code: "INVALID_FORMAT",
            }],
        ));
        assert_eq!(invalid.field_errors().len(), 1);
    }

    #[test]
    fn equality_compares_codes_and_payloads() {
        assert_eq!(AccessError::Forbidden, AccessError::Forbidden);
        assert_ne!(AccessError::Forbidden, AccessError::CsrfInvalid);
        assert_ne!(
            AccessError::TooManyAttempts {
                retry_after_secs: 1
            },
            AccessError::TooManyAttempts {
                retry_after_secs: 2
            }
        );
        assert_ne!(
            AccessError::PasswordWeak(vec![PasswordRule::TooShort]),
            AccessError::PasswordWeak(vec![PasswordRule::TooLong])
        );
    }

    #[test]
    fn conversions_do_not_leak_details() {
        let from_db = AccessError::from(sqlx::Error::PoolClosed);
        assert_eq!(from_db.to_string(), "kesalahan database");
        let from_box = AccessError::from(secret_box::SecretBoxError::Decrypt);
        assert_eq!(from_box.code(), "INTERNAL_ERROR");
    }
}
