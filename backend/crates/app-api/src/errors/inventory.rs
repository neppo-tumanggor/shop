//! Pemetaan error inventori ke `Api_Error` (SPEC-012 Error Handling).

use domain_inventory::InventoryError;

use super::{ApiError, FieldErrorBody};

impl From<InventoryError> for ApiError {
    fn from(error: InventoryError) -> Self {
        Self::from(&error)
    }
}

fn variant_fields(
    ids: impl Iterator<Item = shared_kernel::VariantId>,
    code: &str,
) -> Vec<FieldErrorBody> {
    ids.map(|id| FieldErrorBody {
        field: format!("variants[{id}]"),
        code: code.to_owned(),
    })
    .collect()
}

impl From<&InventoryError> for ApiError {
    fn from(error: &InventoryError) -> Self {
        match error {
            InventoryError::Validation(issues) => Self::from_domain(error).with_fields(
                issues
                    .iter()
                    .map(|i| FieldErrorBody {
                        field: i.path.clone(),
                        code: i.code.to_owned(),
                    })
                    .collect(),
            ),
            InventoryError::InsufficientStock(shortages) => Self::from_domain(error).with_fields(
                variant_fields(shortages.iter().map(|s| s.variant_id), "INSUFFICIENT_STOCK"),
            ),
            InventoryError::StockBelowReserved(ids) => Self::from_domain(error)
                .with_fields(variant_fields(ids.iter().copied(), "STOCK_BELOW_RESERVED")),
            InventoryError::ReservationMismatch
            | InventoryError::Inconsistent(_)
            | InventoryError::Db(_)
            | InventoryError::Outbox(_) => {
                // Detail hanya di log; badan respons selalu INTERNAL_ERROR tanpa rincian.
                tracing::error!(error = %error, source = ?std::error::Error::source(error), "kesalahan internal inventori");
                Self::generic("INTERNAL_ERROR")
            }
            _ => Self::from_domain(error),
        }
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use domain_inventory::{FieldIssue, Shortage};
    use shared_kernel::VariantId;

    use super::*;

    #[test]
    fn statuses_and_codes_follow_the_design_table() {
        let v = VariantId::new();
        let table: Vec<(InventoryError, u16, &str)> = vec![
            (
                InventoryError::Validation(vec![FieldIssue::new("items[0].delta", "INVALID")]),
                422,
                "VALIDATION_FAILED",
            ),
            (
                InventoryError::InsufficientStock(vec![Shortage {
                    variant_id: v,
                    requested: 2,
                    available: 1,
                }]),
                409,
                "INSUFFICIENT_STOCK",
            ),
            (
                InventoryError::StockBelowReserved(vec![v]),
                409,
                "STOCK_BELOW_RESERVED",
            ),
            (InventoryError::ReservationState, 409, "CONFLICT"),
            (InventoryError::NoReservation, 409, "CONFLICT"),
            (InventoryError::NotFound, 404, "NOT_FOUND"),
            (InventoryError::ReservationMismatch, 500, "INTERNAL_ERROR"),
            (InventoryError::Inconsistent(v), 500, "INTERNAL_ERROR"),
            (
                InventoryError::Db(sqlx::Error::PoolClosed),
                500,
                "INTERNAL_ERROR",
            ),
            (
                InventoryError::Outbox(outbox::OutboxError::EventTypeInvalid),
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
    fn details_name_the_variants_and_fields() {
        let v = VariantId::new();
        let api = ApiError::from(InventoryError::StockBelowReserved(vec![v]));
        let body = api.body();
        let fields = body.details.unwrap().fields;
        assert_eq!(fields[0].field, format!("variants[{v}]"));
        assert_eq!(fields[0].code, "STOCK_BELOW_RESERVED");
        let api = ApiError::from(InventoryError::Validation(vec![FieldIssue::new(
            "items[2].delta",
            "OUT_OF_RANGE",
        )]));
        assert_eq!(
            api.body().details.unwrap().fields[0].field,
            "items[2].delta"
        );
    }
}
