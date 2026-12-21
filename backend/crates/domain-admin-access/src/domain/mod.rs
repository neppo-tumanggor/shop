//! Domain murni: tanpa `sqlx`, `axum`, atau I/O async (SPEC-006 Requirement 1.2).

pub mod admin_user;
pub mod events;
pub mod password;
pub mod role;
pub mod session;
pub mod throttle;
pub mod totp;
