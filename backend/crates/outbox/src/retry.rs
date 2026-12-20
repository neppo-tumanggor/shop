//! Kebijakan coba ulang: fungsi murni tanpa I/O (SPEC-004 C4, Requirement 5.5 dan 5.6).

use std::time::Duration;

use shared_kernel::Timestamp;

/// Jeda setelah kegagalan pertama.
pub const BASE_DELAY: Duration = Duration::from_secs(2);
/// Jeda maksimum antar percobaan.
pub const MAX_DELAY: Duration = Duration::from_mins(15);
/// Usia Event (sejak `occurred_at`) yang menghentikan coba ulang.
pub const MAX_AGE: Duration = Duration::from_hours(72);

/// Jenis kegagalan sebuah Consumer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    /// Gagal sementara; boleh dicoba lagi.
    Retryable,
    /// Gagal permanen; tidak boleh dicoba lagi.
    Permanent,
}

/// `ts + d`; `None` bila hasilnya di luar rentang waktu yang didukung.
pub(crate) fn add_std(ts: Timestamp, d: Duration) -> Option<Timestamp> {
    ts.checked_add(d.try_into().ok()?)
}

/// `ts - d`; `None` bila hasilnya di luar rentang waktu yang didukung.
pub(crate) fn sub_std(ts: Timestamp, d: Duration) -> Option<Timestamp> {
    ts.checked_sub(d.try_into().ok()?)
}

/// Keputusan setelah sebuah Event gagal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureOutcome {
    /// Coba lagi pada waktu yang ditentukan.
    Retry {
        /// Waktu percobaan berikutnya.
        next_attempt_at: Timestamp,
    },
    /// Berhenti; Event ditandai mati.
    Dead,
}

/// Jeda sebelum percobaan berikutnya: `min(2 detik × 2^(failures−1), 15 menit)`.
///
/// `failures` adalah jumlah kegagalan sampai sekarang (≥ 1; nol diperlakukan seperti 1).
/// Aritmetika jenuh, jadi tidak pernah overflow untuk `u32::MAX`.
#[must_use]
pub fn retry_delay(failures: u32) -> Duration {
    // 2 s × 2^9 = 1024 s > 900 s: pangkat di atas 10 pasti terpotong batas 15 menit.
    let exponent = failures.saturating_sub(1).min(10);
    BASE_DELAY.saturating_mul(1 << exponent).min(MAX_DELAY)
}

/// Memutuskan nasib Event yang baru gagal.
///
/// `Permanent` selalu mati. `Retryable` mati bila usia Event sejak `occurred_at` sudah mencapai
/// [`MAX_AGE`]; selain itu dicoba lagi setelah [`retry_delay`].
#[must_use]
pub fn on_failure(
    kind: FailureKind,
    failures: u32,
    occurred_at: Timestamp,
    now: Timestamp,
) -> FailureOutcome {
    if kind == FailureKind::Permanent {
        return FailureOutcome::Dead;
    }
    // Usia negatif (jam mundur) dianggap nol.
    let age = Duration::try_from(now - occurred_at).unwrap_or(Duration::ZERO);
    if age >= MAX_AGE {
        return FailureOutcome::Dead;
    }
    let next_attempt_at = add_std(now, retry_delay(failures)).unwrap_or(now);
    FailureOutcome::Retry { next_attempt_at }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::time::Duration as D;

    fn at(secs: i64) -> Timestamp {
        Timestamp::from_unix_timestamp(secs).unwrap()
    }

    #[test]
    fn delays_double_then_cap_at_fifteen_minutes() {
        let secs: Vec<u64> = (1..=11).map(|n| retry_delay(n).as_secs()).collect();
        assert_eq!(secs, [2, 4, 8, 16, 32, 64, 128, 256, 512, 900, 900]);
        assert_eq!(retry_delay(0), BASE_DELAY);
        assert_eq!(retry_delay(u32::MAX), MAX_DELAY);
    }

    #[test]
    fn permanent_failure_is_always_dead() {
        assert_eq!(
            on_failure(FailureKind::Permanent, 1, at(0), at(0)),
            FailureOutcome::Dead
        );
    }

    #[test]
    fn retryable_dies_exactly_at_seventy_two_hours() {
        let occurred = at(1_000);
        let just_before = add_std(occurred, MAX_AGE.checked_sub(D::from_secs(1)).unwrap()).unwrap();
        let exactly = add_std(occurred, MAX_AGE).unwrap();
        assert_eq!(
            on_failure(FailureKind::Retryable, 3, occurred, just_before),
            FailureOutcome::Retry {
                next_attempt_at: add_std(just_before, D::from_secs(8)).unwrap()
            }
        );
        assert_eq!(
            on_failure(FailureKind::Retryable, 3, occurred, exactly),
            FailureOutcome::Dead
        );
    }

    #[test]
    fn clock_going_backwards_counts_as_age_zero() {
        let outcome = on_failure(FailureKind::Retryable, 1, at(500), at(100));
        assert_eq!(
            outcome,
            FailureOutcome::Retry {
                next_attempt_at: at(102)
            }
        );
    }

    #[test]
    fn schedule_overflow_falls_back_to_now() {
        let now = Timestamp::new_utc(time::Date::MAX, time::Time::MAX);
        let outcome = on_failure(FailureKind::Retryable, 1, now, now);
        assert_eq!(
            outcome,
            FailureOutcome::Retry {
                next_attempt_at: now
            }
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        // P3: rumus, monoton, tidak nol, tidak overflow.
        #[test]
        fn p3_retry_delay_follows_the_formula(failures in 1u32..=u32::MAX) {
            let expected = if failures >= 11 {
                MAX_DELAY
            } else {
                D::from_secs(2u64.pow(failures)).min(MAX_DELAY)
            };
            prop_assert_eq!(retry_delay(failures), expected);
            prop_assert!(retry_delay(failures) > D::ZERO);
            prop_assert!(retry_delay(failures) <= retry_delay(failures.saturating_add(1)));
        }

        // P4 (bagian murni): kematian hanya karena permanen atau usia.
        #[test]
        fn p4_death_only_by_permanent_or_age(
            failures in 1u32..1000,
            occurred in 0i64..4_000_000_000,
            elapsed in 0u64..(200 * 3600),
        ) {
            let occurred_at = at(occurred);
            let now = add_std(occurred_at, D::from_secs(elapsed)).unwrap();
            let outcome = on_failure(FailureKind::Retryable, failures, occurred_at, now);
            let dead = matches!(outcome, FailureOutcome::Dead);
            prop_assert_eq!(dead, elapsed >= MAX_AGE.as_secs());
            if let FailureOutcome::Retry { next_attempt_at } = outcome {
                prop_assert_eq!(next_attempt_at, add_std(now, retry_delay(failures)).unwrap());
            }
        }
    }
}
