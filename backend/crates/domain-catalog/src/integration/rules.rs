//! TC-117 dan TC-118: aturan hierarki, nama, slug, batas, dan penghapusan melalui use case.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use shared_kernel::CategoryId;
use sqlx::PgPool;

use super::support::{env, input};
use crate::{CatalogError, CategoryPatch, NewCategory};

fn parent_patch(parent: Option<CategoryId>) -> CategoryPatch {
    CategoryPatch {
        parent_id: Some(parent),
        ..CategoryPatch::default()
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc117_hierarchy_rules(pool: PgPool) {
    let e = env(pool);
    let a = e.add("A", None).await.category.id;
    let b = e.add("B", None).await.category.id;
    let a1 = e.add("A1", Some(a)).await.category.id;

    // Induk tidak ada: kesalahan kolom (422), bukan konflik.
    let missing = e
        .try_add("X", None, Some(CategoryId::new()))
        .await
        .unwrap_err();
    assert_eq!(missing.field_errors()[0].field, "parent_id");
    // Induk yang sudah berinduk.
    assert!(matches!(
        e.try_add("X", None, Some(a1)).await,
        Err(CatalogError::ParentInvalid)
    ));
    // Induk dirinya sendiri.
    let own = e.categories.update(e.actor, a, parent_patch(Some(a))).await;
    assert!(matches!(own, Err(CatalogError::ParentInvalid)));
    // Pindah yang punya anak ke bawah induk lain.
    let heavy = e.categories.update(e.actor, a, parent_patch(Some(b))).await;
    assert!(matches!(heavy, Err(CatalogError::ParentInvalid)));
    // Pindah ke induk yang tidak ada.
    let ghost = e
        .categories
        .update(e.actor, a1, parent_patch(Some(CategoryId::new())))
        .await
        .unwrap_err();
    assert_eq!(ghost.field_errors()[0].field, "parent_id");
    // Pindah yang sah antar induk.
    let moved = e
        .categories
        .update(e.actor, a1, parent_patch(Some(b)))
        .await
        .unwrap();
    assert_eq!(
        (moved.category.parent_id, moved.category.position),
        (Some(b), 0)
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc117_names_and_slugs(pool: PgPool) {
    let e = env(pool);
    let a = e.add("Baju", None).await;
    // Nama kembar tanpa membedakan huruf, hanya di tingkat yang sama.
    assert!(matches!(
        e.try_add("baju", None, None).await,
        Err(CatalogError::NameTaken)
    ));
    let child = e.add("BAJU", Some(a.category.id)).await;
    assert_eq!(child.category.slug, "baju-2");
    // Slug otomatis berurutan; slug eksplisit bentrok ditolak tanpa akhiran.
    assert_eq!(e.add("Baju!", None).await.category.slug, "baju-3");
    assert!(matches!(
        e.try_add("Lain", Some("baju"), None).await,
        Err(CatalogError::SlugTaken)
    ));
    assert_eq!(
        e.try_add("Lain", Some("lain"), None)
            .await
            .unwrap()
            .category
            .slug,
        "lain"
    );
    // Ubah nama ke nama saudara: ditolak; ubah ke nama sendiri berbeda huruf: boleh.
    let other = e.add("Topi", None).await.category.id;
    let clash = CategoryPatch {
        name: Some("BAJU".to_owned()),
        ..CategoryPatch::default()
    };
    assert!(matches!(
        e.categories.update(e.actor, other, clash).await,
        Err(CatalogError::NameTaken)
    ));
    let recase = CategoryPatch {
        name: Some("BAJU".to_owned()),
        ..CategoryPatch::default()
    };
    assert_eq!(
        e.categories
            .update(e.actor, a.category.id, recase)
            .await
            .unwrap()
            .category
            .name,
        "BAJU"
    );
    // Slug diubah ke slug orang lain: ditolak.
    let steal = CategoryPatch {
        slug: Some("lain".to_owned()),
        ..CategoryPatch::default()
    };
    assert!(matches!(
        e.categories.update(e.actor, other, steal).await,
        Err(CatalogError::SlugTaken)
    ));
    // Nama baru tidak mengubah slug.
    let renamed = e
        .categories
        .update(
            e.actor,
            other,
            CategoryPatch {
                name: Some("Peci".to_owned()),
                ..CategoryPatch::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(renamed.category.slug, "topi");
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc117_limit_of_500_categories(pool: PgPool) {
    let e = env(pool);
    sqlx::query(
        "INSERT INTO catalog_categories (id, name, slug, position, created_at, updated_at)
         SELECT gen_random_uuid(), 'K ' || n, 'k-' || n, n - 1, now(), now()
         FROM generate_series(1, 500) AS n",
    )
    .execute(&e.pool)
    .await
    .unwrap();
    assert!(matches!(
        e.try_add("Ke-501", None, None).await,
        Err(CatalogError::LimitReached)
    ));
    // Setelah satu dihapus, bisa lagi.
    let first = e.categories.list().await.unwrap()[0].category.id;
    e.categories.delete(e.actor, first).await.unwrap();
    assert!(e.try_add("Ke-501", None, None).await.is_ok());
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc117_reorder_validates_the_list_and_the_parent(pool: PgPool) {
    let e = env(pool);
    let a = e.add("A", None).await.category.id;
    let b = e.add("B", None).await.category.id;
    let a1 = e.add("A1", Some(a)).await.category.id;
    let a2 = e.add("A2", Some(a)).await.category.id;
    for bad in [vec![a], vec![a, b, b], vec![a, b, a1], vec![]] {
        let error = e.categories.reorder(e.actor, None, bad).await.unwrap_err();
        assert_eq!(error.field_errors()[0].field, "ids");
    }
    let ghost = e
        .categories
        .reorder(e.actor, Some(CategoryId::new()), vec![])
        .await
        .unwrap_err();
    assert_eq!(ghost.field_errors()[0].field, "parent_id");
    let done = e
        .categories
        .reorder(e.actor, Some(a), vec![a2, a1])
        .await
        .unwrap();
    assert_eq!(done[0].category.id, a2);
    assert_eq!(e.names().await, ["A", "A2", "A1", "B"]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc118_delete_rules(pool: PgPool) {
    let e = env(pool);
    let a = e.add("A", None).await.category.id;
    let a1 = e.add("A1", Some(a)).await.category.id;
    let b = e.add("B", None).await.category.id;
    let c = e.add("C", None).await.category.id;
    // Punya anak: ditolak, tidak ada perubahan.
    assert!(matches!(
        e.categories.delete(e.actor, a).await,
        Err(CatalogError::NotEmpty)
    ));
    assert_eq!(e.names().await.len(), 4);
    // Tidak ada: 404.
    assert!(matches!(
        e.categories.delete(e.actor, CategoryId::new()).await,
        Err(CatalogError::NotFound)
    ));
    // Tanpa anak: berhasil dan urutan dipadatkan.
    e.categories.delete(e.actor, b).await.unwrap();
    assert_eq!(e.categories.get(c).await.unwrap().category.position, 1);
    e.categories.delete(e.actor, a1).await.unwrap();
    e.categories.delete(e.actor, a).await.unwrap();
    assert_eq!(e.names().await, ["C"]);
    assert_eq!(e.categories.get(c).await.unwrap().category.position, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc118_a_foreign_key_from_another_table_maps_to_not_empty(pool: PgPool) {
    // SPEC-011 menambahkan `catalog_products.category_id ... ON DELETE RESTRICT`. Di sini kunci
    // asing serupa dibuat sementara untuk membuktikan pemetaan pelanggarannya ke 409.
    let e = env(pool);
    let a = e.add("A", None).await.category.id;
    sqlx::query("CREATE TABLE catalog_probe (id uuid PRIMARY KEY, category_id uuid NOT NULL REFERENCES catalog_categories (id) ON DELETE RESTRICT)")
        .execute(&e.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO catalog_probe VALUES (gen_random_uuid(), $1)")
        .bind(a.as_uuid())
        .execute(&e.pool)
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
async fn descriptions_are_stored_with_newlines(pool: PgPool) {
    let e = env(pool);
    let made = e
        .categories
        .create(
            e.actor,
            NewCategory {
                description: Some("baris satu\nbaris dua".to_owned()),
                ..input("Rumah")
            },
        )
        .await
        .unwrap();
    assert_eq!(
        made.category.description.as_deref(),
        Some("baris satu\nbaris dua")
    );
}
