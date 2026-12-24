//! Aturan murni konteks Katalog: tanpa I/O, `sqlx`, atau `axum` (SPEC-010 Requirement 1.2).

pub mod category;
pub mod events;
pub mod image;
pub mod listing;
pub mod product;
pub mod product_events;
pub mod product_plan;
pub mod product_slug;
pub mod search;
pub mod slug;
pub mod tree;
pub mod variant;

#[cfg(test)]
mod image_tests;
#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod product_tests;
