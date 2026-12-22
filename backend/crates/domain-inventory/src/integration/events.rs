//! TC-154: stok menipis hanya saat melintasi batas turun, atomik dengan perubahan.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use shared_kernel::OrderId;
use sqlx::PgPool;

use super::support::{env, row};
use crate::InventoryError;

async fn low_events(e: &super::support::Env) -> Vec<(String, serde_json::Value)> {
    sqlx::query!(
        "SELECT actor_kind, payload FROM outbox_events WHERE event_type = 'StokMenipis' ORDER BY id"
    )
    .fetch_all(&e.pool)
    .await
    .unwrap()
    .into_iter()
    .map(|r| (r.actor_kind, r.payload))
    .collect()
}

#[sqlx::test(migrations = "../../migrations")]
async fn low_stock_event_fires_once_per_downward_crossing(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(10).await;
    let a = OrderId::new();
    e.reserve(a, &[row(v, 4)]).await.unwrap(); // 6: di atas batas 5
    assert_eq!(low_events(&e).await.len(), 0);
    let b = OrderId::new();
    e.reserve(b, &[row(v, 2)]).await.unwrap(); // 4: melintasi
    let events = low_events(&e).await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "system");
    assert_eq!(events[0].1["available"], 4);
    assert_eq!(events[0].1["threshold"], 5);
    assert_eq!(events[0].1["variant_id"], v.to_string());
    e.reserve(OrderId::new(), &[row(v, 1)]).await.unwrap(); // 3: tidak berulang
    assert_eq!(low_events(&e).await.len(), 1);
    e.commit(a).await.unwrap(); // commit tidak mengubah Available
    assert_eq!(low_events(&e).await.len(), 1);
    e.release(b).await.unwrap(); // 5: naik tepat ke batas, belum di atasnya
    e.reserve(OrderId::new(), &[row(v, 1)]).await.unwrap(); // 4 lagi, tapi tidak pernah di atas batas
    assert_eq!(low_events(&e).await.len(), 1);
    e.adjust(v, 20).await; // naik jauh di atas
    e.reserve(OrderId::new(), &[row(v, 20)]).await.unwrap(); // turun lagi: peristiwa kedua
    assert_eq!(low_events(&e).await.len(), 2);
    e.assert_conserved().await;
}

#[sqlx::test(migrations = "../../migrations")]
async fn custom_threshold_and_admin_actor_for_adjustments(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(20).await;
    e.inv.set_threshold(v, Some(15)).await.unwrap();
    e.adjust(v, -6).await; // 14 <= 15 melintasi oleh admin
    let events = low_events(&e).await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].0, "admin");
    assert_eq!(events[0].1["threshold"], 15);
    // Ambang 0: hanya saat benar-benar habis.
    let w = e.variant_with(3).await;
    e.inv.set_threshold(w, Some(0)).await.unwrap();
    e.reserve(OrderId::new(), &[row(w, 2)]).await.unwrap();
    assert_eq!(low_events(&e).await.len(), 1);
    e.reserve(OrderId::new(), &[row(w, 1)]).await.unwrap();
    assert_eq!(low_events(&e).await.len(), 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_failing_event_write_rolls_the_whole_change_back(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(6).await;
    sqlx::query!("ALTER TABLE outbox_events RENAME TO outbox_events_gone")
        .execute(&e.pool)
        .await
        .unwrap();
    let order = OrderId::new();
    let err = e.reserve(order, &[row(v, 3)]).await.unwrap_err(); // 3 <= 5 memicu event
    assert!(
        matches!(err, InventoryError::Outbox(_) | InventoryError::Db(_)),
        "{err:?}"
    );
    assert_eq!(e.numbers(v).await, (6, 0, 6));
    let rows = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM inventory_reservations")
        .fetch_one(&e.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
    // Penyesuaian: StokDiubah gagal ditulis, stok tidak berubah.
    assert!(
        e.inv
            .adjust(
                e.admin,
                vec![crate::AdjustItem {
                    variant_id: v,
                    delta: 1,
                    note: None
                }]
            )
            .await
            .is_err()
    );
    assert_eq!(e.numbers(v).await, (6, 0, 6));
}
