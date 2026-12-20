//! TC-063 (bagian koneksi putus): koneksi `LISTEN` diputus paksa, polling tetap mengantar dan
//! sambungan dipulihkan (SPEC-004 Requirement 6.2 dan 6.3).
//!
//! Berkas ini ada di `tests/` (bukan `src/`) karena membaca katalog `pg_stat_activity`, yang
//! bukan tabel `outbox_` dan akan melanggar uji arsitektur bila ada di kode crate.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use outbox::{
    Actor, Dispatcher, DispatcherConfig, Event, EventConsumer, HandleFuture, NewEvent,
    Subscription, write_event,
};
use shared_kernel::{EventId, SystemClock};
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;

// Dependensi pustaka dan dev lain tidak dipakai langsung oleh uji ini.
use proptest as _;
use serde_json as _;
use thiserror as _;
use time as _;
use tracing as _;
use tracing_subscriber as _;

struct Collect(Mutex<Vec<EventId>>);

impl EventConsumer for Collect {
    fn name(&self) -> &'static str {
        "collect"
    }

    fn subscriptions(&self) -> &'static [Subscription] {
        &[Subscription {
            event_type: "OrderPlaced",
            max_version: 1,
        }]
    }

    fn handle<'a>(&'a self, event: &'a Event) -> HandleFuture<'a> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event.id);
        Box::pin(async { Ok(()) })
    }
}

async fn listeners(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM pg_stat_activity
            WHERE datname = current_database() AND query LIKE 'LISTEN%'"#
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn wait_for<F: std::future::Future<Output = bool>>(what: &str, mut check: impl FnMut() -> F) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !check().await {
        assert!(Instant::now() < deadline, "tunggu habis: {what}");
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

async fn publish(pool: &PgPool) -> EventId {
    let mut tx = pool.begin().await.unwrap();
    let event = NewEvent::new(
        &SystemClock,
        "OrderPlaced",
        1,
        Actor::system(),
        serde_json::json!({}),
    )
    .unwrap();
    let id = write_event(&mut tx, event).await.unwrap();
    tx.commit().await.unwrap();
    id
}

#[sqlx::test(migrations = "../../migrations")]
async fn polling_keeps_delivering_and_listen_reconnects_after_the_connection_is_killed(
    pool: PgPool,
) {
    let collect = Arc::new(Collect(Mutex::new(Vec::new())));
    let cfg = DispatcherConfig {
        poll: Duration::from_millis(150),
        ..DispatcherConfig::default()
    };
    let d = Dispatcher::new(
        pool.clone(),
        Arc::new(SystemClock),
        vec![Arc::clone(&collect) as Arc<dyn EventConsumer>],
        cfg,
    )
    .unwrap();
    let cancel = CancellationToken::new();
    let stop = cancel.clone();

    let driver = async {
        wait_for("LISTEN tersambung", || async {
            listeners(&pool).await >= 1
        })
        .await;
        let before = publish(&pool).await;
        wait_for("event pertama", || async {
            collect.0.lock().unwrap().contains(&before)
        })
        .await;

        let killed = sqlx::query_scalar!(
            r#"SELECT count(pg_terminate_backend(pid)) AS "n!" FROM pg_stat_activity
                WHERE datname = current_database() AND query LIKE 'LISTEN%'
                  AND pid <> pg_backend_pid()"#
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(killed >= 1, "tidak ada koneksi LISTEN untuk diputus");

        // Event sesudah koneksi putus tetap sampai (polling), dan LISTEN tersambung lagi.
        let after = publish(&pool).await;
        wait_for("event sesudah putus", || async {
            collect.0.lock().unwrap().contains(&after)
        })
        .await;
        wait_for("LISTEN tersambung ulang", || async {
            listeners(&pool).await >= 1
        })
        .await;
        stop.cancel();
    };
    let (run, ()) = tokio::join!(d.run_until_cancelled(cancel), driver);
    run.unwrap();
    assert_eq!(
        collect.0.lock().unwrap().len(),
        2,
        "tiap event tepat satu kali"
    );
}
