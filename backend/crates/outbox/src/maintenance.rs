//! Pemeliharaan: statistik antrean dan pembersihan (SPEC-004 C6, Requirement 7).

use std::time::Duration;

use shared_kernel::Clock;
use sqlx::PgPool;

use crate::error::OutboxError;
use crate::retry::sub_std;

/// Ukuran kelompok penghapusan (Requirement 7.3).
const PURGE_BATCH: i64 = 1_000;

/// Gambaran antrean outbox; dipakai metrik dan peringatan "outbox menumpuk" (SPEC-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueStats {
    /// Event yang belum diproses dan belum mati (termasuk yang sedang di-Lease).
    pub waiting: u64,
    /// Usia (sejak `occurred_at`) Event menunggu yang tertua; `None` bila antrean kosong.
    pub oldest_waiting_age: Option<Duration>,
    /// Event mati yang menunggu penanganan operator.
    pub dead: u64,
    /// Event yang sedang di-Lease (bagian dari `waiting`).
    pub leased: u64,
}

/// Membaca statistik antrean.
///
/// # Errors
///
/// [`OutboxError::Db`] bila database gagal.
pub async fn queue_stats(pool: &PgPool, clock: &dyn Clock) -> Result<QueueStats, OutboxError> {
    let now = clock.now();
    let row = sqlx::query!(
        r#"SELECT
             count(*) FILTER (WHERE processed_at IS NULL AND dead_at IS NULL) AS "waiting!",
             min(occurred_at) FILTER (WHERE processed_at IS NULL AND dead_at IS NULL) AS oldest,
             count(*) FILTER (WHERE dead_at IS NOT NULL) AS "dead!",
             count(*) FILTER (WHERE processed_at IS NULL AND dead_at IS NULL
                                AND locked_until > $1) AS "leased!"
           FROM outbox_events"#,
        now,
    )
    .fetch_one(pool)
    .await?;
    Ok(QueueStats {
        waiting: u64::try_from(row.waiting).unwrap_or(0),
        // Usia negatif (jam mundur) dianggap nol.
        oldest_waiting_age: row
            .oldest
            .map(|oldest| Duration::try_from(now - oldest).unwrap_or(Duration::ZERO)),
        dead: u64::try_from(row.dead).unwrap_or(0),
        leased: u64::try_from(row.leased).unwrap_or(0),
    })
}

/// Menghapus Event yang sudah diproses lebih lama dari `retention` (bawaan 30 hari), per kelompok
/// paling banyak 1.000 baris agar tabel besar tidak terkunci. Event yang belum diproses, Event
/// mati, dan Event yang diproses kurang dari `retention` yang lalu tidak disentuh.
///
/// Mengembalikan jumlah baris yang terhapus.
///
/// # Errors
///
/// [`OutboxError::Db`] bila database gagal.
pub async fn purge_processed(
    pool: &PgPool,
    clock: &dyn Clock,
    retention: Duration,
) -> Result<u64, OutboxError> {
    let Some(cutoff) = sub_std(clock.now(), retention) else {
        return Ok(0); // Retensi lebih panjang dari sejarah yang mungkin: tidak ada yang tua.
    };
    let mut total = 0u64;
    loop {
        let done = sqlx::query!(
            "DELETE FROM outbox_events
              WHERE id IN (SELECT id FROM outbox_events
                            WHERE processed_at < $1
                            ORDER BY processed_at
                            LIMIT $2)",
            cutoff,
            PURGE_BATCH,
        )
        .execute(pool)
        .await?;
        total += done.rows_affected();
        if done.rows_affected() < u64::try_from(PURGE_BATCH).unwrap_or(u64::MAX) {
            return Ok(total);
        }
    }
}
