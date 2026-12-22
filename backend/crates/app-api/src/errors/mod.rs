//! Error API yang seragam (SPEC-005 C2, Requirement 2).
//!
//! Semua respons 4xx/5xx berbentuk `{ "code", "message", "details" }`. Pesan diambil dari
//! [`catalog`]; detail internal tidak pernah masuk ke badan respons.

mod access;
pub mod catalog;
mod category;
mod inventory;
pub mod normalize;

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use shared_kernel::{DomainError, ErrorKind, ValidationError};
use utoipa::ToSchema;

/// Nilai `Retry-After` (detik) bila `RateLimited` tidak menyebutkannya.
pub const DEFAULT_RETRY_AFTER_SECS: u32 = 60;

/// Badan error di kawat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ApiError)]
pub struct ErrorBody {
    /// Kode stabil `SCREAMING_SNAKE_CASE`.
    pub code: String,
    /// Kalimat bahasa Indonesia yang dapat ditampilkan ke pengguna.
    pub message: String,
    /// Detail tambahan; `null` bila tidak ada.
    pub details: Option<ErrorDetails>,
}

/// Rincian error validasi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ErrorDetails {
    /// Kesalahan per kolom, tanpa nilai masukan.
    pub fields: Vec<FieldErrorBody>,
}

/// Satu kesalahan kolom.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = FieldError)]
pub struct FieldErrorBody {
    /// Nama kolom (nama JSON).
    pub field: String,
    /// Kode kesalahan.
    pub code: String,
}

/// Error yang dapat dikembalikan handler mana pun.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    message: &'static str,
    fields: Vec<FieldErrorBody>,
    retry_after: Option<u32>,
}

