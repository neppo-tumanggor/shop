//! Ekstraktor yang mengubah kegagalan parsing menjadi `Api_Error` (SPEC-005 C3, Requirement 2.7–2.8).

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode, header};
use serde::de::DeserializeOwned;
use shared_kernel::ValidationError;

use crate::errors::{ApiError, FieldErrorBody};

/// Validasi masukan di batas API; memakai `ValidationError` dari `shared-kernel`, sama dengan
/// validasi domain, sehingga format error satu sumber (tanpa crate `validator`).
pub trait Validate {
    /// Memeriksa nilai yang sudah berhasil di-parse.
    ///
    /// # Errors
    ///
    /// [`ValidationError`] dengan kesalahan per kolom.
    fn validate(&self) -> Result<(), ValidationError> {
        Ok(())
    }
}

/// Badan JSON: JSON rusak → 400, tipe/kolom salah → 422, tipe konten salah → 415, terlalu besar → 413.
/// Tipe masukan sebaiknya memakai `#[serde(deny_unknown_fields)]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiJson<T>(pub T);

/// Parameter kueri; kegagalan → 422.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiQuery<T>(pub T);

/// Parameter jalur; kegagalan → 422.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiPath<T>(pub T);

fn is_json_content_type(headers: &HeaderMap) -> bool {
    headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(|essence| essence.trim().to_ascii_lowercase())
        .is_some_and(|essence| essence == "application/json" || essence.ends_with("+json"))
}

/// Mengurai `bytes` sebagai JSON `T` dan memanggil `validate`.
///
/// # Errors
///
/// - 400 `INVALID_JSON` untuk sintaks rusak atau badan kosong;
/// - 422 `VALIDATION_FAILED` (dengan nama kolom, tanpa nilai) untuk tipe atau kolom salah;
/// - kesalahan `validate` sebagai 422.
pub fn parse_json<T: DeserializeOwned + Validate>(bytes: &[u8]) -> Result<T, ApiError> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let value: T = match serde_path_to_error::deserialize(&mut deserializer) {
        Ok(value) => value,
        Err(error) => {
            use serde_json::error::Category;
            return Err(match error.inner().classify() {
                Category::Syntax | Category::Eof => ApiError::generic("INVALID_JSON"),
                Category::Data | Category::Io => {
                    let path = error.path().to_string();
                    let fields = if path == "." {
                        Vec::new()
                    } else {
                        vec![FieldErrorBody {
                            field: path,
                            code: "INVALID_VALUE".to_owned(),
                        }]
                    };
                    ApiError::generic("VALIDATION_FAILED").with_fields(fields)
                }
            });
        }
    };
    // Bagian sesudah nilai pertama (mis. `{} {}`) dianggap JSON rusak.
    deserializer
        .end()
        .map_err(|_| ApiError::generic("INVALID_JSON"))?;
    value.validate().map_err(ApiError::from)?;
    Ok(value)
}

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        if !is_json_content_type(request.headers()) {
            return Err(ApiError::generic("UNSUPPORTED_MEDIA_TYPE"));
        }
        let bytes =
            Bytes::from_request(request, state)
                .await
                .map_err(|rejection: BytesRejection| {
                    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
                        ApiError::generic("PAYLOAD_TOO_LARGE")
                    } else {
                        ApiError::generic("INVALID_JSON")
                    }
                })?;
        parse_json(&bytes).map(Self)
    }
}

fn from_parts_rejection(status: StatusCode) -> ApiError {
    if status.is_server_error() {
        ApiError::generic("INTERNAL_ERROR")
    } else {
        ApiError::generic("VALIDATION_FAILED")
    }
}

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Validate,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let axum::extract::Query(value) =
            axum::extract::Query::<T>::from_request_parts(parts, state)
                .await
                .map_err(|rejection| from_parts_rejection(rejection.status()))?;
        value.validate().map_err(ApiError::from)?;
        Ok(Self(value))
    }
}

impl<S, T> FromRequestParts<S> for ApiPath<T>
where
    S: Send + Sync,
    T: DeserializeOwned + Send + Validate,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let axum::extract::Path(value) = axum::extract::Path::<T>::from_request_parts(parts, state)
            .await
            .map_err(|rejection| from_parts_rejection(rejection.status()))?;
        value.validate().map_err(ApiError::from)?;
        Ok(Self(value))
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use shared_kernel::FieldError;

    #[derive(Debug, Deserialize, PartialEq)]
    #[serde(deny_unknown_fields)]
    struct Input {
        name: String,
        qty: u32,
    }

    impl Validate for Input {
        fn validate(&self) -> Result<(), ValidationError> {
            if self.qty == 0 {
                return Err(ValidationError::new(
                    "QTY_INVALID",
                    vec![FieldError {
                        field: "qty",
                        code: "TOO_SMALL",
                    }],
                ));
            }
            Ok(())
        }
    }

    fn rejected(text: &str) -> ApiError {
        parse_json::<Input>(text.as_bytes()).unwrap_err()
    }

    #[test]
    fn valid_body_parses() {
        let input: Input = parse_json(br#"{"name":"a","qty":2}"#).unwrap();
        assert_eq!(
            input,
            Input {
                name: "a".into(),
                qty: 2
            }
        );
    }

    #[test]
    fn broken_json_empty_body_and_trailing_garbage_are_400() {
        for text in ["{", "", "nope", r#"{"name":"a","qty":1} {}"#] {
            let error = rejected(text);
            assert_eq!(
                (error.code(), error.status().as_u16()),
                ("INVALID_JSON", 400),
                "{text}"
            );
        }
    }

    #[test]
    fn wrong_type_and_unknown_field_are_422_with_names_only() {
        let wrong = rejected(r#"{"name":"RAHASIA","qty":"banyak"}"#);
        assert_eq!(wrong.status().as_u16(), 422);
        let body = wrong.body();
        assert_eq!(body.details.unwrap().fields[0].field, "qty");
        let extra = rejected(r#"{"name":"a","qty":1,"admin":true}"#);
        assert_eq!(extra.code(), "VALIDATION_FAILED");
        assert!(!format!("{:?}", extra.body()).contains("RAHASIA"));
    }

    #[test]
    fn validate_failure_is_422_with_field_codes() {
        let error = rejected(r#"{"name":"a","qty":0}"#);
        assert_eq!(
            (error.code(), error.status().as_u16()),
            ("QTY_INVALID", 422)
        );
        assert_eq!(error.body().details.unwrap().fields[0].code, "TOO_SMALL");
    }

    #[test]
    fn content_type_detection() {
        let mut headers = HeaderMap::new();
        assert!(!is_json_content_type(&headers));
        for (value, expected) in [
            ("application/json", true),
            ("Application/JSON; charset=utf-8", true),
            ("application/problem+json", true),
            ("text/plain", false),
        ] {
            headers.insert(header::CONTENT_TYPE, value.parse().unwrap());
            assert_eq!(is_json_content_type(&headers), expected, "{value}");
        }
    }
}
