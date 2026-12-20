//! Pengantar: meminjam (Lease) Event yang jatuh tempo dan mengantarkannya ke Consumer di luar
//! transaksi (SPEC-004 C5, Requirement 5 dan 6).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::Value;
use shared_kernel::{Clock, EventId, Timestamp};
use sqlx::PgPool;
use sqlx::postgres::PgListener;
use sqlx::types::Uuid;
use tokio_util::sync::CancellationToken;

use crate::consumer::EventConsumer;
use crate::error::{ConsumerError, OutboxError};
use crate::event::{Actor, ActorKind, Event};
use crate::retry::{FailureKind, FailureOutcome, add_std, on_failure};

/// Kanal `LISTEN`/`NOTIFY` yang dipakai Writer dan Dispatcher.
pub(crate) const CHANNEL: &str = "outbox_events";

/// Kode untuk baris yang melanggar aturan skema dan tidak bisa dibaca sebagai Event.
const CORRUPT: &str = "EVENT_CORRUPT";

/// Kode kegagalan permanen untuk Event yang versinya lebih baru dari yang didukung Consumer.
const VERSION_UNSUPPORTED: &str = "EVENT_VERSION_UNSUPPORTED";

/// Pengaturan Dispatcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DispatcherConfig {
    /// Jumlah Event maksimum per putaran (bawaan 50).
    pub batch: u32,
    /// Lama Lease (bawaan 60 detik).
    pub lease: Duration,
    /// Selang polling cadangan (bawaan 1 detik).
    pub poll: Duration,
}

impl Default for DispatcherConfig {
    fn default() -> Self {
        Self {
            batch: 50,
            lease: Duration::from_secs(60),
            poll: Duration::from_secs(1),
        }
    }
}

/// Statistik satu putaran.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DispatchStats {
    /// Event yang diambil (di-Lease).
    pub claimed: u32,
    /// Event yang selesai (`processed_at` terisi).
    pub delivered: u32,
    /// Event yang dijadwalkan ulang.
    pub retried: u32,
    /// Event yang ditandai mati.
    pub dead: u32,
}

/// Hasil pemrosesan satu Event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Delivered,
    Retried,
    Dead,
    /// Lease sudah berpindah; hasil dibuang.
    LeaseLost,
}

/// Baris hasil klaim.
struct Claimed {
    id: Uuid,
    event_type: String,
    event_version: i16,
    occurred_at: Timestamp,
    next_attempt_at: Timestamp,
    actor_kind: String,
    actor_id: Option<Uuid>,
    payload: Value,
    delivered_to: Vec<String>,
    attempts: i32,
}

impl Claimed {
    /// Event untuk Consumer; `None` bila baris melanggar aturan skema (CHECK di database
    /// menjamin ini tidak terjadi, kecuali skema diubah di luar migrasi).
    fn event(&self) -> Option<Event> {
        Some(Event {
            id: EventId::from_uuid(self.id),
            event_type: self.event_type.clone(),
            version: u16::try_from(self.event_version).ok().filter(|v| *v >= 1)?,
            occurred_at: self.occurred_at,
            actor: Actor {
                kind: ActorKind::parse(&self.actor_kind)?,
                id: self.actor_id,
            },
            payload: self.payload.clone(),
        })
    }
}

/// Keputusan akhir untuk sebuah Event setelah semua Consumer dipanggil.
enum Verdict {
    Done,
    Retry {
        next_attempt_at: Timestamp,
        code: &'static str,
    },
    Dead {
        code: &'static str,
        consumer: &'static str,
    },
}

/// Pengantar Event. Satu `Dispatcher` per Worker; menjalankan lebih dari satu aman karena
/// `FOR UPDATE SKIP LOCKED` dan Lease.
pub struct Dispatcher {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    consumers: Vec<Arc<dyn EventConsumer>>,
    cfg: DispatcherConfig,
    /// Tipe tanpa pelanggan yang sudah diperingatkan (sekali per tipe per proses).
    warned_unsubscribed: Mutex<HashSet<String>>,
}

