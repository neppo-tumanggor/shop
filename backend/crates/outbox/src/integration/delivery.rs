//! TC-058, TC-059: pengantaran normal dan coba ulang sebagian (P2, P10).

use std::sync::Arc;

use sqlx::PgPool;

use super::support::{
    LogCapture, ORDER_PLACED_V1, Probe, advance, clock, dispatcher, row, t0, write,
};
use crate::{
    ConsumerError, DispatchStats, Dispatcher, DispatcherConfig, EventConsumer, OutboxError,
    Subscription,
};

const PAYMENT_V1: &[Subscription] = &[Subscription {
    event_type: "PaymentConfirmed",
    max_version: 1,
}];

fn arcs(items: &[&Arc<Probe>]) -> Vec<Arc<dyn EventConsumer>> {
    items
        .iter()
        .map(|p| Arc::clone(*p) as Arc<dyn EventConsumer>)
        .collect()
}

#[sqlx::test(migrations = "../../migrations")]
async fn event_goes_to_subscribers_only_and_is_marked_processed(pool: PgPool) {
    let clock = clock();
    let notification = Probe::new("notification", ORDER_PLACED_V1);
    let audit = Probe::new("audit", ORDER_PLACED_V1);
    let payments = Probe::new("payments", PAYMENT_V1);
    let d = dispatcher(&pool, &clock, arcs(&[&notification, &audit, &payments]));
    let id = write(&pool, &clock, "OrderPlaced", 1).await;

    let stats = d.run_once().await.unwrap();
    assert_eq!(
        stats,
        DispatchStats {
            claimed: 1,
            delivered: 1,
            retried: 0,
            dead: 0
        }
    );
    assert_eq!((notification.calls(), audit.calls()), (vec![id], vec![id]));
    assert_eq!(payments.call_count(), 0);
    let r = row(&pool, id).await;
    assert_eq!(r.processed_at, Some(t0()));
    assert_eq!(r.locked_until, None);
    let mut done = r.delivered_to.clone();
    done.sort();
    assert_eq!(done, ["audit", "notification"]);
    // Sudah diproses: putaran berikutnya tidak mengambilnya lagi.
    assert_eq!(d.run_once().await.unwrap().claimed, 0);
    assert_eq!(notification.call_count(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn event_without_subscribers_is_processed_and_warned_once_per_type(pool: PgPool) {
    let logs = LogCapture::default();
    let _guard = logs.install();
    let clock = clock();
    let d = dispatcher(&pool, &clock, vec![]);
    let first = write(&pool, &clock, "Orphaned", 1).await;
    let second = write(&pool, &clock, "Orphaned", 1).await;
    let other = write(&pool, &clock, "AlsoOrphaned", 1).await;

    assert_eq!(d.run_once().await.unwrap().delivered, 3);
    for id in [first, second, other] {
        assert!(row(&pool, id).await.processed_at.is_some());
    }
    let text = logs.text();
    assert_eq!(text.matches("outbox_no_subscribers").count(), 2, "{text}");
    assert!(text.contains("WARN"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn already_delivered_consumers_are_not_called_again_and_all_done_marks_processed(
    pool: PgPool,
) {
    let clock = clock();
    let audit = Probe::new("audit", ORDER_PLACED_V1);
    let d = dispatcher(&pool, &clock, arcs(&[&audit]));
    let id = write(&pool, &clock, "OrderPlaced", 1).await;
    // Seolah crash setelah Consumer sukses tetapi sebelum hasil disimpan.
    sqlx::query!(
        "UPDATE outbox_events SET delivered_to = ARRAY['audit'] WHERE id = $1",
        id.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(d.run_once().await.unwrap().delivered, 1);
    assert_eq!(audit.call_count(), 0);
    assert!(row(&pool, id).await.processed_at.is_some());
}

// TC-059 / P2: yang sukses tidak dipanggil ulang; jeda 2, 4, 8 detik di waktu virtual.
#[sqlx::test(migrations = "../../migrations")]
async fn p2_only_the_failing_consumer_is_retried_with_doubling_delays(pool: PgPool) {
    let clock = clock();
    let retry = || Err(ConsumerError::Retryable { code: "SMTP_DOWN" });
    let notification = Probe::scripted(
        "notification",
        ORDER_PLACED_V1,
        [retry(), retry(), retry()],
        Ok(()),
    );
    let audit = Probe::new("audit", ORDER_PLACED_V1);
    let d = dispatcher(&pool, &clock, arcs(&[&notification, &audit]));
    let id = write(&pool, &clock, "OrderPlaced", 1).await;

    let first = d.run_once().await.unwrap();
    assert_eq!((first.retried, first.delivered), (1, 0));
    let r = row(&pool, id).await;
    assert_eq!(
        (r.attempts, r.next_attempt_at),
        (1, t0() + std::time::Duration::from_secs(2))
    );
    assert_eq!(r.delivered_to, ["audit"]);
    assert_eq!(r.last_error_code.as_deref(), Some("SMTP_DOWN"));
    assert_eq!(r.locked_until, None);

    advance(&clock, 1);
    assert_eq!(d.run_once().await.unwrap().claimed, 0, "belum jatuh tempo");
    advance(&clock, 1); // t = 2
    assert_eq!(d.run_once().await.unwrap().retried, 1);
    assert_eq!(
        row(&pool, id).await.next_attempt_at,
        t0() + std::time::Duration::from_secs(2 + 4)
    );
    advance(&clock, 4); // t = 6
    assert_eq!(d.run_once().await.unwrap().retried, 1);
    assert_eq!(
        row(&pool, id).await.next_attempt_at,
        t0() + std::time::Duration::from_secs(6 + 8)
    );
    advance(&clock, 8); // t = 14
    assert_eq!(d.run_once().await.unwrap().delivered, 1);

    assert_eq!(notification.call_count(), 4);
    assert_eq!(
        audit.call_count(),
        1,
        "Consumer yang sudah berhasil tidak dipanggil ulang"
    );
    let r = row(&pool, id).await;
    assert_eq!(
        r.processed_at,
        Some(t0() + std::time::Duration::from_secs(14))
    );
    assert_eq!(r.attempts, 3);
    assert_eq!(r.delivered_to.len(), 2);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_failing_consumer_does_not_delay_the_others_in_the_same_pass(pool: PgPool) {
    let clock = clock();
    let broken = Probe::scripted(
        "a_broken",
        ORDER_PLACED_V1,
        [],
        Err(ConsumerError::Retryable { code: "X" }),
    );
    let healthy = Probe::new("b_healthy", ORDER_PLACED_V1);
    let d = dispatcher(&pool, &clock, arcs(&[&broken, &healthy]));
    write(&pool, &clock, "OrderPlaced", 1).await;
    d.run_once().await.unwrap();
    assert_eq!((broken.call_count(), healthy.call_count()), (1, 1));
}

// P10: tanpa kegagalan, urutan antar = (jatuh tempo, id).
#[sqlx::test(migrations = "../../migrations")]
async fn p10_delivery_order_follows_due_time_then_id(pool: PgPool) {
    let clock = clock();
    let probe = Probe::new("audit", ORDER_PLACED_V1);
    let d = dispatcher(&pool, &clock, arcs(&[&probe]));
    let mut expected = Vec::new();
    for _ in 0..5 {
        expected.push(write(&pool, &clock, "OrderPlaced", 1).await);
        advance(&clock, 1);
    }
    d.run_once().await.unwrap();
    assert_eq!(probe.calls(), expected);
}

#[sqlx::test(migrations = "../../migrations")]
async fn batch_limit_is_respected_and_remaining_events_wait_for_the_next_pass(pool: PgPool) {
    let clock = clock();
    let probe = Probe::new("audit", ORDER_PLACED_V1);
    let cfg = DispatcherConfig {
        batch: 3,
        ..DispatcherConfig::default()
    };
    let d = Dispatcher::new(pool.clone(), Arc::new(clock.clone()), arcs(&[&probe]), cfg).unwrap();
    for _ in 0..7 {
        write(&pool, &clock, "OrderPlaced", 1).await;
    }
    let counts: Vec<u32> = vec![
        d.run_once().await.unwrap().claimed,
        d.run_once().await.unwrap().claimed,
        d.run_once().await.unwrap().claimed,
        d.run_once().await.unwrap().claimed,
    ];
    assert_eq!(counts, [3, 3, 1, 0]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn duplicate_consumer_names_are_rejected_at_construction(pool: PgPool) {
    let one = Probe::new("audit", ORDER_PLACED_V1);
    let two = Probe::new("audit", PAYMENT_V1);
    let result = Dispatcher::new(
        pool,
        Arc::new(clock()),
        arcs(&[&one, &two]),
        DispatcherConfig::default(),
    );
    assert!(matches!(result, Err(OutboxError::ConsumerNameDuplicate)));
}

/// Consumer yang meminta berhenti setelah `after` Event.
struct StopsAfter {
    token: tokio_util::sync::CancellationToken,
    seen: std::sync::atomic::AtomicUsize,
    after: usize,
}

impl EventConsumer for StopsAfter {
    fn name(&self) -> &'static str {
        "stops_after"
    }

    fn subscriptions(&self) -> &'static [Subscription] {
        ORDER_PLACED_V1
    }

    fn handle<'a>(&'a self, _event: &'a crate::Event) -> crate::HandleFuture<'a> {
        let seen = self.seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if seen >= self.after {
            self.token.cancel();
        }
        Box::pin(async { Ok(()) })
    }
}

// Batch penuh berarti mungkin masih ada sisa: putaran diulang segera, tanpa menunggu polling.
#[sqlx::test(migrations = "../../migrations")]
async fn a_full_batch_is_followed_immediately_by_another_pass_without_waiting_for_the_poll(
    pool: PgPool,
) {
    let clock = clock();
    let cancel = tokio_util::sync::CancellationToken::new();
    let consumer = Arc::new(StopsAfter {
        token: cancel.clone(),
        seen: std::sync::atomic::AtomicUsize::new(0),
        after: 5,
    });
    let cfg = DispatcherConfig {
        batch: 2,
        poll: std::time::Duration::from_secs(300),
        ..DispatcherConfig::default()
    };
    let d = Dispatcher::new(
        pool.clone(),
        Arc::new(clock.clone()),
        vec![Arc::clone(&consumer) as Arc<dyn EventConsumer>],
        cfg,
    )
    .unwrap();
    for _ in 0..5 {
        write(&pool, &clock, "OrderPlaced", 1).await;
    }
    let run = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        d.run_until_cancelled(cancel),
    );
    run.await
        .expect("harus selesai tanpa menunggu polling 300 detik")
        .unwrap();
    assert_eq!(consumer.seen.load(std::sync::atomic::Ordering::SeqCst), 5);
}
