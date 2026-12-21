//! TC-140 (P14) dan TC-118 diperluas: basis data menjaga aturan produk sendiri (SPEC-011 R14).
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use sqlx::PgPool;
use uuid::Uuid;

use super::support::env;
use crate::CatalogError;

const NOW: &str = "2026-12-21T08:00:00Z";

async fn insert_product(
    pool: &PgPool,
    category: Uuid,
    slug: &str,
    price: (Option<i64>, Option<i64>),
) -> Result<Uuid, sqlx::Error> {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO catalog_products
            (id, category_id, name, slug, price_min, price_max, created_at, updated_at)
         VALUES ($1, $2, 'Kaos', $3, $4, $5, $6::timestamptz, $6::timestamptz)",
    )
    .bind(id)
    .bind(category)
    .bind(slug)
    .bind(price.0)
    .bind(price.1)
    .bind(NOW)
    .execute(pool)
    .await?;
    Ok(id)
}

async fn insert_variant(
    pool: &PgPool,
    product: Uuid,
    sku: &str,
    key: &str,
    price: i64,
    weight: i32,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO catalog_variants
            (id, product_id, sku, options, options_key, label, price, weight_gram, position,
             created_at, updated_at)
         VALUES ($1, $2, $3, '[]'::jsonb, $4, 'Standar', $5, $6, 0, $7::timestamptz, $7::timestamptz)",
    )
    .bind(Uuid::now_v7())
    .bind(product)
    .bind(sku)
    .bind(key)
    .bind(price)
    .bind(weight)
    .bind(NOW)
    .execute(pool)
    .await
    .map(|_| ())
}

