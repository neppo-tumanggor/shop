//! Konteks Akses admin: pengguna, peran, izin, TOTP, sesi (SPEC-006).
//!
//! - [`domain`]: aturan murni (peran dan izin, kebijakan kata sandi, TOTP, Session, Throttle,
//!   invarian Pemilik terakhir, payload event);
//! - `application`: use case di atas PostgreSQL (login dua langkah, Session, pengguna, profil);
//! - `infrastructure`: `SQLx`, `Argon2id`, dan enkripsi rahasia.

pub mod application;
pub mod domain;
mod error;
pub mod infrastructure;

pub use error::AccessError;

pub use application::{
    AccessSettings, AdminAccess, AuthContext, ClientInfo, CreateUser, LoginOutcome, MeView,
    PurgeReport, SignedIn, TotpEnrollment, UserPage,
};
pub use domain::admin_user::{AdminUser, Change, TotpState};
pub use domain::role::{Permission, Principal, Role, authorize, permissions_of};
pub use domain::session::SecretToken;
pub use infrastructure::password_hasher::Argon2Hasher;
pub use secret_box::SecretBox;

#[cfg(test)]
mod integration;
