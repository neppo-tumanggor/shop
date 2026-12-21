//! TC-120: basis data menjaga aturan sendiri walau aplikasi dilewati (P10).
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use sqlx::PgPool;
use uuid::Uuid;

use super::support::{env, t0};

async fn insert(
    pool: &PgPool,
    id: Uuid,
    parent: Option<Uuid>,
    name: &str,
    slug: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO catalog_categories (id, parent_id, name, slug, position, created_at, updated_at)
         VALUES ($1, $2, $3, $4, 0, $5, $5)",
    )
    .bind(id)
    .bind(parent)
    .bind(name)
    .bind(slug)
    .bind(t0())
    .execute(pool)
    .await
    .map(|_| ())
}

fn code(result: Result<(), sqlx::Error>) -> String {
    let error = result.expect_err("harus ditolak");
    error
        .as_database_error()
        .and_then(|e| e.code().map(|c| c.to_string()))
        .unwrap_or_else(|| format!("bukan kesalahan database: {error}"))
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc120_the_database_rejects_every_rule_violation(pool: PgPool) {
    let _ = env(pool.clone());
    let root = Uuid::now_v7();
    insert(&pool, root, None, "Akar", "akar").await.unwrap();
    let child = Uuid::now_v7();
    insert(&pool, child, Some(root), "Anak", "anak")
        .await
        .unwrap();

    // CHECK: panjang dan bentuk nama, pola dan panjang slug, deskripsi, posisi.
    assert_eq!(
        code(insert(&pool, Uuid::now_v7(), None, "", "a").await),
        "23514"
    );
    assert_eq!(
        code(insert(&pool, Uuid::now_v7(), None, &"n".repeat(81), "b").await),
        "23514"
    );
    assert_eq!(
        code(insert(&pool, Uuid::now_v7(), None, " spasi", "c").await),
        "23514"
    );
    for bad in ["", "Besar", "a--b", "-a", "a-", "a b", &"s".repeat(81)] {
        assert_eq!(
            code(insert(&pool, Uuid::now_v7(), None, "Nama Baru", bad).await),
            "23514",
            "{bad}"
        );
    }
    let long_description = sqlx::query(
        "INSERT INTO catalog_categories (id, name, slug, description, position, created_at, updated_at)
         VALUES ($1, 'D', 'd', $2, 0, $3, $3)",
    )
    .bind(Uuid::now_v7())
    .bind("x".repeat(501))
    .bind(t0())
    .execute(&pool)
    .await
    .map(|_| ());
    assert_eq!(code(long_description), "23514");
    let negative = sqlx::query(
        "INSERT INTO catalog_categories (id, name, slug, position, created_at, updated_at)
         VALUES ($1, 'P', 'p', -1, $2, $2)",
    )
    .bind(Uuid::now_v7())
    .bind(t0())
    .execute(&pool)
    .await
    .map(|_| ());
    assert_eq!(code(negative), "23514");

    // Induk dirinya sendiri.
    let own = Uuid::now_v7();
    assert_eq!(
        code(insert(&pool, own, Some(own), "Diri", "diri").await),
        "23514"
    );

    // Slug ganda dan nama saudara ganda (tanpa membedakan huruf; juga di kategori utama).
    assert_eq!(
        code(insert(&pool, Uuid::now_v7(), None, "Lain", "akar").await),
        "23505"
    );
    assert_eq!(
        code(insert(&pool, Uuid::now_v7(), None, "AKAR", "akar-baru").await),
        "23505"
    );
    assert_eq!(
        code(insert(&pool, Uuid::now_v7(), Some(root), "anak", "anak-baru").await),
        "23505"
    );
    // Nama yang sama di tingkat lain diperbolehkan.
    insert(&pool, Uuid::now_v7(), None, "Anak", "anak-utama")
        .await
        .unwrap();

    // Kedalaman: cucu ditolak; kategori yang punya anak tidak boleh diberi induk.
    assert_eq!(
        code(insert(&pool, Uuid::now_v7(), Some(child), "Cucu", "cucu").await),
        "P0001"
    );
    let other_root = Uuid::now_v7();
    insert(&pool, other_root, None, "Lain Utama", "lain-utama")
        .await
        .unwrap();
    let reparent = sqlx::query("UPDATE catalog_categories SET parent_id = $1 WHERE id = $2")
        .bind(other_root)
        .bind(root)
        .execute(&pool)
        .await
        .map(|_| ());
    assert_eq!(code(reparent), "P0001");
    let under_child = sqlx::query("UPDATE catalog_categories SET parent_id = $1 WHERE id = $2")
        .bind(child)
        .bind(other_root)
        .execute(&pool)
        .await
        .map(|_| ());
    assert_eq!(code(under_child), "P0001");

    // Kunci asing: induk tidak ada; hapus induk yang punya anak.
    assert_eq!(
        code(
            insert(
                &pool,
                Uuid::now_v7(),
                Some(Uuid::now_v7()),
                "Yatim",
                "yatim"
            )
            .await
        ),
        "23503"
    );
    let delete = sqlx::query("DELETE FROM catalog_categories WHERE id = $1")
        .bind(root)
        .execute(&pool)
        .await
        .map(|_| ());
    // RESTRICT melapor 23001 (restrict_violation) di PostgreSQL 18; versi lain 23503.
    assert!(matches!(code(delete).as_str(), "23001" | "23503"));
}
