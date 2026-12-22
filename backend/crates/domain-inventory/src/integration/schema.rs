//! TC-158: batasan basis data menolak penulisan langsung yang melanggar aturan stok.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use sqlx::PgPool;
use uuid::Uuid;

use super::support::t0;

async fn exec(pool: &PgPool, sql: &str) -> Result<(), sqlx::Error> {
    sqlx::query(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .map(|_| ())
}

fn constraint(error: &sqlx::Error) -> String {
    error
        .as_database_error()
        .and_then(|d| d.constraint().map(str::to_owned))
        .unwrap_or_default()
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc158_the_database_rejects_invalid_stock_rows(pool: PgPool) {
    let id = Uuid::now_v7();
    exec(&pool, &format!("INSERT INTO inventory_stock (variant_id, on_hand, reserved, created_at, updated_at) VALUES ('{id}', 5, 5, now(), now())"))
        .await
        .unwrap();
    let available: i32 = sqlx::query_scalar("SELECT available FROM inventory_stock")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(available, 0, "available adalah kolom turunan");
    for (sql, name) in [
        (
            "UPDATE inventory_stock SET reserved = 6",
            "inventory_stock_reserved_le_on_hand",
        ),
        (
            "UPDATE inventory_stock SET on_hand = -1, reserved = 0",
            "inventory_stock_on_hand_check",
        ),
        (
            "UPDATE inventory_stock SET reserved = -1",
            "inventory_stock_reserved_check",
        ),
        (
            "UPDATE inventory_stock SET low_stock_threshold = 100001",
            "inventory_stock_low_stock_threshold_check",
        ),
        (
            "UPDATE inventory_stock SET low_stock_threshold = -1",
            "inventory_stock_low_stock_threshold_check",
        ),
        (
            "UPDATE inventory_stock SET on_hand = 100000001",
            "inventory_stock_on_hand_check",
        ),
    ] {
        let err = exec(&pool, sql).await.unwrap_err();
        assert_eq!(constraint(&err), name, "{sql}");
    }
    let dup = Uuid::now_v7();
    let insert = |order: Uuid, qty: i32, status: &str| {
        format!(
            "INSERT INTO inventory_reservations (id, order_id, variant_id, quantity, status, created_at, updated_at) VALUES ('{}', '{order}', '{id}', {qty}, '{status}', now(), now())",
            Uuid::now_v7()
        )
    };
    exec(&pool, &insert(dup, 1, "reserved")).await.unwrap();
    assert_eq!(
        constraint(&exec(&pool, &insert(dup, 1, "reserved")).await.unwrap_err()),
        "inventory_reservations_order_variant_uidx"
    );
    assert_eq!(
        constraint(
            &exec(&pool, &insert(Uuid::now_v7(), 1, "weird"))
                .await
                .unwrap_err()
        ),
        "inventory_reservations_status_check"
    );
    assert_eq!(
        constraint(
            &exec(&pool, &insert(Uuid::now_v7(), 0, "reserved"))
                .await
                .unwrap_err()
        ),
        "inventory_reservations_quantity_check"
    );
    assert_eq!(
        constraint(
            &exec(&pool, &insert(Uuid::now_v7(), 1001, "reserved"))
                .await
                .unwrap_err()
        ),
        "inventory_reservations_quantity_check"
    );
    let movement = |kind: &str, after: i32, note: &str| {
        format!(
            "INSERT INTO inventory_movements (id, variant_id, kind, delta_on_hand, delta_reserved, on_hand_after, reserved_after, note, created_at) VALUES ('{}', '{id}', '{kind}', 0, 0, {after}, 0, {note}, now())",
            Uuid::now_v7()
        )
    };
    exec(&pool, &movement("adjust", 0, "NULL")).await.unwrap();
    assert_eq!(
        constraint(
            &exec(&pool, &movement("bogus", 0, "NULL"))
                .await
                .unwrap_err()
        ),
        "inventory_movements_kind_check"
    );
    assert_eq!(
        constraint(
            &exec(&pool, &movement("adjust", -1, "NULL"))
                .await
                .unwrap_err()
        ),
        "inventory_movements_on_hand_after_check"
    );
    let long = format!("'{}'", "x".repeat(201));
    assert_eq!(
        constraint(
            &exec(&pool, &movement("adjust", 0, &long))
                .await
                .unwrap_err()
        ),
        "inventory_movements_note_check"
    );
    let _ = t0();
}

/// R3.5 dan R14.3: data awal migrasi membuat stok 0 untuk setiap varian yang sudah ada.
#[sqlx::test(migrations = "../../migrations")]
async fn the_migration_seeds_zero_stock_for_existing_variants(pool: PgPool) {
    let cat = Uuid::now_v7();
    let product = Uuid::now_v7();
    exec(&pool, &format!("INSERT INTO catalog_categories (id, name, slug, position, active, created_at, updated_at) VALUES ('{cat}', 'K', 'k', 0, true, now(), now())")).await.unwrap();
    exec(&pool, &format!("INSERT INTO catalog_products (id, category_id, name, slug, active, created_at, updated_at) VALUES ('{product}', '{cat}', 'P', 'p', true, now(), now())")).await.unwrap();
    for sku in ["A", "B"] {
        exec(&pool, &format!("INSERT INTO catalog_variants (id, product_id, sku, options, options_key, label, price, weight_gram, active, position, created_at, updated_at) VALUES ('{}', '{product}', '{sku}', '[]', '{sku}', 'Std {sku}', 1000, 1, true, 0, now(), now())", Uuid::now_v7()))
            .await
            .unwrap();
    }
    let migration =
        include_str!("../../../../migrations/20261222080000_inventory_create_tables.sql");
    let seed = &migration[migration.find("INSERT INTO inventory_stock").unwrap()..];
    for statement in seed.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        exec(&pool, statement).await.unwrap();
    }
    let rows: Vec<(i32, i32)> = sqlx::query_as("SELECT on_hand, reserved FROM inventory_stock")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(rows, [(0, 0), (0, 0)]);
    let kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM inventory_movements")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(kinds, ["initial", "initial"]);
}
