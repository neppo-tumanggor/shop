//! TC-030: Consumer yang panic berulang di job `outbox_dispatch` sungguhan (SPEC-004 Req 9.4).
//!
//! Nama berawalan `resilience_` agar ikut gate `gate-resilience`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use app_worker::jobs::outbox::register_with;
use outbox::{
    Actor, DispatcherConfig, Event, EventConsumer, HandleFuture, NewEvent, Subscription,
    write_event,
};
use shared_kernel::SystemClock;
use sqlx::PgPool;
use supervisor::{JobStatus, RestartPolicy, Supervisor, spawn_supervised};

// Dependensi pustaka dan binary tidak dipakai langsung oleh uji ini.
use bytes as _;
use http_body_util as _;
use hyper as _;
use hyper_util as _;
use serde_json as _;
use thiserror as _;
use tokio_util as _;
use tracing as _;
use tracing_subscriber as _;

/// Consumer yang selalu panic untuk event `Boom`.
struct Explodes;

impl EventConsumer for Explodes {
    fn name(&self) -> &'static str {
        "explodes"
    }

    fn subscriptions(&self) -> &'static [Subscription] {
        &[Subscription {
            event_type: "Boom",
            max_version: 1,
        }]
    }

    fn handle<'a>(&'a self, _event: &'a Event) -> HandleFuture<'a> {
        panic!("Consumer rusak (sengaja)");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn resilience_panicking_consumer_restarts_with_backoff_then_breaks_only_its_own_job(
    pool: PgPool,
) {
    let sup = Supervisor::new(Arc::new(SystemClock));
    let handle = sup.handle();
    let policy = RestartPolicy {
        initial_delay: Duration::from_millis(20),
        max_delay: Duration::from_millis(80),
        max_failures: 3,
        ..RestartPolicy::default()
    };
    // Lease pendek: Event yang panic kembali tersedia segera setelah restart.
    let cfg = DispatcherConfig {
        lease: Duration::from_millis(10),
        ..DispatcherConfig::default()
    };
    register_with(
        &handle,
        pool.clone(),
        Arc::new(SystemClock),
        vec![Arc::new(Explodes) as Arc<dyn EventConsumer>],
        policy,
        cfg,
    )
    .unwrap();
    // Job lain yang sehat harus tetap berjalan.
    spawn_supervised(
        &handle,
        "canary",
        RestartPolicy::default(),
        |ctx| async move {
            ctx.cancelled().await;
            Ok(())
        },
    )
    .unwrap();

    let mut tx = pool.begin().await.unwrap();
    let event = NewEvent::new(
        &SystemClock,
        "Boom",
        1,
        Actor::system(),
        serde_json::json!({}),
    )
    .unwrap();
    let id = write_event(&mut tx, event).await.unwrap();
    tx.commit().await.unwrap();

    let deadline = Instant::now() + Duration::from_secs(15);
    let health = loop {
        let snapshot = sup.health().snapshot();
        let dispatch = snapshot
            .iter()
            .find(|job| job.name == "outbox_dispatch")
            .unwrap();
        if dispatch.status == JobStatus::Broken || Instant::now() > deadline {
            break snapshot;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    };
    let by_name = |name: &str| health.iter().find(|job| job.name == name).unwrap().clone();
    let dispatch = by_name("outbox_dispatch");
    assert_eq!(dispatch.status, JobStatus::Broken, "{dispatch:?}");
    assert!(dispatch.panics >= 3, "{dispatch:?}");
    assert!(
        dispatch.restarts >= 2,
        "restart dengan Backoff sebelum menyerah: {dispatch:?}"
    );
    assert_eq!(by_name("canary").status, JobStatus::Running);
    assert_eq!(by_name("outbox_cleanup").status, JobStatus::Running);

    // Event tidak hilang: tidak diproses dan tidak mati, menunggu perbaikan.
    let state = sqlx::query!(
        "SELECT processed_at, dead_at FROM outbox_events WHERE id = $1",
        id.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((state.processed_at, state.dead_at), (None, None));
    assert!(sup.shutdown(Duration::from_secs(5)).await.is_clean());
}
