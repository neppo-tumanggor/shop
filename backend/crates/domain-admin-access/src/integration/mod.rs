//! Uji integrasi dengan PostgreSQL sungguhan (`#[sqlx::test]`, satu database sementara per uji),
//! `ManualClock`, dan hasher Argon2id berparameter ringan (SPEC-006 Testing Strategy).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // Kode uji (standards 2.1).

mod events;
mod flows;
mod maintenance;
mod support;
mod throttle;
mod users;
