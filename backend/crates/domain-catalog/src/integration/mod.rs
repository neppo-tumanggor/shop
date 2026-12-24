//! Uji integrasi dengan PostgreSQL sungguhan (`#[sqlx::test]`) dan `ManualClock`
//! (SPEC-010 TC-116 sampai TC-123).

#![allow(clippy::assert_is_empty)]

mod concurrency;
mod crud;
mod database;
mod events;
mod perf_it;
mod products_edge;
mod products_it;
mod products_support;
mod public;
mod rules;
mod schema_products;
mod search_it;
mod support;
mod variant_reads;
