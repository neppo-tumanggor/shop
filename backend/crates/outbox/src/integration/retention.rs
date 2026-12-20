//! TC-064: pembersihan Event yang sudah diproses (P9).

use std::time::Duration;

use shared_kernel::EventId;
use sqlx::PgPool;

use super::support::{ORDER_PLACED_V1, Probe, advance, clock, count, dispatcher, row, t0, write};
use crate::{EventConsumer, purge_processed};

const DAY: i64 = 86_400;
const THIRTY_DAYS: Duration = Duration::from_hours(30 * 24);

#[sqlx::test(migrations = "../../migrations")]
async fn p9_only_events_processed_more_than_the_retention_ago_are_deleted(pool: PgPool) {
    let clock = clock();
    let probe = Probe::new("audit", ORDER_PLACED_V1);
    let d = dispatcher(
        &pool,
        &clock,
        vec![probe as std::sync::Arc<dyn EventConsumer>],
    );

    let old_done = write(&pool, &clock, "OrderPlaced", 1).await;
    let edge_done = write(&pool, &clock, "OrderPlaced", 1).await;
    d.run_once().await.unwrap(); // keduanya diproses di t0
    advance(&clock, DAY);
    let recent_done = write(&pool, &clock, "OrderPlaced", 1).await;
    d.run_once().await.unwrap(); // diproses di t0 + 1 hari
    // Event mati dan Event menunggu yang sangat tua.
    let dead = write(&pool, &clock, "OrderPlaced", 1).await;
    let waiting = write(&pool, &clock, "Unrouted", 1).await;
    sqlx::query!(
        "UPDATE outbox_events SET dead_at = $2, processed_at = NULL WHERE id = $1",
        dead.as_uuid(),
        t0()
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE outbox_events SET processed_at = NULL, next_attempt_at = $2 WHERE id = $1",
        waiting.as_uuid(),
        t0() + Duration::from_hours(10 * 365 * 24)
    )
    .execute(&pool)
    .await
    .unwrap();

    // t = t0 + 30 hari: old_done dan edge_done tepat 30 hari (belum "lebih dari"), recent_done 29 hari.
    advance(&clock, 29 * DAY);
    assert_eq!(
        purge_processed(&pool, &clock, THIRTY_DAYS).await.unwrap(),
        0
    );
    advance(&clock, 1); // t = t0 + 31 hari: yang diproses di t0 kini > 30 hari
    assert_eq!(
        purge_processed(&pool, &clock, THIRTY_DAYS).await.unwrap(),
        2
    );
    let remaining: Vec<EventId> = {
        let mut kept = Vec::new();
        for id in [old_done, edge_done, recent_done, dead, waiting] {
            let exists = sqlx::query_scalar!(
                r#"SELECT count(*) AS "n!" FROM outbox_events WHERE id = $1"#,
                id.as_uuid()
            )
            .fetch_one(&pool)
            .await
            .unwrap();
            if exists == 1 {
                kept.push(id);
            }
        }
        kept
    };
    assert_eq!(remaining, vec![recent_done, dead, waiting]);
    assert!(row(&pool, dead).await.dead_at.is_some());
    assert!(row(&pool, recent_done).await.processed_at.is_some());
}

#[sqlx::test(migrations = "../../migrations")]
async fn purge_deletes_in_batches_of_at_most_a_thousand_until_nothing_is_left(pool: PgPool) {
    let clock = clock();
    // 2.500 baris diproses di t0, disisipkan dalam satu transaksi.
    let mut tx = pool.begin().await.unwrap();
    for _ in 0..2500 {
        sqlx::query!(
            "INSERT INTO outbox_events
                (id, event_type, event_version, occurred_at, actor_kind, payload, next_attempt_at,
                 processed_at, created_at, updated_at)
             VALUES ($2, 'OrderPlaced', 1, $1, 'system', '{}'::jsonb, $1, $1, $1, $1)",
            t0(),
            EventId::new().as_uuid()
        )
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    advance(&clock, 40 * DAY);
    assert_eq!(count(&pool).await, 2500);
    assert_eq!(
        purge_processed(&pool, &clock, THIRTY_DAYS).await.unwrap(),
        2500
    );
    assert_eq!(count(&pool).await, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn retention_longer_than_history_deletes_nothing_and_does_not_panic(pool: PgPool) {
    let clock = clock();
    write(&pool, &clock, "OrderPlaced", 1).await;
    assert_eq!(
        purge_processed(&pool, &clock, Duration::MAX).await.unwrap(),
        0
    );
}
