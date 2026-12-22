//! Use case katalog di atas `PostgreSQL` (SPEC-010 C2).

mod categories;
mod images;
mod lifecycle;
mod products;

use std::sync::Arc;

use file_store::FileStore;
use shared_kernel::Clock;
use sqlx::PgPool;

pub use categories::Categories;
pub use images::{GcReport, ImageMeta, Images, StagedUpload};
pub use lifecycle::{NoopVariantLifecycle, VariantLifecycle, VariantLifecycleError};
pub use products::Products;

/// Pintu masuk konteks Katalog. SPEC-011 menambahkan use case produk di struct yang sama.
#[derive(Clone)]
pub struct Catalog {
    /// Use case kategori.
    pub categories: Categories,
    /// Use case produk.
    pub products: Products,
    /// Use case gambar.
    pub images: Images,
}

impl std::fmt::Debug for Catalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Catalog(..)")
    }
}

impl Catalog {
    /// Merakit use case dari pool, jam, dan penyimpanan berkas.
    #[must_use]
    pub fn new(
        pool: PgPool,
        clock: Arc<dyn Clock>,
        files: Arc<dyn FileStore>,
        lifecycle: Arc<dyn VariantLifecycle>,
    ) -> Self {
        Self {
            categories: Categories::new(pool.clone(), Arc::clone(&clock)),
            products: Products::new(pool.clone(), Arc::clone(&clock), lifecycle),
            images: Images::new(pool, clock, files),
        }
    }
}