impl Dispatcher {
    /// Membuat Dispatcher.
    ///
    /// # Errors
    ///
    /// [`OutboxError::ConsumerNameDuplicate`] bila dua Consumer bernama sama.
    pub fn new(
        pool: PgPool,
        clock: Arc<dyn Clock>,
        consumers: Vec<Arc<dyn EventConsumer>>,
        cfg: DispatcherConfig,
    ) -> Result<Self, OutboxError> {
        let mut names = HashSet::new();
        if !consumers
            .iter()
            .all(|consumer| names.insert(consumer.name()))
        {
            return Err(OutboxError::ConsumerNameDuplicate);
        }
        Ok(Self {
            pool,
            clock,
            consumers,
            cfg,
            warned_unsubscribed: Mutex::new(HashSet::new()),
        })
    }

    /// Satu putaran: mengambil paling banyak `batch` Event yang jatuh tempo, mengantarnya, dan
    /// menyimpan hasilnya.
    ///
    /// # Errors
    ///
    /// [`OutboxError::Db`] bila database gagal.
    pub async fn run_once(&self) -> Result<DispatchStats, OutboxError> {
        self.run_batch(None).await
    }

    /// Putaran berulang sampai `cancel` diaktifkan: `LISTEN` pada kanal `outbox_events`, ditambah
    /// polling cadangan setiap `poll` (juga saat koneksi `LISTEN` putus; sambungan diulang di
    /// latar). Pembatalan diperiksa di antara Event; sisa Event yang sudah di-Lease dilepas.
    ///
    /// # Errors
    ///
    /// [`OutboxError::Db`] bila database tak terjangkau; Supervisor lalu memulai ulang job.
    pub async fn run_until_cancelled(&self, cancel: CancellationToken) -> Result<(), OutboxError> {
        let mut listener: Option<PgListener> = None;
        loop {
            if cancel.is_cancelled() {
                return Ok(());
            }
            if listener.is_none() {
                listener = self.connect_listener().await;
            }
            loop {
                let stats = self.run_batch(Some(&cancel)).await?;
                if cancel.is_cancelled() {
                    return Ok(());
                }
                if stats.claimed < self.cfg.batch {
                    break;
                }
            }
            let listener_failed = tokio::select! {
                () = cancel.cancelled() => return Ok(()),
                signal = next_signal(&mut listener) => signal.is_err(),
                () = tokio::time::sleep(self.cfg.poll) => false,
            };
            if listener_failed {
                tracing::warn!(
                    event = "outbox_listen_lost",
                    "LISTEN putus; menyambung ulang"
                );
                listener = None;
            }
        }
    }

    async fn connect_listener(&self) -> Option<PgListener> {
        let connected = async {
            let mut listener = PgListener::connect_with(&self.pool).await?;
            listener.listen(CHANNEL).await?;
            Ok::<_, sqlx::Error>(listener)
        }
        .await;
        match connected {
            Ok(listener) => Some(listener),
            Err(error) => {
                tracing::warn!(event = "outbox_listen_failed", %error, "LISTEN gagal; memakai polling");
                None
            }
        }
    }

    async fn run_batch(
        &self,
        cancel: Option<&CancellationToken>,
    ) -> Result<DispatchStats, OutboxError> {
        let now = self.clock.now();
        let lease = add_std(now, self.cfg.lease).unwrap_or(now);
        let mut rows = self.claim(now, lease).await?;
        // RETURNING tidak berurutan; urutan terbaik-usaha (P10): jatuh tempo lalu id.
        rows.sort_by_key(|row| (row.next_attempt_at, row.id));
        let mut stats = DispatchStats {
            claimed: u32::try_from(rows.len()).unwrap_or(u32::MAX),
            ..DispatchStats::default()
        };
        for (index, row) in rows.iter().enumerate() {
            if cancel.is_some_and(CancellationToken::is_cancelled) {
                self.release(&rows[index..], lease).await?;
                break;
            }
            match self.process(row, lease).await? {
                Outcome::Delivered => stats.delivered += 1,
                Outcome::Retried => stats.retried += 1,
                Outcome::Dead => stats.dead += 1,
                Outcome::LeaseLost => {}
            }
        }
        Ok(stats)
    }

