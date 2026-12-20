//! TC-061, TC-062: kegagalan permanen, versi tak didukung, batas usia, SMTP mati 2 jam (P4).

use std::sync::Arc;

use shared_kernel::{Clock, ManualClock};
use sqlx::PgPool;

use super::support::{
    LogCapture, ORDER_PLACED_V1, Probe, advance, clock, dispatcher, row, t0, write,
};
use crate::{
    ConsumerError, Event, EventConsumer, HandleFuture, Subscription, queue_stats, retry::MAX_AGE,
};

fn arc(p: &Arc<Probe>) -> Vec<Arc<dyn EventConsumer>> {
    vec![Arc::clone(p) as Arc<dyn EventConsumer>]
}

#[sqlx::test(migrations = "../../migrations")]
async fn permanent_failure_kills_the_event_logs_an_error_without_payload_and_stops_retrying(
    pool: PgPool,
) {
    let logs = LogCapture::default();
    let _guard = logs.install();
    let clock = clock();
    let probe = Probe::scripted(
        "notification",
        ORDER_PLACED_V1,
        [],
        Err(ConsumerError::Permanent {
            code: "NO_RECIPIENT",
        }),
    );
    let d = dispatcher(&pool, &clock, arc(&probe));
    let id = write(&pool, &clock, "OrderPlaced", 1).await;

    let stats = d.run_once().await.unwrap();
    assert_eq!((stats.dead, stats.retried, stats.delivered), (1, 0, 0));
    let r = row(&pool, id).await;
    assert_eq!(r.dead_at, Some(t0()));
    assert_eq!(
        (r.processed_at, r.locked_until, r.attempts),
        (None, None, 1)
    );
    assert_eq!(r.last_error_code.as_deref(), Some("NO_RECIPIENT"));
    let text = logs.text();
    assert!(
        text.contains("outbox_event_dead") && text.contains("ERROR"),
        "{text}"
    );
    assert!(
        text.contains(&id.to_string())
            && text.contains("NO_RECIPIENT")
            && text.contains("notification")
    );
    assert!(
        !text.contains("\"n\""),
        "payload tidak boleh ikut log: {text}"
    );

    advance(&clock, 10_000);
    assert_eq!(d.run_once().await.unwrap().claimed, 0);
    assert_eq!(probe.call_count(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn event_newer_than_the_consumer_supports_dies_without_calling_it(pool: PgPool) {
    let clock = clock();
    let probe = Probe::new("notification", ORDER_PLACED_V1);
    let d = dispatcher(&pool, &clock, arc(&probe));
    let newer = write(&pool, &clock, "OrderPlaced", 2).await;
    let same = write(&pool, &clock, "OrderPlaced", 1).await;
    let stats = d.run_once().await.unwrap();
    assert_eq!((stats.dead, stats.delivered), (1, 1));
    assert_eq!(
        row(&pool, newer).await.last_error_code.as_deref(),
        Some("EVENT_VERSION_UNSUPPORTED")
    );
    assert!(row(&pool, newer).await.dead_at.is_some());
    assert_eq!(probe.calls(), vec![same]);
}

// P4: usia batas 72 jam; juga menghitung jumlah percobaan (~290).
#[sqlx::test(migrations = "../../migrations")]
async fn p4_retryable_failure_dies_once_the_event_is_72_hours_old(pool: PgPool) {
    let clock = clock();
    let probe = Probe::scripted(
        "notification",
        ORDER_PLACED_V1,
        [],
        Err(ConsumerError::Retryable { code: "SMTP_DOWN" }),
    );
    let d = dispatcher(&pool, &clock, arc(&probe));
    let id = write(&pool, &clock, "OrderPlaced", 1).await;
    let mut steps = 0;
    loop {
        d.run_once().await.unwrap();
        let r = row(&pool, id).await;
        if r.dead_at.is_some() {
            break;
        }
        assert!(r.processed_at.is_none());
        let wait = (r.next_attempt_at - clock.now()).whole_seconds();
        advance(&clock, wait);
        steps += 1;
        assert!(steps < 400, "tidak berhenti");
    }
    let r = row(&pool, id).await;
    assert!(
        clock.now() - t0() >= time::Duration::seconds(i64::try_from(MAX_AGE.as_secs()).unwrap())
    );
    assert!(
        (280..=300).contains(&r.attempts),
        "attempts = {}",
        r.attempts
    );
    assert_eq!(r.processed_at, None);
    assert_eq!(d.run_once().await.unwrap().claimed, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn queue_stats_counts_waiting_oldest_dead_and_leased(pool: PgPool) {
    let clock = clock();
    let empty = queue_stats(&pool, &clock).await.unwrap();
    assert_eq!(
        (
            empty.waiting,
            empty.oldest_waiting_age,
            empty.dead,
            empty.leased
        ),
        (0, None, 0, 0)
    );

    let probe = Probe::scripted(
        "notification",
        ORDER_PLACED_V1,
        [Err(ConsumerError::Permanent { code: "X" })],
        Ok(()),
    );
    let d = dispatcher(&pool, &clock, arc(&probe));
    write(&pool, &clock, "OrderPlaced", 1).await; // akan mati
    d.run_once().await.unwrap();
    advance(&clock, 30);
    write(&pool, &clock, "OrderPlaced", 1).await; // menunggu
    advance(&clock, 30);
    let leased = write(&pool, &clock, "OrderPlaced", 1).await;
    sqlx::query!(
        "UPDATE outbox_events SET locked_until = $2 WHERE id = $1",
        leased.as_uuid(),
        t0() + std::time::Duration::from_secs(500)
    )
    .execute(&pool)
    .await
    .unwrap();
    advance(&clock, 30);

    let stats = queue_stats(&pool, &clock).await.unwrap();
    assert_eq!(stats.waiting, 2);
    assert_eq!(stats.dead, 1);
    assert_eq!(stats.leased, 1);
    assert_eq!(
        stats.oldest_waiting_age,
        Some(std::time::Duration::from_secs(60))
    );
}

/// Consumer yang gagal sementara sampai jam mencapai `recover_at`, lalu sukses; mencatat sukses.
struct FlakyUntil {
    clock: ManualClock,
    recover_at: shared_kernel::Timestamp,
    successes: std::sync::Mutex<Vec<shared_kernel::EventId>>,
}

impl EventConsumer for FlakyUntil {
    fn name(&self) -> &'static str {
        "smtp"
    }

    fn subscriptions(&self) -> &'static [Subscription] {
        ORDER_PLACED_V1
    }

    fn handle<'a>(&'a self, event: &'a Event) -> HandleFuture<'a> {
        let result = if self.clock.now() < self.recover_at {
            Err(ConsumerError::Retryable { code: "SMTP_DOWN" })
        } else {
            self.successes.lock().unwrap().push(event.id);
            Ok(())
        };
        Box::pin(async move { result })
    }
}

// TC-062 / QS-3: SMTP mati 2 jam virtual, tidak ada event hilang atau sukses dua kali.
#[sqlx::test(migrations = "../../migrations")]
async fn qs3_two_hour_smtp_outage_loses_nothing_and_delivers_each_event_once(pool: PgPool) {
    let clock = clock();
    let flaky = Arc::new(FlakyUntil {
        clock: clock.clone(),
        recover_at: t0() + std::time::Duration::from_hours(2),
        successes: std::sync::Mutex::new(Vec::new()),
    });
    let d = dispatcher(
        &pool,
        &clock,
        vec![Arc::clone(&flaky) as Arc<dyn EventConsumer>],
    );
    let mut ids = Vec::new();
    for _ in 0..30 {
        ids.push(write(&pool, &clock, "OrderPlaced", 1).await);
    }
    for _ in 0..600 {
        d.run_once().await.unwrap();
        advance(&clock, 30);
    }
    let mut delivered = flaky.successes.lock().unwrap().clone();
    delivered.sort();
    ids.sort();
    assert_eq!(delivered, ids, "tiap event sukses tepat satu kali");
    let stats = queue_stats(&pool, &clock).await.unwrap();
    assert_eq!((stats.waiting, stats.dead), (0, 0));
}

// Skema dilanggar di luar migrasi: baris rusak mati dengan kode stabil, tidak menyumbat antrean.
#[sqlx::test(migrations = "../../migrations")]
async fn rows_that_violate_the_schema_die_as_corrupt_instead_of_blocking_the_queue(pool: PgPool) {
    let clock = clock();
    let probe = Probe::new("notification", ORDER_PLACED_V1);
    let d = dispatcher(&pool, &clock, arc(&probe));
    sqlx::query!("ALTER TABLE outbox_events DROP CONSTRAINT outbox_events_actor_kind_check")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("ALTER TABLE outbox_events DROP CONSTRAINT outbox_events_event_version_check")
        .execute(&pool)
        .await
        .unwrap();
    let insert = |kind: &'static str, version: i16| {
        let pool = pool.clone();
        async move {
            let id = shared_kernel::EventId::new();
            sqlx::query!(
                "INSERT INTO outbox_events
                    (id, event_type, event_version, occurred_at, actor_kind, actor_id, payload,
                     next_attempt_at, created_at, updated_at)
                 VALUES ($1, 'OrderPlaced', $3, $2, $4, $5, '{}'::jsonb, $2, $2, $2)",
                id.as_uuid(),
                t0(),
                version,
                kind,
                (kind != "system").then(sqlx::types::Uuid::now_v7),
            )
            .execute(&pool)
            .await
            .unwrap();
            id
        }
    };
    let bad_actor = insert("root", 1).await;
    let bad_version = insert("system", 0).await;
    let good = insert("system", 1).await;

    let stats = d.run_once().await.unwrap();
    assert_eq!((stats.dead, stats.delivered), (2, 1));
    for id in [bad_actor, bad_version] {
        let r = row(&pool, id).await;
        assert!(r.dead_at.is_some());
        assert_eq!(r.last_error_code.as_deref(), Some("EVENT_CORRUPT"));
    }
    assert_eq!(probe.calls(), vec![good]);
}
