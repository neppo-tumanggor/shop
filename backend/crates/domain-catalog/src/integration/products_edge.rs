//! Kasus tepi produk dan gambar: kegagalan berkas dan basis data, kursor, dan pemetaan error.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use std::sync::Arc;

use file_store::{FileKey, FileStore as _, FileStoreError};
use sqlx::PgPool;
use time::Duration;
use tokio::sync::Semaphore;

use super::products_support::{image_ref, penv, png, product_input, variant};
use crate::domain::listing::PublicFilter;
use crate::{CatalogError, Images, ProductError, ProductPatch};

#[sqlx::test(migrations = "../../migrations")]
async fn upload_fails_closed_when_the_gate_is_closed_or_the_database_is_gone(pool: PgPool) {
    let e = penv(pool.clone());
    let gate = Arc::new(Semaphore::new(1));
    let images = Images::with_gate(
        pool.clone(),
        Arc::new(e.clock.clone()),
        e.files.clone(),
        Arc::clone(&gate),
    );
    gate.close();
    let busy = images.upload(e.actor, png(10, 10).into()).await;
    assert!(matches!(busy, Err(CatalogError::ImageBusy)), "{busy:?}");

    // Basis data tidak tersedia: berkas yang sudah ditulis dihapus lagi (upaya terbaik).
    let images = Images::new(pool.clone(), Arc::new(e.clock.clone()), e.files.clone());
    pool.close().await;
    let failed = images.upload(e.actor, png(10, 10).into()).await;
    assert!(matches!(failed, Err(CatalogError::Db(_))), "{failed:?}");
    assert!(e.files.list("catalog/images/").await.unwrap().is_empty());
}

