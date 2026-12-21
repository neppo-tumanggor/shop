//! TC-121: API publik di tingkat use case.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use sqlx::PgPool;

use super::support::env;
use crate::{CatalogError, CategoryPatch};

fn inactive() -> CategoryPatch {
    CategoryPatch {
        active: Some(false),
        ..CategoryPatch::default()
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc121_public_tree_and_detail_hide_inactive_branches(pool: PgPool) {
    let e = env(pool);
    let baju = e.add("Baju", None).await.category.id;
    let kaos = e.add("Kaos", Some(baju)).await.category.id;
    e.add("Kemeja", Some(baju)).await;
    let tas = e.add("Tas", None).await.category.id;

    let tree = e.categories.public_tree().await.unwrap();
    assert_eq!(tree.len(), 2);
    assert_eq!(tree[0].children.len(), 2);

    // Detail: leluhur dan anak.
    let detail = e.categories.public_by_slug("kaos").await.unwrap();
    assert_eq!(detail.category.id, kaos);
    assert_eq!(detail.ancestors.len(), 1);
    assert_eq!(detail.ancestors[0].slug, "baju");
    let parent = e.categories.public_by_slug("baju").await.unwrap();
    assert_eq!(parent.children.len(), 2);
    assert!(parent.ancestors.is_empty());

    // Nonaktifkan induk: dia dan seluruh turunannya hilang (walau anak aktif).
    e.categories
        .update(e.actor, baju, inactive())
        .await
        .unwrap();
    let tree = e.categories.public_tree().await.unwrap();
    assert_eq!(
        tree.iter().map(|c| c.slug.as_str()).collect::<Vec<_>>(),
        ["tas"]
    );
    for hidden in ["baju", "kaos", "kemeja", "tidak-ada", "Bukan Slug", ""] {
        assert!(
            matches!(
                e.categories.public_by_slug(hidden).await,
                Err(CatalogError::NotFound)
            ),
            "{hidden}"
        );
    }
    // Anak yang dinonaktifkan sendiri tidak tampil di anak induknya.
    e.categories.update(e.actor, tas, inactive()).await.unwrap();
    assert!(e.categories.public_tree().await.unwrap().is_empty());

    // Admin tetap melihat semuanya dengan status aktif masing-masing.
    let admin = e.categories.list().await.unwrap();
    assert_eq!(admin.len(), 4);
    assert!(
        admin
            .iter()
            .any(|c| c.category.id == kaos && c.category.active)
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc121_public_json_has_no_internal_columns(pool: PgPool) {
    let e = env(pool);
    let baju = e.add("Baju", None).await.category.id;
    e.add("Kaos", Some(baju)).await;
    let json = serde_json::to_value(e.categories.public_tree().await.unwrap()).unwrap();
    let root = json[0].as_object().unwrap();
    let mut keys: Vec<_> = root.keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["children", "description", "id", "name", "slug"]);
    let child = root["children"][0].as_object().unwrap();
    let mut keys: Vec<_> = child.keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["description", "id", "name", "slug"]);
}
