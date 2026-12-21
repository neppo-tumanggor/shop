//! Use case katalog di atas `PostgreSQL` (SPEC-010 C2).

mod categories;
pub mod images;
pub mod products;

use std::sync::Arc;

use shared_kernel::Clock;
use sqlx::PgPool;

pub use categories::Categories;

/// Pintu masuk konteks Katalog. SPEC-011 menambahkan use case produk di struct yang sama.
#[derive(Clone)]
pub struct Catalog {
    /// Use case kategori.
    pub categories: Categories,
}

impl std::fmt::Debug for Catalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Catalog(..)")
    }
}

impl Catalog {
    /// Merakit use case dari pool dan jam.
    #[must_use]
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>) -> Self {
        Self {
            categories: Categories::new(pool, clock),
        }
    }
}