async fn insert_image(
    pool: &PgPool,
    product: Option<Uuid>,
    position: Option<i32>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO catalog_images
            (id, product_id, position, content_type, file_key, width, height, bytes, uploaded_by,
             created_at)
         VALUES ($1, $2, $3, 'image/jpeg', 'catalog/images/x.jpg', 10, 10, 100, $4, $5::timestamptz)",
    )
    .bind(Uuid::now_v7())
    .bind(product)
    .bind(position)
    .bind(Uuid::now_v7())
    .bind(NOW)
    .execute(pool)
    .await
    .map(|_| ())
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc118_category_with_products_cannot_be_deleted(pool: PgPool) {
    let e = env(pool);
    let a = e.add("A", None).await.category.id;
    insert_product(&e.pool, a.as_uuid(), "kaos", (None, None))
        .await
        .unwrap();
    assert!(matches!(
        e.categories.delete(e.actor, a).await,
        Err(CatalogError::NotEmpty)
    ));
    assert_eq!(e.names().await, ["A"]);
    assert_eq!(e.event_count().await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc140_product_constraints(pool: PgPool) {
    let e = env(pool);
    let cat = e.add("A", None).await.category.id.as_uuid();
    let p = &e.pool;
    // Kunci asing: kategori harus ada.
    assert!(
        insert_product(p, Uuid::now_v7(), "tanpa-kategori", (None, None))
            .await
            .is_err()
    );
    // Pola dan panjang slug.
    for bad in [
        "",
        "Kaos",
        "kaos--polos",
        "-kaos",
        "kaos-",
        "kaos polos",
        &"a".repeat(81),
    ] {
        assert!(
            insert_product(p, cat, bad, (None, None)).await.is_err(),
            "{bad:?}"
        );
    }
    // Rentang harga: min harus ada bersama max, min > 0, min <= max.
    assert!(
        insert_product(p, cat, "a1", (Some(0), Some(10)))
            .await
            .is_err()
    );
    assert!(
        insert_product(p, cat, "a2", (Some(20), Some(10)))
            .await
            .is_err()
    );
    assert!(
        insert_product(p, cat, "a3", (Some(10), None))
            .await
            .is_err()
    );
    assert!(
        insert_product(p, cat, "a4", (None, Some(10)))
            .await
            .is_err()
    );
    let ok = insert_product(p, cat, "kaos", (Some(10), Some(20)))
        .await
        .unwrap();
    // Slug ganda.
    assert!(insert_product(p, cat, "kaos", (None, None)).await.is_err());
    // Nama kosong atau berspasi di tepi.
    for name in ["", " Kaos"] {
        let result = sqlx::query(
            "INSERT INTO catalog_products (id, category_id, name, slug, created_at, updated_at)
             VALUES ($1, $2, $3, 'nama-salah', $4::timestamptz, $4::timestamptz)",
        )
        .bind(Uuid::now_v7())
        .bind(cat)
        .bind(name)
        .bind(NOW)
        .execute(p)
        .await;
        assert!(result.is_err(), "{name:?}");
    }

    // Opsi harus berupa larik (urutan pilihan dijaga), bukan objek.
    let object_options = sqlx::query(
        "INSERT INTO catalog_variants
            (id, product_id, sku, options, options_key, label, price, weight_gram, position,
             created_at, updated_at)
         VALUES ($1, $2, 'OBJ-1', '{}'::jsonb, 'o', 'Standar', 100, 100, 0,
                 $3::timestamptz, $3::timestamptz)",
    )
    .bind(Uuid::now_v7())
    .bind(ok)
    .bind(NOW)
    .execute(p)
    .await;
    assert!(object_options.is_err());

    // Varian: SKU berpola, harga, berat, SKU ganda, kombinasi opsi ganda.
    for bad in ["kaos-1", "-KAOS", "", "KAOS 1", &"K".repeat(41)] {
        assert!(
            insert_variant(p, ok, bad, "k1", 100, 100).await.is_err(),
            "{bad:?}"
        );
    }
    assert!(insert_variant(p, ok, "KAOS-1", "k1", 0, 100).await.is_err());
    assert!(
        insert_variant(p, ok, "KAOS-1", "k1", -5, 100)
            .await
            .is_err()
    );
    assert!(insert_variant(p, ok, "KAOS-1", "k1", 100, 0).await.is_err());
    assert!(
        insert_variant(p, ok, "KAOS-1", "k1", 100, 100_001)
            .await
            .is_err()
    );
    insert_variant(p, ok, "KAOS-1", "k1", 100, 100)
        .await
        .unwrap();
    assert!(
        insert_variant(p, ok, "KAOS-1", "k2", 100, 100)
            .await
            .is_err()
    );
    assert!(
        insert_variant(p, ok, "KAOS-2", "k1", 100, 100)
            .await
            .is_err()
    );
    insert_variant(p, ok, "KAOS-2", "k2", 100, 100)
        .await
        .unwrap();
    let other = insert_product(p, cat, "kemeja", (None, None))
        .await
        .unwrap();
    // Kombinasi opsi yang sama boleh di produk lain, SKU tidak.
    insert_variant(p, other, "KEMEJA-1", "k1", 100, 100)
        .await
        .unwrap();
    assert!(
        insert_variant(p, other, "KAOS-1", "k9", 100, 100)
            .await
            .is_err()
    );

    // Gambar: Staged (tanpa produk dan posisi) atau terlampir (keduanya); posisi unik.
    insert_image(p, None, None).await.unwrap();
    assert!(insert_image(p, None, Some(0)).await.is_err());
    assert!(insert_image(p, Some(ok), None).await.is_err());
    assert!(insert_image(p, Some(ok), Some(-1)).await.is_err());
    insert_image(p, Some(ok), Some(0)).await.unwrap();
    assert!(insert_image(p, Some(ok), Some(0)).await.is_err());
    insert_image(p, Some(ok), Some(1)).await.unwrap();

    // Hapus produk menghapus varian dan gambarnya (CASCADE); Staged_Image tidak terpengaruh.
    sqlx::query("DELETE FROM catalog_products WHERE id = $1")
        .bind(ok)
        .execute(p)
        .await
        .unwrap();
    let variants: i64 =
        sqlx::query_scalar("SELECT count(*) FROM catalog_variants WHERE product_id = $1")
            .bind(ok)
            .fetch_one(p)
            .await
            .unwrap();
    let images: i64 = sqlx::query_scalar("SELECT count(*) FROM catalog_images")
        .fetch_one(p)
        .await
        .unwrap();
    assert_eq!((variants, images), (0, 1));
}
