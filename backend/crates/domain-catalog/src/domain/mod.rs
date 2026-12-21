//! Aturan murni konteks Katalog: tanpa I/O, `sqlx`, atau `axum` (SPEC-010 Requirement 1.2).

pub mod category;
pub mod events;
pub mod slug;
pub mod tree;

#[cfg(test)]
mod model_tests;