/// Status HTTP untuk `kind` (fungsi total; Requirement 2.2).
#[must_use]
pub fn status_for(kind: ErrorKind) -> StatusCode {
    match kind {
        ErrorKind::Validation => StatusCode::UNPROCESSABLE_ENTITY,
        ErrorKind::NotFound => StatusCode::NOT_FOUND,
        ErrorKind::Conflict => StatusCode::CONFLICT,
        ErrorKind::Unauthorized => StatusCode::UNAUTHORIZED,
        ErrorKind::Forbidden => StatusCode::FORBIDDEN,
        ErrorKind::RateLimited => StatusCode::TOO_MANY_REQUESTS,
        ErrorKind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

impl ApiError {
    /// Error umum Api (kode dari daftar Requirement 2.3) dengan status bawaan kodenya.
    #[must_use]
    pub fn generic(code: &'static str) -> Self {
        let status = match code {
            "INVALID_JSON" => StatusCode::BAD_REQUEST,
            "NOT_FOUND" => StatusCode::NOT_FOUND,
            "METHOD_NOT_ALLOWED" => StatusCode::METHOD_NOT_ALLOWED,
            "PAYLOAD_TOO_LARGE" => StatusCode::PAYLOAD_TOO_LARGE,
            "UNSUPPORTED_MEDIA_TYPE" => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "REQUEST_TIMEOUT" => StatusCode::GATEWAY_TIMEOUT,
            "SERVICE_OVERLOADED" | "NOT_READY" => StatusCode::SERVICE_UNAVAILABLE,
            "INTERNAL_ERROR" => StatusCode::INTERNAL_SERVER_ERROR,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        };
        Self::generic_with_status(code, status)
    }

    /// Seperti [`ApiError::generic`] tetapi mempertahankan `status` asli (untuk penormal error).
    #[must_use]
    pub fn generic_with_status(code: &'static str, status: StatusCode) -> Self {
        Self {
            status,
            code,
            message: catalog::message_for_code(code)
                .unwrap_or_else(|| catalog::generic_message(ErrorKind::Internal)),
            fields: Vec::new(),
            retry_after: None,
        }
    }

    /// Mengubah `DomainError` menjadi `Api_Error`. Untuk `Internal`, kode dan pesan selalu
    /// `INTERNAL_ERROR` tanpa detail.
    #[must_use]
    pub fn from_domain<E: DomainError + ?Sized>(error: &E) -> Self {
        let kind = error.kind();
        if kind == ErrorKind::Internal {
            return Self::generic("INTERNAL_ERROR");
        }
        let code = error.code();
        Self {
            status: status_for(kind),
            code,
            message: catalog::message(code, kind),
            fields: Vec::new(),
            retry_after: (kind == ErrorKind::RateLimited).then_some(DEFAULT_RETRY_AFTER_SECS),
        }
    }

    /// Menyertakan kesalahan per kolom.
    #[must_use]
    pub fn with_fields(mut self, fields: Vec<FieldErrorBody>) -> Self {
        self.fields = fields;
        self
    }

    /// Menetapkan `Retry-After` (detik).
    #[must_use]
    pub fn with_retry_after(mut self, seconds: u32) -> Self {
        self.retry_after = Some(seconds);
        self
    }

    /// Status HTTP.
    #[must_use]
    pub fn status(&self) -> StatusCode {
        self.status
    }

    /// Kode error.
    #[must_use]
    pub fn code(&self) -> &'static str {
        self.code
    }

    /// Badan JSON untuk kawat.
    #[must_use]
    pub fn body(&self) -> ErrorBody {
        ErrorBody {
            code: self.code.to_owned(),
            message: self.message.to_owned(),
            details: (!self.fields.is_empty()).then(|| ErrorDetails {
                fields: self.fields.clone(),
            }),
        }
    }
}

impl From<ValidationError> for ApiError {
    fn from(error: ValidationError) -> Self {
        let fields = error
            .fields
            .iter()
            .map(|f| FieldErrorBody {
                field: f.field.to_owned(),
                code: f.code.to_owned(),
            })
            .collect();
        Self::from_domain(&error).with_fields(fields)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let retry_after = if self.status == StatusCode::TOO_MANY_REQUESTS {
            Some(self.retry_after.unwrap_or(DEFAULT_RETRY_AFTER_SECS))
        } else {
            self.retry_after
        };
        let mut response = (self.status, Json(self.body())).into_response();
        if let Some(value) = retry_after.and_then(|s| HeaderValue::from_str(&s.to_string()).ok()) {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        response
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use shared_kernel::FieldError;

    #[derive(Debug, thiserror::Error)]
    #[error("rahasia: SELECT * FROM users")]
    struct Boom(ErrorKind);

    impl DomainError for Boom {
        fn code(&self) -> &'static str {
            "BOOM_DETAIL"
        }
        fn kind(&self) -> ErrorKind {
            self.0
        }
    }

    fn kinds() -> impl Strategy<Value = ErrorKind> {
        prop_oneof![
            Just(ErrorKind::Validation),
            Just(ErrorKind::NotFound),
            Just(ErrorKind::Conflict),
            Just(ErrorKind::Unauthorized),
            Just(ErrorKind::Forbidden),
            Just(ErrorKind::RateLimited),
            Just(ErrorKind::Internal),
        ]
    }

    #[test]
    fn status_table_matches_the_design() {
        let expected = [
            (ErrorKind::Validation, 422),
            (ErrorKind::NotFound, 404),
            (ErrorKind::Conflict, 409),
            (ErrorKind::Unauthorized, 401),
            (ErrorKind::Forbidden, 403),
            (ErrorKind::RateLimited, 429),
            (ErrorKind::Internal, 500),
        ];
        for (kind, status) in expected {
            assert_eq!(status_for(kind).as_u16(), status);
        }
    }

    #[test]
    fn internal_errors_hide_their_code_and_message() {
        let error = ApiError::from_domain(&Boom(ErrorKind::Internal));
        let body = error.body();
        assert_eq!(body.code, "INTERNAL_ERROR");
        assert!(!body.message.contains("SELECT"));
        assert_eq!(error.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[test]
    fn validation_error_carries_fields_without_values() {
        let validation = ValidationError::new(
            "ADDRESS_INVALID",
            vec![FieldError {
                field: "postal_code",
                code: "INVALID_FORMAT",
            }],
        );
        let body = ApiError::from(validation).body();
        assert_eq!(body.code, "ADDRESS_INVALID");
        let fields = body.details.unwrap().fields;
        assert_eq!(
            fields,
            vec![FieldErrorBody {
                field: "postal_code".into(),
                code: "INVALID_FORMAT".into()
            }]
        );
    }

    #[test]
    fn details_is_null_without_fields() {
        let json = serde_json::to_value(ApiError::generic("NOT_FOUND").body()).unwrap();
        assert!(json["details"].is_null());
        assert!(json.as_object().unwrap().contains_key("details"));
    }

    #[test]
    fn retry_after_defaults_only_for_429() {
        let limited = ApiError::from_domain(&Boom(ErrorKind::RateLimited));
        assert_eq!(limited.retry_after, Some(DEFAULT_RETRY_AFTER_SECS));
        assert_eq!(limited.into_response().headers()[header::RETRY_AFTER], "60");
        let bare_429 =
            ApiError::generic_with_status("VALIDATION_FAILED", StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            bare_429.into_response().headers()[header::RETRY_AFTER],
            "60"
        );
        let conflict = ApiError::from_domain(&Boom(ErrorKind::Conflict));
        assert_eq!(conflict.retry_after, None);
        assert!(
            !conflict
                .into_response()
                .headers()
                .contains_key(header::RETRY_AFTER)
        );
    }

    #[test]
    fn every_generic_code_is_in_the_catalog() {
        for (code, text) in catalog::MESSAGES {
            assert_eq!(ApiError::generic(code).body().message, *text);
        }
    }

    #[test]
    fn explicit_retry_after_is_kept() {
        let response = ApiError::from_domain(&Boom(ErrorKind::RateLimited))
            .with_retry_after(7)
            .into_response();
        assert_eq!(response.headers()[header::RETRY_AFTER], "7");
    }

    #[test]
    fn generic_codes_have_the_documented_statuses() {
        let expected = [
            ("INVALID_JSON", 400),
            ("VALIDATION_FAILED", 422),
            ("NOT_FOUND", 404),
            ("METHOD_NOT_ALLOWED", 405),
            ("PAYLOAD_TOO_LARGE", 413),
            ("UNSUPPORTED_MEDIA_TYPE", 415),
            ("REQUEST_TIMEOUT", 504),
            ("SERVICE_OVERLOADED", 503),
            ("NOT_READY", 503),
            ("INTERNAL_ERROR", 500),
        ];
        for (code, status) in expected {
            let error = ApiError::generic(code);
            assert_eq!((error.code(), error.status().as_u16()), (code, status));
        }
    }

    proptest! {
        /// P3: `status_for` total; 429 selalu membawa `Retry-After`; 5xx tanpa detail.
        #[test]
        fn p3_status_mapping(kind in kinds()) {
            let response = ApiError::from_domain(&Boom(kind)).into_response();
            prop_assert_eq!(response.status(), status_for(kind));
            if kind == ErrorKind::RateLimited {
                prop_assert!(response.headers().contains_key(header::RETRY_AFTER));
            }
            prop_assert_eq!(
                response.headers()[header::CONTENT_TYPE].to_str().unwrap(),
                "application/json"
            );
        }
    }
}
