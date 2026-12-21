//! Pembersihan data kedaluwarsa (SPEC-006 Requirement 12.2).

use time::Duration;

use super::AdminAccess;
use crate::error::AccessError;
use crate::infrastructure::repo;

/// Paling banyak baris per pernyataan `DELETE`.
pub const PURGE_BATCH: i64 = 1_000;
/// Baris Throttle yang tidak diperbarui selama ini (dan tidak terkunci) dianggap kedaluwarsa.
const THROTTLE_STALE_AFTER: Duration = Duration::hours(24);

/// Banyak baris yang dihapus per tabel.
pub use repo::PurgeCounts as PurgeReport;

impl AdminAccess {
    /// Menghapus Session, Challenge, dan baris Throttle yang sudah kedaluwarsa, per kelompok
    /// paling banyak 1.000 baris (satu transaksi pendek per kelompok).
    ///
    /// # Errors
    ///
    /// Kesalahan database.
    pub async fn purge_expired(&self) -> Result<PurgeReport, AccessError> {
        let now = self.now();
        let idle_cutoff = now - self.settings.session.idle;
        let stale_before = now - THROTTLE_STALE_AFTER;
        let mut report = PurgeReport::default();
        loop {
            let mut conn = self.pool.acquire().await?;
            let n = repo::purge_sessions(&mut conn, now, idle_cutoff, PURGE_BATCH).await?;
            report.sessions += n;
            if i64::try_from(n).unwrap_or(i64::MAX) < PURGE_BATCH {
                break;
            }
        }
        loop {
            let mut conn = self.pool.acquire().await?;
            let n = repo::purge_challenges(&mut conn, now, PURGE_BATCH).await?;
            report.challenges += n;
            if i64::try_from(n).unwrap_or(i64::MAX) < PURGE_BATCH {
                break;
            }
        }
        loop {
            let mut conn = self.pool.acquire().await?;
            let n = repo::purge_throttle(&mut conn, now, stale_before, PURGE_BATCH).await?;
            report.throttle += n;
            if i64::try_from(n).unwrap_or(i64::MAX) < PURGE_BATCH {
                break;
            }
        }
        Ok(report)
    }
}
