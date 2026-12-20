//! Keadaan bersama yang diberikan ke semua handler (SPEC-005 design, `state.rs`).

use std::sync::Arc;

use shared_kernel::Clock;
use sqlx::PgPool;

use crate::lifecycle::Lifecycle;
use crate::stats::Stats;

/// Keadaan aplikasi; murah untuk di-`clone`.
#[derive(Clone)]
pub struct AppState {
    /// Pool PostgreSQL milik API.
    pub pool: PgPool,
    /// Sumber waktu (BR-009).
    pub clock: Arc<dyn Clock>,
    /// Penghitung statistik.
    pub stats: Arc<Stats>,
    /// Penanda siklus hidup (shutdown).
    pub lifecycle: Arc<Lifecycle>,
}

impl AppState {
    /// Membuat keadaan baru dengan statistik dan siklus hidup segar.
    #[must_use]
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>) -> Self {
        Self {
            pool,
            clock,
            stats: Arc::new(Stats::default()),
            lifecycle: Arc::new(Lifecycle::default()),
        }
    }
}
