//! Statistik internal: penghitung atomik dan histogram durasi (SPEC-005 C7, Requirement 6.5).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Serialize;

/// Batas atas tiap ember histogram, dalam milidetik; ember terakhir adalah "lebih dari" batas akhir.
pub const BUCKET_LIMITS_MS: [u64; 8] = [5, 10, 20, 50, 100, 250, 500, 1000];

/// Penghitung proses. Semua operasi memakai `Ordering::Relaxed`.
#[derive(Debug, Default)]
pub struct Stats {
    c2xx: AtomicU64,
    c3xx: AtomicU64,
    c4xx: AtomicU64,
    c5xx: AtomicU64,
    in_flight: AtomicU64,
    panics: AtomicU64,
    timeouts: AtomicU64,
    shed: AtomicU64,
    buckets: [AtomicU64; 9],
}

/// Jumlah respons per kelas status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ClassCounts {
    /// Status 2xx.
    pub c2xx: u64,
    /// Status 3xx.
    pub c3xx: u64,
    /// Status 4xx.
    pub c4xx: u64,
    /// Status 5xx.
    pub c5xx: u64,
}

/// Potret penghitung proses (tanpa pool dan antrean outbox).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoreSnapshot {
    /// Respons per kelas status.
    pub requests: ClassCounts,
    /// Permintaan yang sedang berjalan.
    pub in_flight: u64,
    /// Panic yang tertangkap.
    pub panics: u64,
    /// Permintaan yang melewati batas waktu.
    pub timeouts: u64,
    /// Permintaan yang ditolak karena beban penuh.
    pub shed: u64,
    /// Histogram durasi (lihat [`BUCKET_LIMITS_MS`]).
    pub duration_ms_buckets: [u64; 9],
}

/// Penanda permintaan berjalan; menurunkan `in_flight` saat dijatuhkan (juga saat dibatalkan).
#[derive(Debug)]
pub struct InFlightGuard(Arc<Stats>);

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.0.in_flight.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Indeks ember histogram untuk durasi `millis`.
#[must_use]
pub fn bucket_index(millis: u64) -> usize {
    BUCKET_LIMITS_MS
        .iter()
        .position(|limit| millis <= *limit)
        .unwrap_or(BUCKET_LIMITS_MS.len())
}

impl Stats {
    /// Menandai satu permintaan mulai berjalan.
    #[must_use]
    pub fn enter(self: &Arc<Self>) -> InFlightGuard {
        self.in_flight.fetch_add(1, Ordering::Relaxed);
        InFlightGuard(Arc::clone(self))
    }

    /// Mencatat respons selesai: kelas status dan durasi.
    pub fn record(&self, status: u16, elapsed: Duration) {
        let class = match status {
            200..=299 => &self.c2xx,
            300..=399 => &self.c3xx,
            400..=499 => &self.c4xx,
            _ => &self.c5xx,
        };
        class.fetch_add(1, Ordering::Relaxed);
        let millis = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        self.buckets[bucket_index(millis)].fetch_add(1, Ordering::Relaxed);
    }

    /// Menambah hitungan panic.
    pub fn count_panic(&self) {
        self.panics.fetch_add(1, Ordering::Relaxed);
    }

    /// Menambah hitungan timeout.
    pub fn count_timeout(&self) {
        self.timeouts.fetch_add(1, Ordering::Relaxed);
    }

    /// Menambah hitungan permintaan yang ditolak (shed).
    pub fn count_shed(&self) {
        self.shed.fetch_add(1, Ordering::Relaxed);
    }

    /// Mengambil potret penghitung.
    #[must_use]
    pub fn snapshot(&self) -> CoreSnapshot {
        let load = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        CoreSnapshot {
            requests: ClassCounts {
                c2xx: load(&self.c2xx),
                c3xx: load(&self.c3xx),
                c4xx: load(&self.c4xx),
                c5xx: load(&self.c5xx),
            },
            in_flight: load(&self.in_flight),
            panics: load(&self.panics),
            timeouts: load(&self.timeouts),
            shed: load(&self.shed),
            duration_ms_buckets: std::array::from_fn(|i| load(&self.buckets[i])),
        }
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_edges() {
        assert_eq!(bucket_index(0), 0);
        assert_eq!(bucket_index(5), 0);
        assert_eq!(bucket_index(6), 1);
        assert_eq!(bucket_index(1000), 7);
        assert_eq!(bucket_index(1001), 8);
        assert_eq!(bucket_index(u64::MAX), 8);
    }

    #[test]
    fn records_classes_and_in_flight() {
        let stats = Arc::new(Stats::default());
        stats.record(200, Duration::from_millis(3));
        stats.record(204, Duration::from_millis(30));
        stats.record(302, Duration::from_millis(2000));
        stats.record(404, Duration::from_millis(7));
        stats.record(503, Duration::from_millis(7));
        stats.count_panic();
        stats.count_timeout();
        stats.count_shed();
        let guard = stats.enter();
        let snap = stats.snapshot();
        assert_eq!(
            snap.requests,
            ClassCounts {
                c2xx: 2,
                c3xx: 1,
                c4xx: 1,
                c5xx: 1
            }
        );
        assert_eq!(snap.in_flight, 1);
        assert_eq!((snap.panics, snap.timeouts, snap.shed), (1, 1, 1));
        assert_eq!(snap.duration_ms_buckets, [1, 2, 0, 1, 0, 0, 0, 0, 1]);
        drop(guard);
        assert_eq!(stats.snapshot().in_flight, 0);
    }
}
