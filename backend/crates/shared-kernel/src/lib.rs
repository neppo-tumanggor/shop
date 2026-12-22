//! Tipe dasar bersama (Rupiah, ID, Clock, alamat, error, paginasi).
//!
//! Crate ini murni (tanpa I/O) dan tidak bergantung pada crate internal mana pun
//! (`context-map.md` R19, SPEC-002). Setiap tipe menjaga invariannya saat dibuat.

mod address;
mod clock;
mod error;
mod ids;
mod money;
mod pagination;
mod text;

pub use address::{Address, AddressInput, Phone, PostalCode, RegionKey};
pub use clock::{Clock, ManualClock, SystemClock, Timestamp, to_jakarta};
pub use error::{DomainError, ErrorKind, FieldError, ValidationError};
pub use ids::{
    AddressId, AdminUserId, AuditEntryId, CartId, CategoryId, CouponId, CustomerId, EventId,
    IdError, ImageId, OrderId, PaymentId, ProductId, ShipmentId, ShippingRateId, VariantId,
};
pub use money::{BasisPoints, MoneyError, Rupiah};
pub use pagination::{Cursor, Page, PageRequest, PaginationError};
pub use text::{NonEmptyString, TextError};
