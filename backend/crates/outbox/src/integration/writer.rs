//! TC-057: penulisan atomik, rollback, dan ID ganda (P1, P8).

use serde_json::json;
use shared_kernel::DomainError;
use sqlx::PgPool;

use super::support::{clock, count, row, t0};
use crate::{Actor, NewEvent, OutboxError, write_event};

fn event(clock: &shared_kernel::ManualClock, event_type: &str) -> NewEvent {
    NewEvent::new(
        clock,
        event_type,
        1,
        Actor::system(),
        json!({"order": "abc"}),
    )
    .expect("sah")
}

#[sqlx::test(migrations = "../../migrations")]
async fn committed_event_is_pending_and_due_at_occurred_at(pool: PgPool) {
    let clock = clock();
    let mut tx = pool.begin().await.unwrap();
    let id = write_event(&mut tx, event(&clock, "OrderPlaced"))
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let r = row(&pool, id).await;
    assert_eq!(
        (r.processed_at, r.dead_at, r.locked_until),
        (None, None, None)
    );
    assert_eq!((r.attempts, r.next_attempt_at), (0, t0()));
    assert_eq!(r.delivered_to, Vec::<String>::new());
    let created = sqlx::query!(
        r#"SELECT event_version AS "v!", actor_kind AS "k!", created_at AS "c!", updated_at AS "u!",
                  payload AS "p!" FROM outbox_events WHERE id = $1"#,
        id.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (created.v, created.k.as_str(), created.c, created.u),
        (1, "system", t0(), t0())
    );
    assert_eq!(created.p, json!({"order": "abc"}));
}

#[sqlx::test(migrations = "../../migrations")]
async fn rolled_back_event_is_gone_and_commit_keeps_all_of_its_events(pool: PgPool) {
    let clock = clock();
    let mut rolled = pool.begin().await.unwrap();
    write_event(&mut rolled, event(&clock, "OrderPlaced"))
        .await
        .unwrap();
    rolled.rollback().await.unwrap();
    assert_eq!(count(&pool).await, 0);

    let mut tx = pool.begin().await.unwrap();
    for _ in 0..3 {
        write_event(&mut tx, event(&clock, "OrderPlaced"))
            .await
            .unwrap();
    }
    assert_eq!(count(&pool).await, 0, "belum commit: tidak terlihat");
    tx.commit().await.unwrap();
    assert_eq!(count(&pool).await, 3);
}

// P1: rangkaian transaksi campuran commit dan rollback; himpunan baris = event yang di-commit.
#[sqlx::test(migrations = "../../migrations")]
async fn p1_table_equals_union_of_committed_events(pool: PgPool) {
    let clock = clock();
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut expected = std::collections::BTreeSet::new();
    for _ in 0..40 {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let (events, commit) = (
            usize::try_from(seed >> 61).unwrap(),
            (seed >> 33).is_multiple_of(2),
        );
        let mut tx = pool.begin().await.unwrap();
        let mut ids = Vec::new();
        for _ in 0..events {
            ids.push(
                write_event(&mut tx, event(&clock, "OrderPlaced"))
                    .await
                    .unwrap(),
            );
        }
        if commit {
            tx.commit().await.unwrap();
            expected.extend(ids.into_iter().map(|id| id.as_uuid()));
        } else {
            tx.rollback().await.unwrap();
        }
    }
    let stored: std::collections::BTreeSet<_> =
        sqlx::query_scalar!(r#"SELECT id AS "id!" FROM outbox_events"#)
            .fetch_all(&pool)
            .await
            .unwrap()
            .into_iter()
            .collect();
    assert_eq!(stored, expected);
    assert_eq!(i64::try_from(expected.len()).unwrap(), count(&pool).await);
}

// P8: penulisan kedua dengan id sama gagal dan baris pertama utuh.
#[sqlx::test(migrations = "../../migrations")]
async fn p8_duplicate_id_is_rejected_and_first_row_is_untouched(pool: PgPool) {
    let clock = clock();
    let first = event(&clock, "OrderPlaced");
    let mut second = event(&clock, "PaymentConfirmed");
    second.id = first.id();
    let mut tx = pool.begin().await.unwrap();
    let id = write_event(&mut tx, first).await.unwrap();
    tx.commit().await.unwrap();

    let mut tx = pool.begin().await.unwrap();
    let error = write_event(&mut tx, second).await.unwrap_err();
    assert!(matches!(error, OutboxError::EventIdDuplicate), "{error:?}");
    assert_eq!(error.code(), "EVENT_ID_DUPLICATE");
    tx.rollback().await.unwrap();

    let stored = sqlx::query_scalar!(
        r#"SELECT event_type AS "t!" FROM outbox_events WHERE id = $1"#,
        id.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((stored.as_str(), count(&pool).await), ("OrderPlaced", 1));
}

#[sqlx::test(migrations = "../../migrations")]
async fn database_failure_maps_to_outbox_db_without_sql_detail(pool: PgPool) {
    let clock = clock();
    let mut conn = pool.acquire().await.unwrap();
    sqlx::query!("DROP TABLE outbox_events")
        .execute(&mut *conn)
        .await
        .unwrap();
    let error = write_event(&mut conn, event(&clock, "OrderPlaced"))
        .await
        .unwrap_err();
    assert_eq!(error.code(), "OUTBOX_DB");
    assert_eq!(error.to_string(), "OUTBOX_DB");
}

// Req 3.5: NOTIFY hanya diterima setelah commit, dan tidak pernah untuk rollback.
#[sqlx::test(migrations = "../../migrations")]
async fn notify_arrives_only_after_commit(pool: PgPool) {
    use std::time::Duration;
    let clock = clock();
    let mut listener = sqlx::postgres::PgListener::connect_with(&pool)
        .await
        .unwrap();
    listener.listen("outbox_events").await.unwrap();

    let mut rolled = pool.begin().await.unwrap();
    write_event(&mut rolled, event(&clock, "OrderPlaced"))
        .await
        .unwrap();
    rolled.rollback().await.unwrap();
    let none = tokio::time::timeout(Duration::from_millis(300), listener.recv()).await;
    assert!(none.is_err(), "rollback tidak boleh mengirim sinyal");

    let mut tx = pool.begin().await.unwrap();
    write_event(&mut tx, event(&clock, "OrderPlaced"))
        .await
        .unwrap();
    let before_commit = tokio::time::timeout(Duration::from_millis(300), listener.recv()).await;
    assert!(
        before_commit.is_err(),
        "sinyal tidak boleh datang sebelum commit"
    );
    tx.commit().await.unwrap();
    let signal = tokio::time::timeout(Duration::from_secs(5), listener.recv()).await;
    assert_eq!(signal.unwrap().unwrap().channel(), "outbox_events");
}
