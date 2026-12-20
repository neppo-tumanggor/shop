//! Uji integrasi dengan PostgreSQL sungguhan (`#[sqlx::test]`, satu database sementara per uji)
//! dan `ManualClock` (SPEC-004 Testing Strategy).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // Kode uji (standards 2.1).

mod delivery;
mod failure;
mod lease;
mod listen;
mod retention;
mod support;
mod writer;