    /// Klaim: transaksi singkat satu pernyataan; semua waktu dari `Clock`.
    async fn claim(&self, now: Timestamp, lease: Timestamp) -> Result<Vec<Claimed>, OutboxError> {
        let records = sqlx::query!(
            r#"WITH picked AS (
                 SELECT id FROM outbox_events
                  WHERE processed_at IS NULL AND dead_at IS NULL
                    AND next_attempt_at <= $1
                    AND (locked_until IS NULL OR locked_until <= $1)
                  ORDER BY next_attempt_at, id
                  LIMIT $2
                  FOR UPDATE SKIP LOCKED)
               UPDATE outbox_events e
                  SET locked_until = $3, updated_at = $1
                 FROM picked WHERE e.id = picked.id
               RETURNING e.id AS "id!", e.event_type AS "event_type!",
                         e.event_version AS "event_version!", e.occurred_at AS "occurred_at!",
                         e.next_attempt_at AS "next_attempt_at!", e.actor_kind AS "actor_kind!",
                         e.actor_id, e.payload AS "payload!", e.delivered_to AS "delivered_to!",
                         e.attempts AS "attempts!""#,
            now,
            i64::from(self.cfg.batch),
            lease,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(records
            .into_iter()
            .map(|r| Claimed {
                id: r.id,
                event_type: r.event_type,
                event_version: r.event_version,
                occurred_at: r.occurred_at,
                next_attempt_at: r.next_attempt_at,
                actor_kind: r.actor_kind,
                actor_id: r.actor_id,
                payload: r.payload,
                delivered_to: r.delivered_to,
                attempts: r.attempts,
            })
            .collect())
    }