#[sqlx::test(migrations = "../../migrations")]
async fn serving_a_row_whose_file_vanished_is_not_found_and_gc_counts_bad_keys(pool: PgPool) {
    let e = penv(pool.clone());
    let kat = e.category("Baju").await;
    let image = e.upload().await;
    let mut input = product_input("Kaos", kat);
    input.images = vec![image_ref(image)];
    e.catalog.products.create(e.actor, input).await.unwrap();
    let key: String = sqlx::query_scalar!("SELECT file_key FROM catalog_images")
        .fetch_one(&pool)
        .await
        .unwrap();
    e.files.delete(&FileKey::new(&key).unwrap()).await.unwrap();
    assert!(matches!(
        e.catalog.images.serve(image).await,
        Err(CatalogError::NotFound)
    ));

    // Baris Staged_Image kedaluwarsa dengan kunci tak sah: dihitung gagal, tidak menghentikan GC.
    sqlx::query(
        "INSERT INTO catalog_images (id, content_type, file_key, width, height, bytes, uploaded_by, created_at)
         VALUES ($1, 'image/png', '../bukan-kunci', 10, 10, 10, $2, $3::timestamptz)",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(uuid::Uuid::now_v7())
    .bind("2026-12-20T00:00:00Z")
    .execute(&pool)
    .await
    .unwrap();
    let report = e.catalog.images.gc().await.unwrap();
    assert_eq!((report.staged_removed, report.failures), (1, 1));
    assert!(e.catalog.images.check_storage().await.is_ok());
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_rejects_an_invalid_slug_and_limits_are_checked(pool: PgPool) {
    let e = penv(pool);
    let kat = e.category("Baju").await;
    let p = e.product("Kaos", kat).await;
    let same = e
        .catalog
        .products
        .update(
            e.actor,
            p.id,
            ProductPatch {
                slug: Some("SLUG TAK SAH".to_owned()),
                ..ProductPatch::default()
            },
        )
        .await;
    // Slug tak sah tidak dipakai sebagai dasar; aturan domain menolaknya sebagai kolom `slug`.
    assert!(
        matches!(&same, Err(CatalogError::ProductInvalid(paths)) if paths.iter().any(|x| x.path == "slug")),
        "{same:?}"
    );
    assert!(
        e.catalog
            .products
            .public_list(PublicFilter::default(), Some("newest"), None, None)
            .await
            .is_ok()
    );
    for limit in [Some(0), Some(61)] {
        assert!(matches!(
            e.catalog
                .products
                .public_list(PublicFilter::default(), None, limit, None)
                .await,
            Err(CatalogError::ProductInvalid(_))
        ));
    }
    assert!(matches!(
        e.catalog
            .products
            .public_list(PublicFilter::default(), Some("acak"), None, None)
            .await,
        Err(CatalogError::ProductInvalid(_))
    ));
    assert!(format!("{:?}", e.catalog.products).contains("Products"));
    assert!(format!("{:?}", e.catalog.images).contains("Images"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn public_listing_covers_price_desc_categories_and_ancestors(pool: PgPool) {
    let e = penv(pool);
    let parent = e.category("Pakaian").await;
    let child = e
        .catalog
        .categories
        .create(
            e.actor,
            crate::NewCategory {
                name: "Kaos".to_owned(),
                slug: None,
                description: None,
                parent_id: Some(parent),
                active: true,
            },
        )
        .await
        .unwrap()
        .category
        .id;
    let other = e.category("Sepatu").await;
    for (i, (cat, price)) in [(child, 20_000), (child, 40_000), (other, 30_000)]
        .into_iter()
        .enumerate()
    {
        e.clock.advance(Duration::seconds(1));
        let mut input = product_input(&format!("Item {i}"), cat);
        input.variants = vec![variant(price)];
        e.catalog.products.create(e.actor, input).await.unwrap();
    }

    // Kategori utama mencakup subkategori; kategori lain tidak ikut.
    let page = e
        .catalog
        .products
        .public_list(
            PublicFilter::category("pakaian"),
            Some("price_desc"),
            Some(1),
            None,
        )
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].name, "Item 1");
    let cursor = page.next_cursor.unwrap();
    let rest = e
        .catalog
        .products
        .public_list(
            PublicFilter::category("pakaian"),
            Some("price_desc"),
            Some(5),
            Some(&cursor),
        )
        .await
        .unwrap();
    assert_eq!(
        rest.items
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        ["Item 0"]
    );

    // Detail produk di subkategori memuat leluhur.
    let detail = e.catalog.products.public_by_slug("item-0").await.unwrap();
    assert_eq!(detail.ancestors.len(), 1);
    assert_eq!(detail.ancestors[0].slug, "pakaian");
}

#[test]
fn error_conversions_and_codes_cover_product_variants() {
    use shared_kernel::{DomainError, ErrorKind};
    let from_file = CatalogError::from(FileStoreError::NotFound);
    assert!(matches!(from_file, CatalogError::Files(_)));
    assert_eq!(from_file.code(), "INTERNAL_ERROR");
    assert_eq!(from_file.kind(), ErrorKind::Internal);
    let invalid = CatalogError::from(ProductError::Invalid(vec![crate::PathError::new(
        "name", "REQUIRED",
    )]));
    assert_eq!(invalid.path_errors().len(), 1);
    assert_eq!(invalid.kind(), ErrorKind::Validation);
    assert!(matches!(
        CatalogError::from(ProductError::SlugTaken),
        CatalogError::ProductSlugTaken
    ));
    assert!(matches!(
        CatalogError::from(ProductError::SkuTaken(vec!["A".into()])),
        CatalogError::SkuTaken(_)
    ));
    assert!(matches!(
        CatalogError::from(ProductError::NotFound),
        CatalogError::NotFound
    ));
    for (error, code) in [
        (CatalogError::ProductSlugTaken, "PRODUCT_SLUG_TAKEN"),
        (CatalogError::SkuTaken(vec![]), "SKU_TAKEN"),
        (
            CatalogError::ImageInvalid(crate::ImageError::Corrupt),
            "IMAGE_INVALID",
        ),
        (CatalogError::ImageTooLarge, "PAYLOAD_TOO_LARGE"),
        (CatalogError::ImageBusy, "SERVICE_OVERLOADED"),
    ] {
        assert_eq!(error.code(), code);
    }
    assert!(CatalogError::NotFound.path_errors().is_empty());
    assert_eq!(
        crate::infrastructure::image_repo::id_of(uuid::Uuid::nil()).as_uuid(),
        uuid::Uuid::nil()
    );
}

#[tokio::test]
async fn catalog_and_category_use_cases_have_debug_output() {
    let pool = sqlx::PgPool::connect_lazy("postgres://x:x@localhost/x").unwrap();
    let clock = Arc::new(shared_kernel::ManualClock::at(super::support::t0()));
    let files = Arc::new(file_store::MemoryFileStore::new(clock.clone()));
    let catalog = crate::Catalog::new(pool, clock, files, Arc::new(crate::NoopVariantLifecycle));
    assert!(format!("{catalog:?}").contains("Catalog"));
    assert!(format!("{:?}", catalog.categories).contains("Categories"));
}

#[test]
fn invalid_validation_errors_expose_their_paths() {
    let invalid = CatalogError::Invalid(shared_kernel::ValidationError::new(
        "VALIDATION_FAILED",
        vec![shared_kernel::FieldError {
            field: "parent_id",
            code: "NOT_FOUND",
        }],
    ));
    let paths = invalid.path_errors();
    assert_eq!(
        (paths[0].path.as_str(), paths[0].code),
        ("parent_id", "NOT_FOUND")
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn attaching_an_image_that_vanished_is_rejected_and_rolls_back(pool: PgPool) {
    use std::collections::HashMap;

    use shared_kernel::{ImageId, ProductId, VariantId};

    use crate::ImageType;
    use crate::domain::image::StagedImage;
    use crate::domain::product_plan::{ProductState, plan_create_product};
    use crate::infrastructure::product_repo as repo;

    let e = penv(pool.clone());
    let kat = e.category("Baju").await;
    let ghost = ImageId::new();
    let state = ProductState {
        category_exists: true,
        staged: HashMap::from([(
            ghost,
            StagedImage {
                id: ghost,
                kind: ImageType::Png,
                width: 10,
                height: 10,
            },
        )]),
        ..ProductState::default()
    };
    let mut input = product_input("Kaos", kat);
    input.images = vec![image_ref(ghost)];
    let plan = plan_create_product(
        &state,
        input,
        ProductId::new(),
        VariantId::new,
        shared_kernel::Clock::now(&e.clock),
    )
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    let result = repo::apply(&mut tx, &plan).await;
    assert!(
        matches!(&result, Err(CatalogError::ProductInvalid(p)) if p[0].path == "images"),
        "{result:?}"
    );
    tx.rollback().await.unwrap();
    assert!(
        e.catalog
            .products
            .list(crate::AdminProductFilter::default(), None, None)
            .await
            .unwrap()
            .items
            .is_empty()
    );
}

#[test]
fn image_types_round_trip_through_content_types() {
    use crate::ImageType;
    for kind in [ImageType::Jpeg, ImageType::Png, ImageType::Webp] {
        assert_eq!(
            ImageType::from_content_type(kind.content_type()),
            Some(kind)
        );
    }
    assert_eq!(ImageType::from_content_type("image/gif"), None);
}

#[sqlx::test(migrations = "../../migrations")]
async fn file_store_failures_surface_as_errors_and_gc_counts_them(pool: PgPool) {
    use super::products_support::FlakyStore;

    let e = penv(pool.clone());
    let flaky: Arc<dyn file_store::FileStore> = Arc::new(FlakyStore {
        inner: e.files.clone(),
        fail_get: true,
        fail_delete: true,
    });
    let images = Images::new(pool.clone(), Arc::new(e.clock.clone()), flaky);
    let kat = e.category("Baju").await;
    let attached = images.upload(e.actor, png(20, 20).into()).await.unwrap().id;
    let mut input = product_input("Kaos", kat);
    input.images = vec![image_ref(attached)];
    e.catalog.products.create(e.actor, input).await.unwrap();
    let staged = images.upload(e.actor, png(20, 20).into()).await.unwrap().id;

    // Pembacaan gagal selain NotFound: kesalahan berkas, bukan 404.
    assert!(matches!(
        images.serve(attached).await,
        Err(CatalogError::Files(_))
    ));
    assert!(matches!(
        images.staged(staged).await,
        Err(CatalogError::Files(_))
    ));

    // Penghapusan gagal: GC tetap melanjutkan dan menghitung kegagalan.
    e.clock.advance(Duration::hours(30));
    let report = images.gc().await.unwrap();
    assert_eq!(report.staged_removed, 1);
    assert!(report.failures >= 1, "{report:?}");
}
