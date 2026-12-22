//! Keadaan bersama yang diberikan ke semua handler (SPEC-005 design, `state.rs`).

use std::sync::Arc;

use domain_catalog::{Catalog, VariantLifecycle};
use domain_inventory::Inventory;
use file_store::FileStore;
use shared_kernel::Clock;
use sqlx::PgPool;

use crate::auth::AdminRuntime;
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
    /// Akses admin: use case dan asal publik toko (SPEC-006).
    pub admin: Arc<AdminRuntime>,
    /// Use case katalog: kategori (SPEC-010), produk dan gambar (SPEC-011).
    pub catalog: Arc<Catalog>,
    /// Use case inventori: stok, reservasi, penyesuaian (SPEC-012).
    pub inventory: Arc<Inventory>,
}

impl AppState {
    /// Membuat keadaan baru dengan statistik dan siklus hidup segar.
    #[must_use]
    pub fn new(
        pool: PgPool,
        clock: Arc<dyn Clock>,
        admin: AdminRuntime,
        files: Arc<dyn FileStore>,
    ) -> Self {
        // Inventori mengimplementasikan hook siklus hidup varian milik Katalog (SPEC-012 C3).
        let inventory = Arc::new(Inventory::new(pool.clone(), Arc::clone(&clock)));
        let catalog = Catalog::new(
            pool.clone(),
            Arc::clone(&clock),
            files,
            Arc::clone(&inventory) as Arc<dyn VariantLifecycle>,
        );
        Self {
            pool,
            clock,
            stats: Arc::new(Stats::default()),
            lifecycle: Arc::new(Lifecycle::default()),
            admin: Arc::new(admin),
            catalog: Arc::new(catalog),
            inventory,
        }
    }
}
