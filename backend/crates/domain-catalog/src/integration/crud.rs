//! TC-116: CRUD admin dengan PostgreSQL.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use sqlx::PgPool;

use super::support::{env, input, t0};
use crate::{CatalogError, CategoryPatch, NewCategory};

#[sqlx::test(migrations = "../../migrations")]
async fn tc116_create_update_move_order_activate_and_delete(pool: PgPool) {
    let e = env(pool);

    // Buat: slug otomatis, deskripsi kosong menjadi tidak ada, urutan terakhir, aktif.
    let baju = e.add("Baju Pria", None).await;
    assert_eq!(baju.category.slug, "baju-pria");
    assert_eq!((baju.category.position, baju.category.active), (0, true));
    assert_eq!(
        (baju.category.created_at, baju.category.updated_at),
        (t0(), t0())
    );
    let celana = e.add("Celana", None).await;
    assert_eq!(celana.category.position, 1);
    let kaos = e.add("Kaos", Some(baju.category.id)).await;
    assert_eq!(kaos.category.parent_id, Some(baju.category.id));
    assert_eq!(e.names().await, ["Baju Pria", "Kaos", "Celana"]);
    let listed = e.categories.list().await.unwrap();
    assert_eq!(listed[0].children_count, 1);
    assert_eq!(listed[1].children_count, 0);

    // Ubah: nama berubah, slug tetap (3.5), updated_at maju.
    e.clock.advance(time::Duration::minutes(5));
    let renamed = e
        .categories
        .update(
            e.actor,
            baju.category.id,
            CategoryPatch {
                name: Some("Pakaian Pria".to_owned()),
                description: Some(Some("Semua pakaian".to_owned())),
                ..CategoryPatch::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(renamed.category.name, "Pakaian Pria");
    assert_eq!(renamed.category.slug, "baju-pria");
    assert_eq!(
        renamed.category.description.as_deref(),
        Some("Semua pakaian")
    );
    assert_eq!(
        renamed.category.updated_at,
        t0() + time::Duration::minutes(5)
    );
    assert_eq!(renamed.category.created_at, t0());

    // Kosongkan deskripsi (null) dan nonaktifkan; kolom yang tidak disertakan tidak berubah.
    let cleared = e
        .categories
        .update(
            e.actor,
            baju.category.id,
            CategoryPatch {
                description: Some(None),
                active: Some(false),
                ..CategoryPatch::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(cleared.category.description, None);
    assert!(!cleared.category.active);
    assert_eq!(cleared.category.name, "Pakaian Pria");
    // Menonaktifkan induk tidak mengubah anak (6.4).
    assert!(
        e.categories
            .get(kaos.category.id)
            .await
            .unwrap()
            .category
            .active
    );

    // Pindah ke kategori utama: terakhir; saudara lama dipadatkan.
    let moved = e
        .categories
        .update(
            e.actor,
            kaos.category.id,
            CategoryPatch {
                parent_id: Some(None),
                ..CategoryPatch::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (moved.category.parent_id, moved.category.position),
        (None, 2)
    );
    assert_eq!(e.names().await, ["Pakaian Pria", "Celana", "Kaos"]);

    // Atur ulang urutan kategori utama.
    let order = e
        .categories
        .reorder(
            e.actor,
            None,
            vec![kaos.category.id, baju.category.id, celana.category.id],
        )
        .await
        .unwrap();
    let names: Vec<_> = order.iter().map(|c| c.category.name.as_str()).collect();
    assert_eq!(names, ["Kaos", "Pakaian Pria", "Celana"]);
    let positions: Vec<_> = order.iter().map(|c| c.category.position).collect();
    assert_eq!(positions, [0, 1, 2]);

    // Hapus: saudara dipadatkan; hilang dari daftar.
    e.categories
        .delete(e.actor, kaos.category.id)
        .await
        .unwrap();
    assert_eq!(e.names().await, ["Pakaian Pria", "Celana"]);
    assert_eq!(
        e.categories
            .get(celana.category.id)
            .await
            .unwrap()
            .category
            .position,
        1
    );
    assert_eq!(
        e.categories
            .get(kaos.category.id)
            .await
            .unwrap_err()
            .to_string(),
        CatalogError::NotFound.to_string()
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn unchanged_patch_writes_nothing(pool: PgPool) {
    let e = env(pool);
    let baju = e.add("Baju", None).await;
    e.clock.advance(time::Duration::hours(1));
    let same = e
        .categories
        .update(
            e.actor,
            baju.category.id,
            CategoryPatch {
                name: Some("  Baju ".to_owned()),
                active: Some(true),
                ..CategoryPatch::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(same.category.updated_at, t0());
    assert_eq!(e.event_count().await, 1); // hanya event pembuatan
}

#[sqlx::test(migrations = "../../migrations")]
async fn invalid_fields_are_reported_per_field_without_touching_the_database(pool: PgPool) {
    let e = env(pool);
    let error = e
        .categories
        .create(
            e.actor,
            NewCategory {
                slug: Some("Bukan Slug".to_owned()),
                ..input("   ")
            },
        )
        .await
        .unwrap_err();
    let fields: Vec<_> = error.field_errors().iter().map(|f| f.field).collect();
    assert_eq!(fields, ["name", "slug"]);
    assert_eq!(e.names().await.len(), 0);
}
