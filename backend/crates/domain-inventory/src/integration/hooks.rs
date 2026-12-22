//! TC-155: `VariantLifecycle` dengan `Products` sungguhan.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use std::sync::Arc;

use domain_catalog::{
    Catalog, CatalogError, NewCategory, NewProduct, Options, Product, ProductPatch, VariantInput,
};
use file_store::MemoryFileStore;
use shared_kernel::{AdminUserId, CategoryId, ManualClock, OrderId, Rupiah, VariantId};
use sqlx::PgPool;

use super::support::{Env, env, row, t0};

struct Hooked {
    e: Env,
    catalog: Catalog,
    admin: AdminUserId,
}

fn hooked(pool: PgPool) -> Hooked {
    let e = env(pool.clone());
    let clock = ManualClock::at(t0());
    let catalog = Catalog::new(
        pool,
        Arc::new(clock.clone()),
        Arc::new(MemoryFileStore::new(Arc::new(clock))),
        Arc::new(e.inv.clone()),
    );
    Hooked {
        e,
        catalog,
        admin: AdminUserId::new(),
    }
}

fn input(id: Option<VariantId>, color: &str) -> VariantInput {
    VariantInput {
        id,
        sku: None,
        options: Options::from_pairs([("Warna", color)]),
        price: Rupiah::new(10_000).unwrap(),
        weight_gram: 100,
        active: true,
    }
}

impl Hooked {
    async fn category(&self) -> CategoryId {
        self.catalog
            .categories
            .create(
                self.admin,
                NewCategory {
                    name: "Baju".into(),
                    slug: None,
                    description: None,
                    parent_id: None,
                    active: true,
                },
            )
            .await
            .unwrap()
            .category
            .id
    }

    async fn product(&self, colors: &[&str]) -> Product {
        let category = self.category().await;
        self.catalog
            .products
            .create(
                self.admin,
                NewProduct {
                    name: "Kaos".into(),
                    category_id: category,
                    slug: None,
                    description: None,
                    active: true,
                    variants: colors.iter().map(|c| input(None, c)).collect(),
                    images: vec![],
                },
            )
            .await
            .unwrap()
    }

    async fn stock_count(&self) -> i64 {
        sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM inventory_stock")
            .fetch_one(&self.e.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc155_new_variants_get_zero_stock_in_the_same_transaction(pool: PgPool) {
    let h = hooked(pool);
    let product = h.product(&["Hitam", "Putih", "Merah"]).await;
    assert_eq!(h.stock_count().await, 3);
    for v in &product.variants {
        assert_eq!(h.e.numbers(v.id).await, (0, 0, 0));
    }
    let moves =
        h.e.inv
            .movements(product.variants[0].id, None, None)
            .await
            .unwrap();
    assert_eq!(moves.items.len(), 1);
    assert_eq!(moves.items[0].movement.kind.as_str(), "initial");
    // Menambah varian lewat PATCH daftar lengkap.
    let mut variants: Vec<VariantInput> = product
        .variants
        .iter()
        .map(|v| input(Some(v.id), &v.options.0[0].value))
        .collect();
    variants.push(input(None, "Biru"));
    let updated = h
        .catalog
        .products
        .update(
            h.admin,
            product.id,
            ProductPatch {
                variants: Some(variants),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(updated.variants.len(), 4);
    assert_eq!(h.stock_count().await, 4);
    h.e.assert_conserved().await;
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc155_removal_is_blocked_by_open_reservations_and_cleans_up_otherwise(pool: PgPool) {
    let h = hooked(pool);
    let product = h.product(&["Hitam", "Putih"]).await;
    let (keep, drop) = (product.variants[0].id, product.variants[1].id);
    h.e.adjust(drop, 8).await;
    let order = OrderId::new();
    h.e.reserve(order, &[row(drop, 3)]).await.unwrap();
    // Menghapus varian yang ditahan: 409, tanpa perubahan.
    let only_keep = vec![input(Some(keep), "Hitam")];
    let err = h
        .catalog
        .products
        .update(
            h.admin,
            product.id,
            ProductPatch {
                variants: Some(only_keep.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CatalogError::VariantInUse(ids) if ids == [drop]));
    assert_eq!(
        h.catalog
            .products
            .get(product.id)
            .await
            .unwrap()
            .variants
            .len(),
        2
    );
    assert_eq!(h.e.numbers(drop).await, (8, 3, 5));
    // Menghapus produk juga ditolak.
    assert!(matches!(
        h.catalog.products.delete(h.admin, product.id).await,
        Err(CatalogError::VariantInUse(_))
    ));
    // Setelah dilepas, penghapusan berhasil: stok hilang, mutasi `removed` mencatat sisa.
    h.e.release(order).await.unwrap();
    h.catalog
        .products
        .update(
            h.admin,
            product.id,
            ProductPatch {
                variants: Some(only_keep),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(h.stock_count().await, 1);
    let last = sqlx::query!("SELECT kind, delta_on_hand, on_hand_after FROM inventory_movements WHERE variant_id = $1 ORDER BY id DESC LIMIT 1", drop.as_uuid())
        .fetch_one(&h.e.pool)
        .await
        .unwrap();
    assert_eq!(
        (last.kind.as_str(), last.delta_on_hand, last.on_hand_after),
        ("removed", -8, 0)
    );
    let history = sqlx::query_scalar!(
        "SELECT status FROM inventory_reservations WHERE order_id = $1",
        order.as_uuid()
    )
    .fetch_all(&h.e.pool)
    .await
    .unwrap();
    assert_eq!(
        history,
        ["released"],
        "reservasi lama tetap sebagai catatan"
    );
    h.catalog
        .products
        .delete(h.admin, product.id)
        .await
        .unwrap();
    assert_eq!(h.stock_count().await, 0);
    h.e.assert_conserved().await;
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc155_a_failing_hook_cancels_the_product_write(pool: PgPool) {
    let h = hooked(pool);
    sqlx::query!("ALTER TABLE inventory_stock RENAME TO inventory_stock_gone")
        .execute(&h.e.pool)
        .await
        .unwrap();
    let category = h.category().await;
    let err = h
        .catalog
        .products
        .create(
            h.admin,
            NewProduct {
                name: "Gagal".into(),
                category_id: category,
                slug: None,
                description: None,
                active: true,
                variants: vec![input(None, "Hitam")],
                images: vec![],
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(err, CatalogError::Lifecycle(_)), "{err:?}");
    let products = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM catalog_products")
        .fetch_one(&h.e.pool)
        .await
        .unwrap();
    let variants = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM catalog_variants")
        .fetch_one(&h.e.pool)
        .await
        .unwrap();
    assert_eq!((products, variants), (0, 0));
}
