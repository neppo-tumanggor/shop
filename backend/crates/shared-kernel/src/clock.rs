//! Waktu yang disuntikkan (SPEC-002 C3, Requirement 4).

use std::sync::{Arc, Mutex, PoisonError};

/// Waktu dalam UTC (offset selalu nol).
pub type Timestamp = time::OffsetDateTime;

/// Sumber waktu. Kode bisnis memakai trait ini, bukan `now_utc()` (BR-009).
pub trait Clock: Send + Sync + 'static {
    /// Waktu sekarang dalam UTC.
    fn now(&self) -> Timestamp;
}

/// Jam sistem untuk produksi; satu-satunya pemanggil `OffsetDateTime::now_utc()`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    #[allow(clippy::disallowed_methods)] // SPEC-002 Req 4.5: hanya di sini.
    fn now(&self) -> Timestamp {
        time::OffsetDateTime::now_utc()
    }
}

/// Jam untuk uji: waktunya tetap sampai diatur atau dimajukan. Salinannya berbagi waktu yang sama.
#[derive(Debug, Clone)]
pub struct ManualClock {
    now: Arc<Mutex<Timestamp>>,
}

impl ManualClock {
    /// Membuat jam yang menunjuk `at`.
    #[must_use]
    pub fn at(at: Timestamp) -> Self {
        Self {
            now: Arc::new(Mutex::new(at)),
        }
    }

    /// Mengatur waktu.
    pub fn set(&self, at: Timestamp) {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner) = at;
    }

    /// Memajukan (atau memundurkan, bila negatif) waktu. Bila hasil di luar rentang waktu yang
    /// didukung, waktu tidak berubah.
    pub fn advance(&self, by: time::Duration) {
        let mut guard = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(next) = guard.checked_add(by) {
            *guard = next;
        }
    }
}

impl Clock for ManualClock {
    fn now(&self) -> Timestamp {
        *self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Offset `Asia/Jakarta` (WIB): UTC+7 sepanjang tahun, Indonesia tidak memakai waktu musim panas.
const JAKARTA: time::UtcOffset = match time::UtcOffset::from_hms(7, 0, 0) {
    Ok(offset) => offset,
    Err(_) => time::UtcOffset::UTC,
};

/// Mengubah waktu ke zona `Asia/Jakarta` (WIB, UTC+7) untuk teks email dan log.
#[must_use]
pub fn to_jakarta(at: Timestamp) -> time::OffsetDateTime {
    at.to_offset(JAKARTA)
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use time::Duration;
    use time::macros::datetime;

    fn utc(y: i32, m: u8, d: u8, h: u8) -> Timestamp {
        time::Date::from_calendar_date(y, m.try_into().unwrap(), d)
            .unwrap()
            .with_hms(h, 0, 0)
            .unwrap()
            .assume_utc()
    }

    #[test]
    fn manual_clock_is_frozen_until_changed() {
        let clock = ManualClock::at(utc(2026, 12, 20, 10));
        assert_eq!(clock.now(), clock.now());
        clock.set(utc(2027, 1, 1, 0));
        assert_eq!(clock.now(), utc(2027, 1, 1, 0));
        clock.advance(Duration::hours(5));
        assert_eq!(clock.now(), utc(2027, 1, 1, 5));
    }

    #[test]
    fn clones_share_time() {
        let clock = ManualClock::at(utc(2026, 12, 20, 10));
        let copy = clock.clone();
        clock.advance(Duration::days(7));
        assert_eq!(copy.now(), utc(2026, 12, 27, 10));
    }

    #[test]
    fn advance_out_of_range_keeps_time() {
        let clock = ManualClock::at(utc(2026, 12, 20, 10));
        clock.advance(Duration::MAX);
        assert_eq!(clock.now(), utc(2026, 12, 20, 10));
    }

    #[test]
    fn system_clock_moves_forward_from_a_known_past_date() {
        let first = SystemClock.now();
        assert!(first > utc(2026, 1, 1, 0));
        assert!(SystemClock.now() >= first);
        assert_eq!(first.offset(), time::UtcOffset::UTC);
    }

    #[test]
    fn jakarta_is_utc_plus_seven() {
        let wib = to_jakarta(utc(2026, 12, 20, 17));
        assert_eq!(wib, datetime!(2026-12-21 00:00 +7));
        assert_eq!((wib.day(), wib.hour()), (21, 0));
        assert_eq!(wib.offset().whole_hours(), 7);
        assert_eq!(wib, utc(2026, 12, 20, 17));
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        // P12
        #[test]
        fn p12_advance_adds_exactly(start in 0i64..4_000_000_000, secs in 0i64..1_000_000_000) {
            let t0 = time::OffsetDateTime::from_unix_timestamp(start).unwrap();
            let clock = ManualClock::at(t0);
            prop_assert_eq!(clock.now(), t0);
            clock.advance(Duration::seconds(secs));
            prop_assert_eq!(clock.now(), t0 + Duration::seconds(secs));
            prop_assert_eq!(clock.now(), clock.now());
        }
    }
}
