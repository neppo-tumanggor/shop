//! TC-060: Lease, saling eksklusif, dan hasil dari Lease lama (P5, P6).

use std::sync::Arc;

use shared_kernel::EventId;
use sqlx::PgPool;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use super::support::{ORDER_PLACED_V1, Probe, advance, clock, dispatcher, row, t0, write};
use crate::{DispatcherConfig, Event, EventConsumer, HandleFuture, Subscription};

/// Consumer yang berhenti di dalam `handle` sampai `gate` dibuka.
struct Gated {
    entered: Arc<Notify>,
    gate: Arc<Notify>,
}

impl EventConsumer for Gated {
    fn name(&self) -> &'static str {
        "gated"
    }

    fn subscriptions(&self) -> &'static [Subscription] {
        ORDER_PLACED_V1
    }

    fn handle<'a>(&'a self, _event: &'a Event) -> HandleFuture<'a> {
        Box::pin(async move {
            self.entered.notify_one();
            self.gate.notified().await;
            Ok(())
        })
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn p5_two_concurrent_dispatchers_never_handle_the_same_event_twice(pool: PgPool) {
    let clock = clock();
    let probe = Probe::new("audit", ORDER_PLACED_V1);
    let a = dispatcher(
        &pool,
        &clock,
        vec![Arc::clone(&probe) as Arc<dyn EventConsumer>],
    );
    let b = dispatcher(
        &pool,
        &clock,
        vec![Arc::clone(&probe) as Arc<dyn EventConsumer>],
    );
    for _ in 0..30 {
        write(&pool, &clock, "OrderPlaced", 1).await;
    }
    let (ra, rb) = tokio::join!(a.run_once(), b.run_once());
    let (ra, rb) = (ra.unwrap(), rb.unwrap());
    assert_eq!(ra.claimed + rb.claimed, 30);
    let mut calls: Vec<EventId> = probe.calls();
    calls.sort();
    calls.dedup();
    assert_eq!(calls.len(), 30);
    assert_eq!(probe.call_count(), 30);
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_leased_event_is_invisible_to_others_until_the_lease_expires(pool: PgPool) {
    let clock = clock();
    let probe = Probe::new("audit", ORDER_PLACED_V1);
    let d = dispatcher(
        &pool,
        &clock,
        vec![Arc::clone(&probe) as Arc<dyn EventConsumer>],
    );
    let id = write(&pool, &clock, "OrderPlaced", 1).await;
    // Dispatcher lain mengklaim lalu mati: Lease 60 detik tertinggal.
    sqlx::query!(
        "UPDATE outbox_events SET locked_until = $2 WHERE id = $1",
        id.as_uuid(),
        t0() + std::time::Duration::from_secs(60)
    )
    .execute(&pool)
    .await
    .unwrap();
    advance(&clock, 59);
    assert_eq!(
        d.run_once().await.unwrap().claimed,
        0,
        "P6: tidak sebelum locked_until"
    );
    advance(&clock, 1);
    assert_eq!(
        d.run_once().await.unwrap().delivered,
        1,
        "P6: diambil lagi setelah locked_until"
    );
    assert_eq!(probe.calls(), vec![id]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn claim_sets_a_sixty_second_lease_and_a_lease_blocks_a_second_dispatcher(pool: PgPool) {
    let clock = clock();
    let entered = Arc::new(Notify::new());
    let gate = Arc::new(Notify::new());
    let gated = Arc::new(Gated {
        entered: Arc::clone(&entered),
        gate: Arc::clone(&gate),
    });
    let a = dispatcher(&pool, &clock, vec![gated as Arc<dyn EventConsumer>]);
    let b = dispatcher(
        &pool,
        &clock,
        vec![Probe::new("audit", ORDER_PLACED_V1) as Arc<dyn EventConsumer>],
    );
    let id = write(&pool, &clock, "OrderPlaced", 1).await;

    let driver = async {
        entered.notified().await;
        let held = row(&pool, id).await;
        assert_eq!(
            held.locked_until,
            Some(t0() + std::time::Duration::from_secs(60))
        );
        // Dispatcher kedua tidak mendapat apa-apa selama Event masih di-Lease.
        let second = b.run_once().await.unwrap();
        gate.notify_one();
        second.claimed
    };
    let (first, second_claimed) = tokio::join!(a.run_once(), driver);
    assert_eq!(second_claimed, 0);
    assert_eq!(first.unwrap().delivered, 1);
    assert_eq!(row(&pool, id).await.locked_until, None);
}

#[sqlx::test(migrations = "../../migrations")]
async fn result_from_a_lease_that_moved_on_is_ignored_with_a_warning(pool: PgPool) {
    let logs = super::support::LogCapture::default();
    let _guard = logs.install();
    let clock = clock();
    let entered = Arc::new(Notify::new());
    let gate = Arc::new(Notify::new());
    let slow = Arc::new(Gated {
        entered: Arc::clone(&entered),
        gate: Arc::clone(&gate),
    });
    let a = dispatcher(&pool, &clock, vec![slow as Arc<dyn EventConsumer>]);
    let fast_probe = Probe::new("audit", ORDER_PLACED_V1);
    let b = dispatcher(
        &pool,
        &clock,
        vec![Arc::clone(&fast_probe) as Arc<dyn EventConsumer>],
    );
    let id = write(&pool, &clock, "OrderPlaced", 1).await;

    let driver = async {
        entered.notified().await;
        advance(&clock, 61); // Lease A habis; B mengambil alih dan menyelesaikan.
        let taken = b.run_once().await.unwrap();
        gate.notify_one(); // A baru selesai sekarang.
        taken
    };
    let (stale, taken) = tokio::join!(a.run_once(), driver);
    assert_eq!(taken.delivered, 1);
    let stale = stale.unwrap();
    assert_eq!(
        (stale.claimed, stale.delivered),
        (1, 0),
        "hasil Lease lama dibuang"
    );
    let r = row(&pool, id).await;
    assert_eq!(
        r.delivered_to,
        ["audit"],
        "baris hanya berisi hasil pemegang Lease sah"
    );
    assert!(logs.text().contains("outbox_lease_lost"));
}

/// Consumer yang meminta pembatalan saat Event pertama diproses.
struct CancelsOnHandle {
    token: CancellationToken,
}

impl EventConsumer for CancelsOnHandle {
    fn name(&self) -> &'static str {
        "canceller"
    }

    fn subscriptions(&self) -> &'static [Subscription] {
        ORDER_PLACED_V1
    }

    fn handle<'a>(&'a self, _event: &'a Event) -> HandleFuture<'a> {
        self.token.cancel();
        Box::pin(async { Ok(()) })
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn cancellation_stops_between_events_and_releases_the_remaining_leases(pool: PgPool) {
    let clock = clock();
    let cancel = CancellationToken::new();
    let consumer = Arc::new(CancelsOnHandle {
        token: cancel.clone(),
    });
    let d = dispatcher(&pool, &clock, vec![consumer as Arc<dyn EventConsumer>]);
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(write(&pool, &clock, "OrderPlaced", 1).await);
        advance(&clock, 1);
    }
    d.run_until_cancelled(cancel).await.unwrap();

    assert!(
        row(&pool, ids[0]).await.processed_at.is_some(),
        "Event yang berjalan diselesaikan"
    );
    for id in &ids[1..] {
        let r = row(&pool, *id).await;
        assert_eq!(
            (r.processed_at, r.locked_until),
            (None, None),
            "Lease dilepas, bukan digantung"
        );
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn an_already_cancelled_token_returns_without_touching_events(pool: PgPool) {
    let clock = clock();
    let probe = Probe::new("audit", ORDER_PLACED_V1);
    let d = dispatcher(
        &pool,
        &clock,
        vec![Arc::clone(&probe) as Arc<dyn EventConsumer>],
    );
    write(&pool, &clock, "OrderPlaced", 1).await;
    let cancel = CancellationToken::new();
    cancel.cancel();
    d.run_until_cancelled(cancel).await.unwrap();
    assert_eq!(probe.call_count(), 0);
    let _ = DispatcherConfig::default();
}
