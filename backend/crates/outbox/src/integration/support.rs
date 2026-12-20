//! Alat bantu uji integrasi.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::json;
use shared_kernel::{Clock, EventId, ManualClock, Timestamp};
use sqlx::PgPool;

use crate::{
    Actor, ConsumerError, Dispatcher, DispatcherConfig, Event, EventConsumer, HandleFuture,
    NewEvent, Subscription, write_event,
};

/// Waktu awal semua uji: 2026-12-20 12:00 UTC.
pub(super) fn t0() -> Timestamp {
    Timestamp::from_unix_timestamp(1_797_768_000).expect("waktu sah")
}

pub(super) fn clock() -> ManualClock {
    ManualClock::at(t0())
}

pub(super) fn advance(clock: &ManualClock, secs: i64) {
    clock.advance(time::Duration::seconds(secs));
}

pub(super) const ORDER_PLACED_V1: &[Subscription] = &[Subscription {
    event_type: "OrderPlaced",
    max_version: 1,
}];

/// Consumer skrip: hasil diambil dari antrean skrip, lalu `default`. Mencatat setiap panggilan.
pub(super) struct Probe {
    name: &'static str,
    subs: &'static [Subscription],
    script: Mutex<VecDeque<Result<(), ConsumerError>>>,
    default: Result<(), ConsumerError>,
    calls: Mutex<Vec<EventId>>,
}

impl Probe {
    pub(super) fn new(name: &'static str, subs: &'static [Subscription]) -> Arc<Self> {
        Self::scripted(name, subs, [], Ok(()))
    }

    pub(super) fn scripted(
        name: &'static str,
        subs: &'static [Subscription],
        script: impl IntoIterator<Item = Result<(), ConsumerError>>,
        default: Result<(), ConsumerError>,
    ) -> Arc<Self> {
        Arc::new(Self {
            name,
            subs,
            script: Mutex::new(script.into_iter().collect()),
            default,
            calls: Mutex::new(Vec::new()),
        })
    }

    pub(super) fn calls(&self) -> Vec<EventId> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub(super) fn call_count(&self) -> usize {
        self.calls().len()
    }
}

impl EventConsumer for Probe {
    fn name(&self) -> &'static str {
        self.name
    }

    fn subscriptions(&self) -> &'static [Subscription] {
        self.subs
    }

    fn handle<'a>(&'a self, event: &'a Event) -> HandleFuture<'a> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event.id);
        let result = self
            .script
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front()
            .unwrap_or(self.default);
        Box::pin(async move { result })
    }
}

pub(super) fn dispatcher(
    pool: &PgPool,
    clock: &ManualClock,
    consumers: Vec<Arc<dyn EventConsumer>>,
) -> Dispatcher {
    Dispatcher::new(
        pool.clone(),
        Arc::new(clock.clone()),
        consumers,
        DispatcherConfig::default(),
    )
    .expect("nama Consumer unik")
}

/// Menulis satu Event (di transaksi sendiri yang di-commit) dan mengembalikan id-nya.
pub(super) async fn write(
    pool: &PgPool,
    clock: &dyn Clock,
    event_type: &str,
    version: u16,
) -> EventId {
    let mut tx = pool.begin().await.expect("begin");
    let event = NewEvent::new(clock, event_type, version, Actor::system(), json!({"n": 1}))
        .expect("event sah");
    let id = write_event(&mut tx, event).await.expect("write_event");
    tx.commit().await.expect("commit");
    id
}

/// Keadaan baris outbox untuk asersi.
#[derive(Debug)]
pub(super) struct Row {
    pub processed_at: Option<Timestamp>,
    pub dead_at: Option<Timestamp>,
    pub attempts: i32,
    pub next_attempt_at: Timestamp,
    pub locked_until: Option<Timestamp>,
    pub delivered_to: Vec<String>,
    pub last_error_code: Option<String>,
}

pub(super) async fn row(pool: &PgPool, id: EventId) -> Row {
    let r = sqlx::query!(
        r#"SELECT processed_at, dead_at, attempts AS "attempts!", next_attempt_at AS "next_attempt_at!",
                  locked_until, delivered_to AS "delivered_to!", last_error_code
             FROM outbox_events WHERE id = $1"#,
        id.as_uuid(),
    )
    .fetch_one(pool)
    .await
    .expect("baris ada");
    Row {
        processed_at: r.processed_at,
        dead_at: r.dead_at,
        attempts: r.attempts,
        next_attempt_at: r.next_attempt_at,
        locked_until: r.locked_until,
        delivered_to: r.delivered_to,
        last_error_code: r.last_error_code,
    }
}

pub(super) async fn count(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM outbox_events"#)
        .fetch_one(pool)
        .await
        .expect("count")
}

/// Menangkap log `tracing` ke memori untuk uji log (sekali per uji; thread uji tunggal).
#[derive(Clone, Default)]
pub(super) struct LogCapture(Arc<Mutex<Vec<u8>>>);

impl LogCapture {
    pub(super) fn install(&self) -> tracing::subscriber::DefaultGuard {
        let subscriber = tracing_subscriber::fmt()
            .with_writer(self.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::DEBUG)
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    pub(super) fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap_or_else(PoisonError::into_inner)).into_owned()
    }
}

impl std::io::Write for LogCapture {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogCapture {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}
