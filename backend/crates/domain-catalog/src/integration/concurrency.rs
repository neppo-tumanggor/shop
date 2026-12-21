//! TC-119: permintaan tulis serentak (P9).
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use shared_kernel::CategoryId;
use sqlx::PgPool;
use tokio::task::JoinSet;

use super::support::env;
use crate::{AdminCategory, CatalogError, CategoryPatch, NewCategory};

type Outcome = Result<AdminCategory, CatalogError>;

/// Menjalankan `count` pembuatan serentak dan mengumpulkan hasilnya.
async fn create_many(
    e: &super::support::Env,
    count: usize,
    make: impl Fn(usize) -> NewCategory,
) -> Vec<Outcome> {
    let mut tasks = JoinSet::new();
    for i in 0..count {
        let categories = e.categories.clone();
        let actor = e.actor;
        let input = make(i);
        tasks.spawn(async move { categories.create(actor, input).await });
    }
    let mut out = Vec::new();
    while let Some(done) = tasks.join_next().await {
        out.push(done.unwrap());
    }
    out
}

fn input(name: String, slug: Option<String>) -> NewCategory {
    NewCategory {
        name,
        slug,
        description: None,
        parent_id: None,
        active: true,
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc119_concurrent_creates_with_the_same_slug_yield_one_winner(pool: PgPool) {
    let e = env(pool);
    let results = create_many(&e, 8, |i| {
        input(format!("Nama {i}"), Some("sama".to_owned()))
    })
    .await;
    let ok = results.iter().filter(|r| r.is_ok()).count();
    assert_eq!(ok, 1);
    for result in results {
        assert!(matches!(result, Ok(_) | Err(CatalogError::SlugTaken)));
    }
    assert_eq!(e.names().await.len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc119_concurrent_creates_with_the_same_name_yield_one_winner(pool: PgPool) {
    let e = env(pool);
    let results = create_many(&e, 8, |i| {
        input(
            if i % 2 == 0 { "Tas" } else { "TAS" }.to_owned(),
            Some(format!("tas-{i}")),
        )
    })
    .await;
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    for result in results {
        assert!(matches!(result, Ok(_) | Err(CatalogError::NameTaken)));
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc119_concurrent_auto_slugs_for_different_names_are_all_unique(pool: PgPool) {
    let e = env(pool);
    // Nama berbeda tetapi slug otomatis sama: kunci membuat akhiran terhitung berurutan.
    let results = create_many(&e, 6, |i| {
        input(format!("Baju {}", "!".repeat(i + 1)), None)
    })
    .await;
    assert!(results.iter().all(Result::is_ok));
    let mut slugs: Vec<_> = e
        .categories
        .list()
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.category.slug)
        .collect();
    slugs.sort();
    assert_eq!(
        slugs,
        ["baju", "baju-2", "baju-3", "baju-4", "baju-5", "baju-6"]
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc119_concurrent_moves_that_would_break_depth_never_both_succeed(pool: PgPool) {
    let e = env(pool);
    for round in 0..6 {
        let a = e.add(&format!("A{round}"), None).await.category.id;
        let b = e.add(&format!("B{round}"), None).await.category.id;
        let c = e.add(&format!("C{round}"), None).await.category.id;
        let patch = |parent: CategoryId| CategoryPatch {
            parent_id: Some(Some(parent)),
            ..CategoryPatch::default()
        };
        // A di bawah B dan C di bawah A tidak mungkin keduanya terjadi (kedalaman 3).
        let mut tasks = JoinSet::new();
        for (target, parent) in [(a, b), (c, a)] {
            let categories = e.categories.clone();
            let actor = e.actor;
            let patch = patch(parent);
            tasks.spawn(async move { categories.update(actor, target, patch).await });
        }
        let mut wins = 0;
        while let Some(done) = tasks.join_next().await {
            let outcome = done.unwrap();
            assert!(
                matches!(outcome, Ok(_) | Err(CatalogError::ParentInvalid)),
                "bukan 409: {outcome:?}"
            );
            wins += usize::from(outcome.is_ok());
        }
        assert_eq!(
            wins, 1,
            "putaran {round}: tepat satu pindah yang boleh berhasil"
        );
        let all = e.categories.list().await.unwrap();
        for item in &all {
            if let Some(parent) = item.category.parent_id {
                let parent = all.iter().find(|p| p.category.id == parent).unwrap();
                assert!(
                    parent.category.parent_id.is_none(),
                    "kedalaman lebih dari 2"
                );
            }
        }
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc119_reads_are_not_blocked_by_a_writer_holding_the_lock(pool: PgPool) {
    let e = env(pool);
    e.add("A", None).await;
    let mut tx = e.pool.begin().await.unwrap();
    crate::infrastructure::category_repo::lock(&mut tx)
        .await
        .unwrap();
    // Pembaca publik dan admin tetap berjalan walau kunci tulis dipegang.
    assert_eq!(e.categories.list().await.unwrap().len(), 1);
    assert_eq!(e.categories.public_tree().await.unwrap().len(), 1);
    tx.rollback().await.unwrap();
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc119_a_second_writer_waits_for_the_lock_then_proceeds(pool: PgPool) {
    let e = env(pool);
    let mut tx = e.pool.begin().await.unwrap();
    crate::infrastructure::category_repo::lock(&mut tx)
        .await
        .unwrap();
    let categories = e.categories.clone();
    let actor = e.actor;
    let mut tasks = JoinSet::new();
    tasks.spawn(async move {
        categories
            .create(actor, input("Menunggu".to_owned(), None))
            .await
    });
    // Penulis kedua belum selesai selama kunci dipegang.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(tasks.len(), 1);
    assert_eq!(e.categories.list().await.unwrap().len(), 0);
    tx.rollback().await.unwrap();
    let done = tasks.join_next().await.unwrap().unwrap();
    assert!(done.is_ok());
    assert_eq!(e.names().await, ["Menunggu"]);
}
