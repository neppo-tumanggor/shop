//! Kegagalan use case Inventori dengan kode stabil (SPEC-012 Error Handling).
//!
//! Pesan `Display` tidak memuat catatan admin atau data masukan lain.

use shared_kernel::{DomainError, ErrorKind, VariantId};

use crate::domain::quantity::FieldIssue;
use crate::domain::reservation::ReservationError;
use crate::domain::reserve_plan::{ReserveError, Shortage};
use crate::domain::stock::AdjustError;

/// Semua kegagalan use case inventori.
#[derive(Debug, thiserror::Error)]
pub enum InventoryError {
    /// Masukan tidak sah (kesalahan per kolom dengan jalur lengkap).
    #[error("masukan tidak sah")]
    Validation(Vec<FieldIssue>),
    /// Stok kurang untuk satu atau lebih varian; berisi semua kekurangan.
    #[error("stok tidak mencukupi")]
    InsufficientStock(Vec<Shortage>),
    /// `order_id` sama dengan himpunan baris berbeda (bug pemanggil).
    #[error("reservasi pesanan tidak cocok")]
    ReservationMismatch,
    /// Status reservasi tidak sah untuk operasi.
    #[error("status reservasi tidak sah untuk operasi")]
    ReservationState,
    /// Pesanan tidak punya reservasi.
    #[error("pesanan tidak punya reservasi")]
    NoReservation,
    /// Penyesuaian membuat stok lebih kecil dari yang ditahan; berisi varian penyebab.
    #[error("stok lebih kecil dari yang ditahan")]
    StockBelowReserved(Vec<VariantId>),
    /// Stok tidak ditemukan.
    #[error("stok tidak ditemukan")]
    NotFound,
    /// Stok tidak konsisten dengan reservasi; hanya untuk log.
    #[error("stok tidak konsisten")]
    Inconsistent(VariantId),
    /// Kesalahan database; detail hanya untuk log.
    #[error("kesalahan database")]
    Db(#[source] sqlx::Error),
    /// Kesalahan penulisan event outbox.
    #[error("kesalahan penulisan event")]
    Outbox(#[source] outbox::OutboxError),
}

impl From<sqlx::Error> for InventoryError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(error)
    }
}

impl From<outbox::OutboxError> for InventoryError {
    fn from(error: outbox::OutboxError) -> Self {
        Self::Outbox(error)
    }
}

impl From<AdjustError> for InventoryError {
    fn from(error: AdjustError) -> Self {
        match error {
            AdjustError::Invalid(issues) => Self::Validation(issues),
            AdjustError::BelowReserved(ids) => Self::StockBelowReserved(ids),
        }
    }
}

impl From<ReserveError> for InventoryError {
    fn from(error: ReserveError) -> Self {
        match error {
            ReserveError::InsufficientStock(shortages) => Self::InsufficientStock(shortages),
            ReserveError::ReservationMismatch => Self::ReservationMismatch,
            ReserveError::ReservationState => Self::ReservationState,
        }
    }
}

impl From<ReservationError> for InventoryError {
    fn from(error: ReservationError) -> Self {
        match error {
            ReservationError::NoReservation => Self::NoReservation,
            ReservationError::ReservationState => Self::ReservationState,
            ReservationError::Inconsistent(id) => Self::Inconsistent(id),
        }
    }
}

impl DomainError for InventoryError {
    fn code(&self) -> &'static str {
        match self {
            Self::Validation(_) => "VALIDATION_FAILED",
            Self::InsufficientStock(_) => "INSUFFICIENT_STOCK",
            Self::StockBelowReserved(_) => "STOCK_BELOW_RESERVED",
            Self::ReservationState | Self::NoReservation => "CONFLICT",
            Self::NotFound => "NOT_FOUND",
            Self::ReservationMismatch | Self::Inconsistent(_) | Self::Db(_) | Self::Outbox(_) => {
                "INTERNAL_ERROR"
            }
        }
    }

    fn kind(&self) -> ErrorKind {
        match self {
            Self::Validation(_) => ErrorKind::Validation,
            Self::InsufficientStock(_)
            | Self::StockBelowReserved(_)
            | Self::ReservationState
            | Self::NoReservation => ErrorKind::Conflict,
            Self::NotFound => ErrorKind::NotFound,
            Self::ReservationMismatch | Self::Inconsistent(_) | Self::Db(_) | Self::Outbox(_) => {
                ErrorKind::Internal
            }
        }
    }
}
