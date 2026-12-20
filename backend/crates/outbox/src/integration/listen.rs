//! TC-063: pemicu `LISTEN/NOTIFY` dan polling cadangan (Requirement 6).

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::json;
use shared_kernel::{EventId, SystemClock};
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;

use super::support::{ORDER_PLACED_V1, Probe};
use crate::{
    Actor, Dispatcher, DispatcherConfig, Event, EventConsumer, HandleFuture, NewEvent,
    Subscription, write_event,
};

/// Mencatat saat setiap Event diterima.
struct Stopwatch {
    seen: Mutex<Vec<(EventId, Instant)>>,
}

impl EventConsumer for Stopwatch {
    fn name(&self) -> &'static str {
        "stopwatch"
    }

    fn subscriptions(&self) -> &'static [Subscription] {
        ORDER_PLACED_V1
    }

    fn handle<'a>(&'a self, event: &'a Event) -> HandleFuture<'a> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((event.id, Instant::now()));
        Box::pin(async { Ok(()) })
    }
}

fn real_dispatcher(pool: &PgPool, consumer: Arc<dyn EventConsumer>, every: Duration) -> Dispatcher {
    let cfg = DispatcherConfig {
        poll: every,
        ..DispatcherConfig::default()
    };
    Dispatcher::new(pool.clone(), Arc::new(SystemClock), vec![consumer], cfg).unwrap()
}

// Req 6.4: 95% Event mulai diantar < 2 detik sejak commit. Polling dibuat lambat (30 s) supaya
// yang terukur adalah jalur NOTIFY.
#[sqlx::test(migrations = "../../migrations")]
async fn p95_delivery_latency_via_notify_is_under_two_seconds(pool: PgPool) {
    let watch = Arc::new(Stopwatch {
        seen: Mutex::new(Vec::new()),
    });
    let d = real_dispatcher(
        &pool,
        Arc::clone(&watch) as Arc<dyn EventConsumer>,
        Duration::from_secs(30),
    );
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    let producer = async {
        // Beri waktu LISTEN tersambung sebelum event pertama.
        tokio::time::sleep(Duration::from_millis(500)).await;
        let mut committed = Vec::new();
        for _ in 0..200 {
            let mut tx = pool.begin().await.unwrap();
            let event =
                NewEvent::new(&SystemClock, "OrderPlaced", 1, Actor::system(), json!({})).unwrap();
            let id = write_event(&mut tx, event).await.unwrap();
            tx.commit().await.unwrap();
            committed.push((id, Instant::now()));
        }
        // Tunggu sampai semua tiba (atas 10 detik).
        let deadline = Instant::now() + Duration::from_secs(10);
        while watch.seen.lock().unwrap().len() < 200 && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        stop.cancel();
        committed
    };
    let (run, committed) = tokio::join!(d.run_until_cancelled(cancel), producer);
    run.unwrap();

    let seen = watch.seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 200, "semua event harus tiba");
    let mut latencies: Vec<Duration> = committed
        .iter()
        .map(|(id, at)| {
            let (_, got) = seen
                .iter()
                .find(|(seen_id, _)| seen_id == id)
                .expect("event tiba");
            got.saturating_duration_since(*at)
        })
        .collect();
    latencies.sort();
    let p95 = latencies[189];
    assert!(p95 < Duration::from_secs(2), "p95 = {p95:?}");
}

// Req 6.2: tanpa sinyal pun, polling tetap mengantar. Event disisipkan tanpa `pg_notify`.
#[sqlx::test(migrations = "../../migrations")]
async fn polling_delivers_events_even_without_any_notify(pool: PgPool) {
    let probe = Probe::new("audit", ORDER_PLACED_V1);
    let d = real_dispatcher(
        &pool,
        Arc::clone(&probe) as Arc<dyn EventConsumer>,
        Duration::from_millis(100),
    );
    let cancel = CancellationToken::new();
    let stop = cancel.clone();
    let producer = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let now = shared_kernel::Clock::now(&SystemClock);
        let id = EventId::new();
        sqlx::query!(
            "INSERT INTO outbox_events
                (id, event_type, event_version, occurred_at, actor_kind, payload, next_attempt_at,
                 created_at, updated_at)
             VALUES ($1, 'OrderPlaced', 1, $2, 'system', '{}'::jsonb, $2, $2, $2)",
            id.as_uuid(),
            now
        )
        .execute(&pool)
        .await
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while probe.call_count() == 0 && Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        stop.cancel();
        id
    };
    let (run, id) = tokio::join!(d.run_until_cancelled(cancel), producer);
    run.unwrap();
    assert_eq!(probe.calls(), vec![id]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn database_failure_ends_the_loop_with_outbox_db_so_the_supervisor_can_back_off(
    pool: PgPool,
) {
    use shared_kernel::DomainError;
    let probe = Probe::new("audit", ORDER_PLACED_V1);
    let d = real_dispatcher(
        &pool,
        probe as Arc<dyn EventConsumer>,
        Duration::from_millis(50),
    );
    sqlx::query!("DROP TABLE outbox_events")
        .execute(&pool)
        .await
        .unwrap();
    let error = d
        .run_until_cancelled(CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(error.code(), "OUTBOX_DB");
}

// Pool tertutup: LISTEN gagal tersambung (log peringatan), lalu database gagal menutup putaran.
#[sqlx::test(migrations = "../../migrations")]
async fn closed_pool_fails_listen_and_surfaces_outbox_db(pool: PgPool) {
    use shared_kernel::DomainError;
    let logs = super::support::LogCapture::default();
    let _guard = logs.install();
    let d = real_dispatcher(
        &pool,
        Probe::new("audit", ORDER_PLACED_V1),
        Duration::from_millis(50),
    );
    pool.close().await;
    let error = d
        .run_until_cancelled(CancellationToken::new())
        .await
        .unwrap_err();
    assert_eq!(error.code(), "OUTBOX_DB");
    assert!(logs.text().contains("outbox_listen_failed"));
}
