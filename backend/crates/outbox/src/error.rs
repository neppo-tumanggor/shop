//! Error crate `outbox` dengan kode stabil (SPEC-004 design, Error Handling).

use shared_kernel::{DomainError, ErrorKind};

/// Kegagalan operasi outbox. Pesan (`Display`) hanya memuat kode stabil dan, untuk kolom
/// terlarang, nama kuncinya; tidak pernah nilai payload atau detail SQL.
#[derive(Debug, thiserror::Error)]
pub enum OutboxError {
    /// `event_type` tidak berbentuk `PascalCase` 3–64 karakter alfanumerik.
    #[error("EVENT_TYPE_INVALID")]
    EventTypeInvalid,
    /// Versi Event kurang dari 1.
    #[error("EVENT_VERSION_INVALID")]
    EventVersionInvalid,
    /// Payload bukan objek JSON (atau bersarang lebih dalam dari batas pemindaian).
    #[error("EVENT_PAYLOAD_INVALID")]
    EventPayloadInvalid,
    /// Payload yang diserialisasi melebihi 64 KiB.
    #[error("EVENT_PAYLOAD_TOO_LARGE")]
    EventPayloadTooLarge,
    /// Payload memuat kolom terlarang; hanya nama kunci yang dilaporkan.
    #[error("EVENT_PAYLOAD_FORBIDDEN_FIELD: {field}")]
    EventPayloadForbiddenField {
        /// Nama kunci yang melanggar, persis seperti di payload.
        field: String,
    },
    /// Aktor `system` punya id, atau `admin`/`customer` tanpa id.
    #[error("EVENT_ACTOR_INVALID")]
    EventActorInvalid,
    /// `EventId` yang sama ditulis dua kali.
    #[error("EVENT_ID_DUPLICATE")]
    EventIdDuplicate,
    /// Dua Consumer didaftarkan dengan nama yang sama.
    #[error("CONSUMER_NAME_DUPLICATE")]
    ConsumerNameDuplicate,
    /// Kesalahan database; detailnya hanya untuk log, tidak untuk pengguna.
    #[error("OUTBOX_DB")]
    Db(#[source] sqlx::Error),
}

impl DomainError for OutboxError {
    fn code(&self) -> &'static str {
        match self {
            Self::EventTypeInvalid => "EVENT_TYPE_INVALID",
            Self::EventVersionInvalid => "EVENT_VERSION_INVALID",
            Self::EventPayloadInvalid => "EVENT_PAYLOAD_INVALID",
            Self::EventPayloadTooLarge => "EVENT_PAYLOAD_TOO_LARGE",
            Self::EventPayloadForbiddenField { .. } => "EVENT_PAYLOAD_FORBIDDEN_FIELD",
            Self::EventActorInvalid => "EVENT_ACTOR_INVALID",
            Self::EventIdDuplicate => "EVENT_ID_DUPLICATE",
            Self::ConsumerNameDuplicate => "CONSUMER_NAME_DUPLICATE",
            Self::Db(_) => "OUTBOX_DB",
        }
    }

    fn kind(&self) -> ErrorKind {
        match self {
            Self::EventTypeInvalid
            | Self::EventVersionInvalid
            | Self::EventPayloadInvalid
            | Self::EventPayloadTooLarge
            | Self::EventPayloadForbiddenField { .. }
            | Self::EventActorInvalid => ErrorKind::Validation,
            Self::EventIdDuplicate => ErrorKind::Conflict,
            Self::ConsumerNameDuplicate | Self::Db(_) => ErrorKind::Internal,
        }
    }
}

impl From<sqlx::Error> for OutboxError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(error)
    }
}

/// Hasil gagal sebuah Consumer. Hanya kode stabil, bukan pesan bebas, supaya aman ditulis ke
/// tabel dan log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ConsumerError {
    /// Gagal sementara (mis. SMTP mati): Event dicoba lagi nanti.
    #[error("{code}")]
    Retryable {
        /// Kode stabil kegagalan.
        code: &'static str,
    },
    /// Gagal permanen: Event ditandai mati dan tidak dicoba lagi.
    #[error("{code}")]
    Permanent {
        /// Kode stabil kegagalan.
        code: &'static str,
    },
}

impl ConsumerError {
    /// Kode stabil kegagalan.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Retryable { code } | Self::Permanent { code } => code,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_error_has_a_stable_code_and_kind() {
        let cases = [
            (
                OutboxError::EventTypeInvalid,
                "EVENT_TYPE_INVALID",
                ErrorKind::Validation,
            ),
            (
                OutboxError::EventVersionInvalid,
                "EVENT_VERSION_INVALID",
                ErrorKind::Validation,
            ),
            (
                OutboxError::EventPayloadInvalid,
                "EVENT_PAYLOAD_INVALID",
                ErrorKind::Validation,
            ),
            (
                OutboxError::EventPayloadTooLarge,
                "EVENT_PAYLOAD_TOO_LARGE",
                ErrorKind::Validation,
            ),
            (
                OutboxError::EventPayloadForbiddenField {
                    field: "token".into(),
                },
                "EVENT_PAYLOAD_FORBIDDEN_FIELD",
                ErrorKind::Validation,
            ),
            (
                OutboxError::EventActorInvalid,
                "EVENT_ACTOR_INVALID",
                ErrorKind::Validation,
            ),
            (
                OutboxError::EventIdDuplicate,
                "EVENT_ID_DUPLICATE",
                ErrorKind::Conflict,
            ),
            (
                OutboxError::ConsumerNameDuplicate,
                "CONSUMER_NAME_DUPLICATE",
                ErrorKind::Internal,
            ),
            (
                OutboxError::Db(sqlx::Error::PoolTimedOut),
                "OUTBOX_DB",
                ErrorKind::Internal,
            ),
        ];
        for (error, code, kind) in cases {
            assert_eq!(error.code(), code);
            assert_eq!(error.kind(), kind);
        }
    }

    #[test]
    fn display_never_leaks_sql_detail_and_forbidden_field_names_only_the_key() {
        let db = OutboxError::from(sqlx::Error::Protocol("rahasia-sql".into()));
        assert_eq!(db.to_string(), "OUTBOX_DB");
        let forbidden = OutboxError::EventPayloadForbiddenField {
            field: "api_key".into(),
        };
        assert_eq!(
            forbidden.to_string(),
            "EVENT_PAYLOAD_FORBIDDEN_FIELD: api_key"
        );
    }

    #[test]
    fn consumer_error_exposes_its_code() {
        assert_eq!(
            ConsumerError::Retryable { code: "SMTP_DOWN" }.code(),
            "SMTP_DOWN"
        );
        assert_eq!(ConsumerError::Permanent { code: "BAD" }.to_string(), "BAD");
    }
}
