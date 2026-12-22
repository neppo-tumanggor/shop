//! Aturan murni konteks Inventori: tanpa I/O, `sqlx`, atau `axum` (SPEC-012 Requirement 1.3).
//!
//! Setiap keputusan berupa fungsi `plan_*` yang menerima keadaan terkunci dan mengembalikan
//! rencana; lapisan infrastruktur hanya menerapkan rencana itu.

pub mod events;
pub mod movement;
pub mod quantity;
pub mod reservation;
pub mod reserve_plan;
pub mod stock;

#[cfg(test)]
mod model_tests;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod ref_model;
