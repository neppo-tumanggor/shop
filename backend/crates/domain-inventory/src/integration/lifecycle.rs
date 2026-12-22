//! TC-152: siklus hidup reservasi dengan PostgreSQL.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use shared_kernel::{OrderId, VariantId};
use sqlx::PgPool;

use super::support::{env, row};
use crate::{InventoryError, Shortage};

#[sqlx::test(migrations = "../../migrations")]
async fn reserve_commit_restock_follows_the_numbers(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(10).await;
    let order = OrderId::new();
    e.reserve(order, &[row(v, 4)]).await.unwrap();
    assert_eq!(
        e.numbers(v).await,
        (10, 4, 6),
        "reserve mengurangi Available"
    );
    e.commit(order).await.unwrap();
    assert_eq!(
        e.numbers(v).await,
        (6, 0, 6),
        "commit menjadi pengurangan permanen"
    );
    e.restock(order).await.unwrap();
    assert_eq!(e.numbers(v).await, (10, 0, 10));
    e.assert_conserved().await;
    let kinds: Vec<String> = e
        .inv
        .movements(v, None, None)
        .await
        .unwrap()
        .items
        .iter()
        .map(|m| m.movement.kind.as_str().to_owned())
        .collect();
    assert_eq!(kinds, ["restock", "commit", "reserve", "adjust", "initial"]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn reserve_then_release_returns_available(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(5).await;
    let order = OrderId::new();
    e.reserve(order, &[row(v, 5)]).await.unwrap();
    assert_eq!(e.numbers(v).await, (5, 5, 0));
    e.release(order).await.unwrap();
    assert_eq!(e.numbers(v).await, (5, 0, 5));
    e.assert_conserved().await;
}

#[sqlx::test(migrations = "../../migrations")]
async fn calls_are_idempotent_and_reject_wrong_states(pool: PgPool) {
    let e = env(pool);
    let (a, b) = {
        let v = e.variants(2).await;
        (v[0], v[1])
    };
    e.adjust(a, 10).await;
    e.adjust(b, 10).await;
    let order = OrderId::new();
    e.reserve(order, &[row(a, 2), row(b, 3), row(a, 1)])
        .await
        .unwrap(); // baris sama digabung
    assert_eq!(e.numbers(a).await.1, 3);
    e.reserve(order, &[row(b, 3), row(a, 3)]).await.unwrap(); // idempoten, urutan beda
    assert_eq!(e.numbers(a).await.1, 3);
    assert!(matches!(
        e.reserve(order, &[row(a, 4)]).await,
        Err(InventoryError::ReservationMismatch)
    ));
    assert!(matches!(
        e.restock(order).await,
        Err(InventoryError::ReservationState)
    ));
    e.commit(order).await.unwrap();
    e.commit(order).await.unwrap();
    assert_eq!(e.numbers(a).await, (7, 0, 7));
    assert!(matches!(
        e.release(order).await,
        Err(InventoryError::ReservationState)
    ));
    assert!(matches!(
        e.reserve(order, &[row(a, 3), row(b, 3)]).await,
        Err(InventoryError::ReservationState)
    ));
    e.restock(order).await.unwrap();
    e.restock(order).await.unwrap();
    assert!(matches!(
        e.commit(order).await,
        Err(InventoryError::ReservationState)
    ));
    assert_eq!(e.numbers(a).await, (10, 0, 10));
    let unknown = OrderId::new();
    for result in [
        e.commit(unknown).await,
        e.release(unknown).await,
        e.restock(unknown).await,
    ] {
        assert!(matches!(result, Err(InventoryError::NoReservation)));
    }
    e.assert_conserved().await;
}

#[sqlx::test(migrations = "../../migrations")]
async fn insufficient_stock_reports_every_shortage_and_changes_nothing(pool: PgPool) {
    let e = env(pool);
    let (a, b, ghost) = {
        let v = e.variants(2).await;
        (v[0], v[1], VariantId::new())
    };
    e.adjust(a, 2).await;
    e.adjust(b, 9).await;
    let before = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM inventory_movements")
        .fetch_one(&e.pool)
        .await
        .unwrap();
    let err = e
        .reserve(OrderId::new(), &[row(a, 3), row(b, 1), row(ghost, 1)])
        .await
        .unwrap_err();
    let InventoryError::InsufficientStock(mut shortages) = err else {
        unreachable!("{err:?}");
    };
    shortages.sort_by_key(|s| s.variant_id);
    let mut want = vec![
        Shortage {
            variant_id: a,
            requested: 3,
            available: 2,
        },
        Shortage {
            variant_id: ghost,
            requested: 1,
            available: 0,
        },
    ];
    want.sort_by_key(|s| s.variant_id);
    assert_eq!(shortages, want);
    assert_eq!(e.numbers(b).await, (9, 0, 9));
    let after = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM inventory_movements")
        .fetch_one(&e.pool)
        .await
        .unwrap();
    assert_eq!(before, after);
    assert!(matches!(
        e.reserve(OrderId::new(), &[]).await,
        Err(InventoryError::Validation(_))
    ));
    assert!(matches!(
        e.reserve(OrderId::new(), &[row(a, 0)]).await,
        Err(InventoryError::Validation(_))
    ));
}

#[sqlx::test(migrations = "../../migrations")]
async fn operations_survive_a_deleted_stock_row(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(5).await;
    let order = OrderId::new();
    e.reserve(order, &[row(v, 2)]).await.unwrap();
    sqlx::query!(
        "DELETE FROM inventory_stock WHERE variant_id = $1",
        v.as_uuid()
    )
    .execute(&e.pool)
    .await
    .unwrap();
    e.commit(order).await.unwrap();
    let status = sqlx::query_scalar!(
        "SELECT status FROM inventory_reservations WHERE order_id = $1",
        order.as_uuid()
    )
    .fetch_one(&e.pool)
    .await
    .unwrap();
    assert_eq!(status, "committed");
    e.restock(order).await.unwrap();
    assert_eq!(e.inv.available(&[v]).await.unwrap()[&v], 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn available_reports_zero_for_unknown_variants(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(7).await;
    let ghost = VariantId::new();
    let map = e.inv.available(&[v, ghost]).await.unwrap();
    assert_eq!((map[&v], map[&ghost]), (7, 0));
}
