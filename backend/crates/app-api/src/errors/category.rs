//! Pemetaan error katalog (kategori) ke `Api_Error` (SPEC-010 Error Handling, property P11).

use domain_catalog::CatalogError;

use super::{ApiError, FieldErrorBody};

impl From<CatalogError> for ApiError {
    fn from(error: CatalogError) -> Self {
        Self::from(&error)
    }
}

impl From<&CatalogError> for ApiError {
    fn from(error: &CatalogError) -> Self {
        match error {
            CatalogError::Invalid(_) => {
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
            CatalogError::ProductInvalid(paths) => Self::from_domain(error).with_fields(
                paths
                    .iter()
                    .map(|p| FieldErrorBody {
                        field: p.path.clone(),
                        code: p.code.to_owned(),
                    })
                    .collect(),
            ),
            CatalogError::ImageInvalid(reason) => {
                Self::from_domain(error).with_fields(vec![FieldErrorBody {
                    field: "file".to_owned(),
                    code: image_reason(*reason).to_owned(),
                }])
            }
            CatalogError::SkuTaken(skus) => Self::from_domain(error).with_fields(
                skus.iter()
                    .map(|_| FieldErrorBody {
                        field: "variants".to_owned(),
                        code: "SKU_TAKEN".to_owned(),
                    })
                    .take(1)
                    .collect(),
            ),
            CatalogError::VariantInUse(ids) => Self::from_domain(error).with_fields(
                ids.iter()
                    .map(|id| FieldErrorBody {
                        field: format!("variants[{id}]"),
                        code: "VARIANT_IN_USE".to_owned(),
                    })
                    .collect(),
            ),
            CatalogError::ImageTooLarge => Self::generic("PAYLOAD_TOO_LARGE"),
            CatalogError::ImageBusy => Self::generic("SERVICE_OVERLOADED").with_retry_after(5),
            CatalogError::Db(_)
            | CatalogError::Outbox(_)
            | CatalogError::Files(_)
            | CatalogError::Task(_)
            | CatalogError::Lifecycle(_) => {
                // Detail hanya di log; badan respons selalu INTERNAL_ERROR tanpa rincian.
                tracing::error!(error = %error, source = ?std::error::Error::source(error), "kesalahan internal katalog");
                Self::generic("INTERNAL_ERROR")
            }
            _ => Self::from_domain(error),
        }
    }
}

/// Alasan gambar ditolak sebagai kode kolom (tanpa detail pustaka gambar).
fn image_reason(reason: domain_catalog::ImageError) -> &'static str {
    match reason {
        domain_catalog::ImageError::Unsupported => "UNSUPPORTED_TYPE",
        domain_catalog::ImageError::Corrupt => "CORRUPT",
        domain_catalog::ImageError::TooLarge => "DIMENSIONS_TOO_LARGE",
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use shared_kernel::{FieldError, ValidationError};

    #[test]
    fn statuses_and_codes_follow_the_design_table() {
        let table: Vec<(CatalogError, u16, &str)> = vec![
            (CatalogError::NameTaken, 409, "CATEGORY_NAME_TAKEN"),
            (CatalogError::SlugTaken, 409, "CATEGORY_SLUG_TAKEN"),
            (CatalogError::ParentInvalid, 409, "CATEGORY_PARENT_INVALID"),
            (CatalogError::NotEmpty, 409, "CATEGORY_NOT_EMPTY"),
            (CatalogError::LimitReached, 409, "CATEGORY_LIMIT_REACHED"),
            (CatalogError::NotFound, 404, "NOT_FOUND"),
            (CatalogError::ProductSlugTaken, 409, "PRODUCT_SLUG_TAKEN"),
            (CatalogError::SkuTaken(vec!["A".into()]), 409, "SKU_TAKEN"),
            (
                CatalogError::VariantInUse(vec![shared_kernel::VariantId::new()]),
                409,
                "VARIANT_IN_USE",
            ),
            (
                CatalogError::ImageInvalid(domain_catalog::ImageError::Corrupt),
                422,
                "IMAGE_INVALID",
            ),
            (
                CatalogError::ImageInvalid(domain_catalog::ImageError::TooLarge),
                422,
                "IMAGE_INVALID",
            ),
            (
                CatalogError::ImageInvalid(domain_catalog::ImageError::Unsupported),
                422,
                "IMAGE_INVALID",
            ),
            (CatalogError::ImageTooLarge, 413, "PAYLOAD_TOO_LARGE"),
            (CatalogError::ImageBusy, 503, "SERVICE_OVERLOADED"),
            (
                CatalogError::Files(file_store::FileStoreError::NotFound),
                500,
                "INTERNAL_ERROR",
            ),
            (
                CatalogError::Db(sqlx::Error::PoolClosed),
                500,
                "INTERNAL_ERROR",
            ),
            (
                CatalogError::Outbox(outbox::OutboxError::EventTypeInvalid),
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
    fn validation_errors_carry_field_names_only() {
        let invalid = CatalogError::Invalid(ValidationError::new(
            "VALIDATION_FAILED",
            vec![FieldError {
                field: "parent_id",
                code: "NOT_FOUND",
            }],
        ));
        let api = ApiError::from(invalid);
        assert_eq!(
            (api.status().as_u16(), api.code()),
            (422, "VALIDATION_FAILED")
        );
        let fields = api.body().details.unwrap().fields;
        assert_eq!(
            (fields[0].field.as_str(), fields[0].code.as_str()),
            ("parent_id", "NOT_FOUND")
        );
    }

    #[test]
    fn every_category_code_has_a_catalog_message() {
        for code in [
            "CATEGORY_NAME_TAKEN",
            "CATEGORY_SLUG_TAKEN",
            "CATEGORY_PARENT_INVALID",
            "CATEGORY_NOT_EMPTY",
            "CATEGORY_LIMIT_REACHED",
            "PRODUCT_SLUG_TAKEN",
            "SKU_TAKEN",
            "IMAGE_INVALID",
        ] {
            assert!(
                super::super::catalog::message_for_code(code).is_some(),
                "{code}"
            );
        }
    }
}
