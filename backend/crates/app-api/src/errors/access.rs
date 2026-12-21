//! Pemetaan error akses admin ke `Api_Error` (SPEC-006 Error Handling).

use domain_admin_access::AccessError;

use super::{ApiError, FieldErrorBody};

impl From<AccessError> for ApiError {
    fn from(error: AccessError) -> Self {
        Self::from(&error)
    }
}

impl From<&AccessError> for ApiError {
    fn from(error: &AccessError) -> Self {
        match error {
            AccessError::Overloaded => Self::generic("SERVICE_OVERLOADED"),
            AccessError::TooManyAttempts { retry_after_secs } => {
                Self::from_domain(error).with_retry_after(*retry_after_secs)
            }
            AccessError::PasswordWeak(_) | AccessError::Invalid(_) => {
                let fields = error
                    .field_errors()
                    .into_iter()
                    .map(|f| FieldErrorBody {
                        field: f.field.to_owned(),
                        code: f.code.to_owned(),
                    })
                    .collect();
                Self::from_domain(error).with_fields(fields)
            }
            AccessError::Db(_) | AccessError::Outbox(_) | AccessError::Internal(_) => {
                // Detail hanya di log; badan respons selalu INTERNAL_ERROR tanpa rincian.
                tracing::error!(error = %error, source = ?std::error::Error::source(error), "kesalahan internal akses admin");
                Self::generic("INTERNAL_ERROR")
            }
            _ => Self::from_domain(error),
        }
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use domain_admin_access::domain::password::PasswordRule;

    #[test]
    fn statuses_follow_the_design_table() {
        let table: Vec<(AccessError, u16, &str)> = vec![
            (AccessError::Unauthenticated, 401, "AUTH_REQUIRED"),
            (
                AccessError::InvalidCredentials,
                401,
                "AUTH_INVALID_CREDENTIALS",
            ),
            (AccessError::InvalidCode, 401, "AUTH_INVALID_CODE"),
            (AccessError::Forbidden, 403, "FORBIDDEN"),
            (AccessError::CsrfInvalid, 403, "CSRF_INVALID"),
            (
                AccessError::PasswordChangeRequired,
                403,
                "PASSWORD_CHANGE_REQUIRED",
            ),
            (
                AccessError::PasswordWeak(vec![PasswordRule::TooShort]),
                422,
                "PASSWORD_WEAK",
            ),
            (AccessError::EmailTaken, 409, "ADMIN_EMAIL_TAKEN"),
            (AccessError::LastOwner, 409, "LAST_OWNER"),
            (
                AccessError::SelfChangeForbidden,
                409,
                "SELF_CHANGE_FORBIDDEN",
            ),
            (AccessError::NotFound, 404, "NOT_FOUND"),
            (AccessError::Overloaded, 503, "SERVICE_OVERLOADED"),
            (AccessError::Internal("x"), 500, "INTERNAL_ERROR"),
            (
                AccessError::Db(sqlx::Error::PoolClosed),
                500,
                "INTERNAL_ERROR",
            ),
        ];
        for (error, status, code) in table {
            let api = ApiError::from(&error);
            assert_eq!(
                (api.status().as_u16(), api.code()),
                (status, code),
                "{error}"
            );
        }
    }

    #[test]
    fn every_admin_error_message_comes_from_the_catalog() {
        for code in [
            "AUTH_REQUIRED",
            "AUTH_INVALID_CREDENTIALS",
            "AUTH_INVALID_CODE",
            "AUTH_TOO_MANY_ATTEMPTS",
            "FORBIDDEN",
            "CSRF_INVALID",
            "PASSWORD_CHANGE_REQUIRED",
            "PASSWORD_WEAK",
            "ADMIN_EMAIL_TAKEN",
            "LAST_OWNER",
            "SELF_CHANGE_FORBIDDEN",
            "ADMIN_INVALID",
        ] {
            assert!(
                super::super::catalog::message_for_code(code).is_some(),
                "{code}"
            );
        }
    }

    #[test]
    fn rate_limit_carries_retry_after_and_weak_passwords_list_rules_only() {
        let limited = ApiError::from(AccessError::TooManyAttempts {
            retry_after_secs: 42,
        });
        let response = limited.into_response();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(response.headers()["retry-after"], "42");
        let weak = ApiError::from(AccessError::PasswordWeak(vec![
            PasswordRule::TooShort,
            PasswordRule::TooCommon,
        ]));
        let fields = weak.body().details.unwrap().fields;
        assert_eq!(fields.len(), 2);
        assert_eq!(
            (fields[0].field.as_str(), fields[0].code.as_str()),
            ("password", "TOO_SHORT")
        );
    }
}
