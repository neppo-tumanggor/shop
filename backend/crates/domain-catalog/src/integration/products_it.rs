//! TC-133 sampai TC-139 dan TC-142: produk, varian, gambar dengan PostgreSQL sungguhan.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use file_store::FileStore as _;
use sqlx::PgPool;
use time::Duration;

use super::products_support::{image_ref, penv, png, product_input, variant};
use crate::domain::listing::PublicFilter;
use crate::{AdminProductFilter, CatalogError, ImageType, Options, ProductPatch, VariantInput};
use shared_kernel::{ProductId, Rupiah};

#[sqlx::test(migrations = "../../migrations")]
async fn tc133_create_update_delete_product_with_events(pool: PgPool) {
    let e = penv(pool);
    let kat = e.category("Baju").await;
    let image = e.upload().await;

    let mut input = product_input("Kaos Polos", kat);
    input.variants = vec![
        VariantInput {
            options: Options::from_pairs([("Ukuran", "M")]),
            ..variant(50_000)
        },
        VariantInput {
            options: Options::from_pairs([("Ukuran", "L")]),
            ..variant(60_000)
        },
    ];
    input.images = vec![image_ref(image)];
    let created = e.catalog.products.create(e.actor, input).await.unwrap();
    assert_eq!(created.slug, "kaos-polos");
    assert_eq!(created.variants.len(), 2);
    assert!(created.variants.iter().all(|v| !v.sku.is_empty()));
    assert_eq!(created.price_min, Some(Rupiah::new(50_000).unwrap()));
    assert_eq!(created.price_max, Some(Rupiah::new(60_000).unwrap()));
    assert_eq!(created.images.len(), 1);

    let loaded = e.catalog.products.get(created.id).await.unwrap();
    assert!(loaded.same_content(&created));
    let events = e.events().await;
    assert_eq!(
        events.iter().filter(|(t, _)| t == "ProdukDiubah").count(),
        1
    );

    // Tanpa perubahan nilai: tidak menulis, tanpa event.
    let before = e.events().await.len();
    e.clock.advance(Duration::minutes(1));
    let same = e
        .catalog
        .products
        .update(e.actor, created.id, ProductPatch::default())
        .await
        .unwrap();
    assert_eq!(same.updated_at, created.updated_at);
    assert_eq!(e.events().await.len(), before);

    // Perubahan nyata: updated_at maju, tepat satu event baru.
    let renamed = e
        .catalog
        .products
        .update(
            e.actor,
            created.id,
            ProductPatch {
                name: Some("Kaos Katun".to_owned()),
                active: Some(false),
                ..ProductPatch::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(renamed.name, "Kaos Katun");
    assert_eq!(renamed.slug, "kaos-polos");
    assert!(!renamed.active);
    assert!(renamed.updated_at > created.updated_at);
    assert_eq!(e.events().await.len(), before + 1);

    e.catalog
        .products
        .delete(e.actor, created.id)
        .await
        .unwrap();
    assert!(matches!(
        e.catalog.products.get(created.id).await,
        Err(CatalogError::NotFound)
    ));
    assert!(matches!(
        e.catalog.products.delete(e.actor, created.id).await,
        Err(CatalogError::NotFound)
    ));
    assert_eq!(e.events().await.len(), before + 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc134_slug_and_sku_conflicts(pool: PgPool) {
    let e = penv(pool);
    let kat = e.category("Baju").await;
    let a = e.product("Kaos", kat).await;
    let b = e.product("Kaos", kat).await;
    assert_eq!(a.slug, "kaos");
    assert_eq!(b.slug, "kaos-2");

    let mut taken = product_input("Lain", kat);
    taken.slug = Some("kaos".to_owned());
    // Slug eksplisit yang bentrok diberi akhiran seperti slug otomatis atau ditolak; keduanya tidak boleh duplikat.
    let c = e.catalog.products.create(e.actor, taken).await;
    assert!(
        matches!(&c, Err(CatalogError::ProductSlugTaken))
            || c.as_ref().is_ok_and(|p| p.slug != "kaos"),
        "slug tidak boleh ganda: {c:?}"
    );

    let mut with_sku = product_input("Celana", kat);
    with_sku.variants = vec![VariantInput {
        sku: Some("abc-1".to_owned()),
        ..variant(1_000)
    }];
    let ok = e
        .catalog
        .products
        .create(e.actor, with_sku.clone())
        .await
        .unwrap();
    assert_eq!(ok.variants[0].sku, "ABC-1");
    with_sku.name = "Celana Lain".to_owned();
    let dup = e.catalog.products.create(e.actor, with_sku).await;
    assert!(
        matches!(&dup, Err(CatalogError::SkuTaken(skus)) if skus == &["ABC-1"]),
        "{dup:?}"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc135_gc_removes_only_expired_unreferenced_files(pool: PgPool) {
    let e = penv(pool);
    let kat = e.category("Baju").await;
    let attached = e.upload().await;
    let mut input = product_input("Kaos", kat);
    input.images = vec![image_ref(attached)];
    e.catalog.products.create(e.actor, input).await.unwrap();
    let staged_old = e.upload().await;
    e.clock.advance(Duration::hours(23));
    let staged_young = e.upload().await;

    // Belum ada yang melewati 24 jam dari unggahan pertama kecuali lewat 1 jam lagi.
    let none = e.catalog.images.gc().await.unwrap();
    assert_eq!((none.staged_removed, none.files_removed), (0, 0));

    e.clock.advance(Duration::hours(2));
    let report = e.catalog.images.gc().await.unwrap();
    assert_eq!(report.staged_removed, 1);
    assert_eq!(report.failures, 0);
    assert!(matches!(
        e.catalog.images.staged(staged_old).await,
        Err(CatalogError::NotFound)
    ));
    assert!(e.catalog.images.staged(staged_young).await.is_ok());
    assert!(e.catalog.images.serve(attached).await.is_ok());

    // Idempoten.
    let again = e.catalog.images.gc().await.unwrap();
    assert_eq!((again.staged_removed, again.files_removed), (0, 0));

    // Menghapus produk meninggalkan berkas yatim; GC menghapusnya setelah 24 jam.
    let p = e
        .catalog
        .products
        .list(AdminProductFilter::default(), None, None)
        .await
        .unwrap();
    e.catalog
        .products
        .delete(e.actor, p.items[0].id)
        .await
        .unwrap();
    assert!(matches!(
        e.catalog.images.serve(attached).await,
        Err(CatalogError::NotFound)
    ));
    e.clock.advance(Duration::hours(25));
    let orphan = e.catalog.images.gc().await.unwrap();
    assert!(orphan.files_removed >= 1);
    assert!(e.files.list("catalog/images/").await.unwrap().is_empty());
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc136_upload_validation_and_serving(pool: PgPool) {
    let e = penv(pool);
    let kat = e.category("Baju").await;

    let ok = e
        .catalog
        .images
        .upload(e.actor, png(40, 30).into())
        .await
        .unwrap();
    assert_eq!((ok.width, ok.height), (40, 30));
    assert!(ok.url.ends_with(&ok.id.to_string()));
    let _ = ImageType::Png;

    assert!(matches!(
        e.catalog
            .images
            .upload(e.actor, b"bukan gambar".to_vec().into())
            .await,
        Err(CatalogError::ImageInvalid(_))
    ));
    let big = vec![0_u8; 5 * 1024 * 1024 + 1];
    assert!(matches!(
        e.catalog.images.upload(e.actor, big.into()).await,
        Err(CatalogError::ImageTooLarge)
    ));

    // Staged tidak disajikan ke umum; setelah dilampirkan sebaliknya.
    assert!(matches!(
        e.catalog.images.serve(ok.id).await,
        Err(CatalogError::NotFound)
    ));
    let mut input = product_input("Kaos", kat);
    input.images = vec![image_ref(ok.id)];
    e.catalog.products.create(e.actor, input).await.unwrap();
    assert!(e.catalog.images.serve(ok.id).await.is_ok());
    assert!(matches!(
        e.catalog.images.staged(ok.id).await,
        Err(CatalogError::NotFound)
    ));

    // Gambar yang sudah milik produk lain tidak dapat dilampirkan lagi.
    let mut other = product_input("Lain", kat);
    other.images = vec![image_ref(ok.id)];
    assert!(matches!(
        e.catalog.products.create(e.actor, other).await,
        Err(CatalogError::ProductInvalid(_))
    ));
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc138_public_listing_visibility_sort_and_paging(pool: PgPool) {
    let e = penv(pool);
    let kat = e.category("Baju").await;
    let mut ids = Vec::new();
    for (i, price) in [30_000, 10_000, 20_000].into_iter().enumerate() {
        e.clock.advance(Duration::seconds(10));
        let mut input = product_input(&format!("Produk {i}"), kat);
        input.variants = vec![variant(price)];
        ids.push(e.catalog.products.create(e.actor, input).await.unwrap().id);
    }
    let mut hidden = product_input("Tersembunyi", kat);
    hidden.active = false;
    e.catalog.products.create(e.actor, hidden).await.unwrap();

    let all = e
        .catalog
        .products
        .public_list(PublicFilter::default(), None, None, None)
        .await
        .unwrap();
    assert_eq!(all.items.len(), 3);
    assert_eq!(all.items[0].id, ids[2], "terbaru lebih dulu");

    let asc = e
        .catalog
        .products
        .public_list(PublicFilter::default(), Some("price_asc"), Some(2), None)
        .await
        .unwrap();
    assert_eq!(
        asc.items.iter().map(|c| c.id).collect::<Vec<_>>(),
        [ids[1], ids[2]]
    );
    let cursor = asc.next_cursor.unwrap();
    let rest = e
        .catalog
        .products
        .public_list(
            PublicFilter::default(),
            Some("price_asc"),
            Some(2),
            Some(&cursor),
        )
        .await
        .unwrap();
    assert_eq!(
        rest.items.iter().map(|c| c.id).collect::<Vec<_>>(),
        [ids[0]]
    );
    assert!(rest.next_cursor.is_none());

    // Kursor milik urutan lain ditolak.
    assert!(matches!(
        e.catalog
            .products
            .public_list(
                PublicFilter::default(),
                Some("price_desc"),
                Some(2),
                Some(&cursor)
            )
            .await,
        Err(CatalogError::ProductInvalid(_))
    ));

    // Detail menurut slug; tidak aktif dan kategori nonaktif tidak tampil.
    assert!(e.catalog.products.public_by_slug("produk-0").await.is_ok());
    assert!(matches!(
        e.catalog.products.public_by_slug("tersembunyi").await,
        Err(CatalogError::NotFound)
    ));
    e.catalog
        .categories
        .update(
            e.actor,
            kat,
            crate::CategoryPatch {
                active: Some(false),
                ..crate::CategoryPatch::default()
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        e.catalog.products.public_by_slug("produk-0").await,
        Err(CatalogError::NotFound)
    ));
    let none = e
        .catalog
        .products
        .public_list(PublicFilter::default(), None, None, None)
        .await
        .unwrap();
    assert!(none.items.is_empty());
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc139_concurrent_creates_get_distinct_slugs_and_skus(pool: PgPool) {
    let e = penv(pool);
    let kat = e.category("Baju").await;
    let make = || {
        e.catalog
            .products
            .create(e.actor, product_input("Kaos", kat))
    };
    let (r1, r2, r3, r4, r5, r6) = tokio::join!(make(), make(), make(), make(), make(), make());
    let mut slugs = Vec::new();
    let mut skus = Vec::new();
    for result in [r1, r2, r3, r4, r5, r6] {
        let p = result.unwrap();
        slugs.push(p.slug);
        skus.push(p.variants[0].sku.clone());
    }
    slugs.sort();
    slugs.dedup();
    skus.sort();
    skus.dedup();
    assert_eq!((slugs.len(), skus.len()), (6, 6));
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc142_admin_list_filters_and_paging(pool: PgPool) {
    let e = penv(pool);
    let kat = e.category("Baju").await;
    for name in ["Kaos Merah", "Kaos Biru", "Celana"] {
        e.clock.advance(Duration::seconds(5));
        e.product(name, kat).await;
    }
    let page = e
        .catalog
        .products
        .list(AdminProductFilter::default(), Some(2), None)
        .await
        .unwrap();
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0].name, "Celana");
    let next = e
        .catalog
        .products
        .list(
            AdminProductFilter::default(),
            Some(2),
            page.next_cursor.as_deref(),
        )
        .await
        .unwrap();
    assert_eq!(next.items.len(), 1);

    let found = e
        .catalog
        .products
        .list(
            AdminProductFilter {
                q: Some("KAOS".to_owned()),
                ..AdminProductFilter::default()
            },
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(found.items.len(), 2);
    let wildcard = e
        .catalog
        .products
        .list(
            AdminProductFilter {
                q: Some("%".to_owned()),
                ..AdminProductFilter::default()
            },
            None,
            None,
        )
        .await
        .unwrap();
    assert!(wildcard.items.is_empty());
    assert!(matches!(
        e.catalog
            .products
            .list(AdminProductFilter::default(), Some(0), None)
            .await,
        Err(CatalogError::ProductInvalid(_))
    ));
    let _ = ProductId::new();
}