    /// Melepas Lease Event yang belum sempat diproses saat pembatalan (Requirement 6.5).
    async fn release(&self, rows: &[Claimed], lease: Timestamp) -> Result<(), OutboxError> {
        let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
        sqlx::query!(
            "UPDATE outbox_events SET locked_until = NULL
              WHERE id = ANY($1) AND locked_until = $2",
            &ids,
            lease,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Memproses satu Event: Consumer dipanggil di luar transaksi, hasil disimpan sekali.
    async fn process(&self, row: &Claimed, lease: Timestamp) -> Result<Outcome, OutboxError> {
        let Some(event) = row.event() else {
            // Baris rusak tidak boleh menyumbat antrean: mati dengan kode stabil.
            let verdict = Verdict::Dead {
                code: CORRUPT,
                consumer: "-",
            };
            let now = self.clock.now();
            return self.save(row, lease, now, &row.delivered_to, verdict).await;
        };
        let subscribers: Vec<(&Arc<dyn EventConsumer>, u16)> = self
            .consumers
            .iter()
            .filter_map(|consumer| {
                let sub = consumer
                    .subscriptions()
                    .iter()
                    .find(|sub| sub.event_type == event.event_type)?;
                Some((consumer, sub.max_version))
            })
            .collect();
        if subscribers.is_empty() {
            self.warn_unsubscribed_once(&event.event_type);
        }

        let mut delivered = row.delivered_to.clone();
        let mut retryable: Option<&'static str> = None;
        let mut permanent: Option<(&'static str, &'static str)> = None;
        for (consumer, max_version) in subscribers {
            let name = consumer.name();
            if delivered.iter().any(|done| done == name) {
                continue;
            }
            // Satu Consumer yang gagal tidak menunda yang lain: lanjut ke Consumer berikutnya.
            let result = if event.version > max_version {
                Err(ConsumerError::Permanent {
                    code: VERSION_UNSUPPORTED,
                })
            } else {
                consumer.handle(&event).await
            };
            match result {
                Ok(()) => delivered.push(name.to_owned()),
                Err(ConsumerError::Retryable { code }) => {
                    retryable.get_or_insert(code);
                }
                Err(ConsumerError::Permanent { code }) => {
                    permanent.get_or_insert((name, code));
                }
            }
        }

        let now = self.clock.now();
        let failures = u32::try_from(row.attempts).unwrap_or(0).saturating_add(1);
        let verdict = match (permanent, retryable) {
            (Some((consumer, code)), _) => Verdict::Dead { code, consumer },
            (None, Some(code)) => {
                match on_failure(FailureKind::Retryable, failures, event.occurred_at, now) {
                    FailureOutcome::Retry { next_attempt_at } => Verdict::Retry {
                        next_attempt_at,
                        code,
                    },
                    // Melewati batas usia: tidak ada Consumer yang disalahkan secara spesifik.
                    FailureOutcome::Dead => Verdict::Dead {
                        code,
                        consumer: "-",
                    },
                }
            }
            (None, None) => Verdict::Done,
        };
        self.save(row, lease, now, &delivered, verdict).await
    }

    /// Menyimpan hasil hanya bila Lease masih milik kita (Requirement 5.8).
    async fn save(
        &self,
        row: &Claimed,
        lease: Timestamp,
        now: Timestamp,
        delivered: &[String],
        verdict: Verdict,
    ) -> Result<Outcome, OutboxError> {
        let (affected, outcome) = match verdict {
            Verdict::Done => {
                let done = sqlx::query!(
                    "UPDATE outbox_events
                        SET processed_at = $2, delivered_to = $3, locked_until = NULL, updated_at = $2
                      WHERE id = $1 AND locked_until = $4",
                    row.id, now, delivered, lease,
                )
                .execute(&self.pool)
                .await?;
                (done.rows_affected(), Outcome::Delivered)
            }
            Verdict::Retry {
                next_attempt_at,
                code,
            } => {
                let done = sqlx::query!(
                    "UPDATE outbox_events
                        SET delivered_to = $3, attempts = attempts + 1, next_attempt_at = $5,
                            last_error_code = $6, locked_until = NULL, updated_at = $2
                      WHERE id = $1 AND locked_until = $4",
                    row.id,
                    now,
                    delivered,
                    lease,
                    next_attempt_at,
                    code,
                )
                .execute(&self.pool)
                .await?;
                (done.rows_affected(), Outcome::Retried)
            }
            Verdict::Dead { code, consumer } => {
                let done = sqlx::query!(
                    "UPDATE outbox_events
                        SET delivered_to = $3, attempts = attempts + 1, dead_at = $2,
                            last_error_code = $5, locked_until = NULL, updated_at = $2
                      WHERE id = $1 AND locked_until = $4",
                    row.id,
                    now,
                    delivered,
                    lease,
                    code,
                )
                .execute(&self.pool)
                .await?;
                if done.rows_affected() > 0 {
                    // Requirement 7.4: tanpa payload.
                    tracing::error!(event = "outbox_event_dead", event_id = %row.id, event_type = %row.event_type, attempts = row.attempts.saturating_add(1), last_error_code = code, consumer, "event mati, tidak dicoba lagi");
                }
                (done.rows_affected(), Outcome::Dead)
            }
        };
        if affected == 0 {
            tracing::warn!(event = "outbox_lease_lost", event_id = %row.id, "Lease berpindah; hasil diabaikan");
            return Ok(Outcome::LeaseLost);
        }
        Ok(outcome)
    }

    fn warn_unsubscribed_once(&self, event_type: &str) {
        let mut warned = self
            .warned_unsubscribed
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if warned.insert(event_type.to_owned()) {
            tracing::warn!(
                event = "outbox_no_subscribers",
                event_type,
                "tipe tanpa Consumer; diproses"
            );
        }
    }
}

/// Menunggu sinyal `NOTIFY`; tanpa listener, menunggu selamanya (polling yang bekerja).
async fn next_signal(listener: &mut Option<PgListener>) -> Result<(), sqlx::Error> {
    match listener {
        Some(listener) => listener.recv().await.map(|_| ()),
        None => std::future::pending().await,
    }
}
