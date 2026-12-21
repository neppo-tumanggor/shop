//! Pembatasan percobaan masuk (SPEC-006 C5, Requirement 7). Murni: tidak menyentuh database.
//!
//! Dua jenis kunci memakai satu tabel: kunci akun (`'a'` + SHA-256 email) menghitung kegagalan
//! beruntun dan mengunci; kunci IP (`'i'` + SHA-256 IP) menghitung percobaan login dalam jendela
//! tetap. Kunci memakai hash sehingga akun yang tidak ada diperlakukan sama dengan yang ada.

use sha2::{Digest, Sha256};
use shared_kernel::Timestamp;
use time::Duration;
use unicode_normalization::UnicodeNormalization;

/// Kebijakan penguncian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThrottlePolicy {
    /// Kegagalan beruntun yang mengunci akun (bawaan 10).
    pub max_failures: u32,
    /// Lama kunci akun (bawaan 15 menit).
    pub lock_for: Duration,
    /// Percobaan login per IP dalam satu jendela (bawaan 20).
    pub ip_max: u32,
    /// Panjang jendela IP (bawaan 10 menit).
    pub ip_window: Duration,
}

impl Default for ThrottlePolicy {
    fn default() -> Self {
        Self {
            max_failures: 10,
            lock_for: Duration::minutes(15),
            ip_max: 20,
            ip_window: Duration::minutes(10),
        }
    }
}

/// Satu baris `admin_login_throttle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThrottleRow {
    /// Kegagalan beruntun (akun) atau percobaan dalam jendela (IP).
    pub failures: u32,
    /// Awal jendela (IP) atau waktu baris dibuat (akun).
    pub window_start: Timestamp,
    /// Terkunci sampai kapan (akun).
    pub locked_until: Option<Timestamp>,
}

impl ThrottleRow {
    /// Baris kosong pada waktu `now`.
    #[must_use]
    pub fn fresh(now: Timestamp) -> Self {
        Self {
            failures: 0,
            window_start: now,
            locked_until: None,
        }
    }
}

/// Hasil pemeriksaan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThrottleState {
    /// Boleh mencoba.
    Open,
    /// Ditolak sampai `until`.
    Locked {
        /// Waktu kunci berakhir.
        until: Timestamp,
    },
}

/// Status kunci akun pada `now`: terkunci hanya selama `now < locked_until`.
#[must_use]
pub fn check(row: &ThrottleRow, now: Timestamp) -> ThrottleState {
    match row.locked_until {
        Some(until) if now < until => ThrottleState::Locked { until },
        _ => ThrottleState::Open,
    }
}

/// Baris akun sesudah satu kegagalan pada `now`.
///
/// Kunci yang sudah berlalu mereset hitungan lebih dulu. Selama masih terkunci, baris tidak
/// berubah (kunci tidak diperpanjang, sehingga Pemilik tidak bisa dikunci permanen).
#[must_use]
pub fn after_failure(row: &ThrottleRow, now: Timestamp, policy: &ThrottlePolicy) -> ThrottleRow {
    if matches!(check(row, now), ThrottleState::Locked { .. }) {
        return *row;
    }
    let base = if row.locked_until.is_some() {
        ThrottleRow::fresh(now)
    } else {
        *row
    };
    let failures = base.failures.saturating_add(1);
    let locked_until = (failures >= policy.max_failures).then(|| now + policy.lock_for);
    ThrottleRow {
        failures,
        window_start: base.window_start,
        locked_until,
    }
}

/// Baris akun sesudah keberhasilan: hitungan kembali nol dan kunci hilang (Requirement 7.3).
#[must_use]
pub fn after_success(now: Timestamp) -> ThrottleRow {
    ThrottleRow::fresh(now)
}

/// Baris IP sesudah satu percobaan login pada `now` (jendela tetap).
#[must_use]
pub fn ip_after_attempt(row: &ThrottleRow, now: Timestamp, policy: &ThrottlePolicy) -> ThrottleRow {
    let base = if now - row.window_start >= policy.ip_window {
        ThrottleRow::fresh(now)
    } else {
        *row
    };
    ThrottleRow {
        failures: base.failures.saturating_add(1),
        window_start: base.window_start,
        locked_until: None,
    }
}

/// Status IP pada `now`: terkunci bila percobaan dalam jendela berjalan melebihi `ip_max`.
///
/// Percobaan ke-`ip_max` masih diizinkan; yang ke-`ip_max + 1` ditolak.
#[must_use]
pub fn ip_check(row: &ThrottleRow, now: Timestamp, policy: &ThrottlePolicy) -> ThrottleState {
    let until = row.window_start + policy.ip_window;
    if now < until && row.failures > policy.ip_max {
        ThrottleState::Locked { until }
    } else {
        ThrottleState::Open
    }
}

/// Normalisasi email untuk kunci dan pencarian: NFKC, huruf kecil, dipangkas.
#[must_use]
pub fn normalize_email(email: &str) -> String {
    email
        .nfkc()
        .collect::<String>()
        .to_lowercase()
        .trim()
        .to_owned()
}

/// Awalan jenis kunci akun.
const ACCOUNT_PREFIX: u8 = b'a';
/// Awalan jenis kunci IP.
const IP_PREFIX: u8 = b'i';

/// Kunci akun: `'a'` + SHA-256 dari email yang dinormalkan (33 byte).
#[must_use]
pub fn account_key(email: &str) -> [u8; 33] {
    prefixed(ACCOUNT_PREFIX, &normalize_email(email))
}

/// Kunci IP: `'i'` + SHA-256 dari teks IP (33 byte).
#[must_use]
pub fn ip_key(ip: &str) -> [u8; 33] {
    prefixed(IP_PREFIX, ip.trim())
}

fn prefixed(prefix: u8, text: &str) -> [u8; 33] {
    let mut key = [0_u8; 33];
    key[0] = prefix;
    key[1..].copy_from_slice(&Sha256::digest(text.as_bytes()));
    key
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn at(secs: i64) -> Timestamp {
        time::OffsetDateTime::from_unix_timestamp(secs).unwrap()
    }

    #[test]
    fn defaults_match_the_requirements() {
        let policy = ThrottlePolicy::default();
        assert_eq!(policy.max_failures, 10);
        assert_eq!(policy.lock_for, Duration::minutes(15));
        assert_eq!(policy.ip_max, 20);
        assert_eq!(policy.ip_window, Duration::minutes(10));
    }

    #[test]
    fn tenth_failure_locks_for_fifteen_minutes_exactly() {
        let policy = ThrottlePolicy::default();
        let now = at(10_000);
        let mut row = ThrottleRow::fresh(now);
        for _ in 0..9 {
            row = after_failure(&row, now, &policy);
            assert_eq!(check(&row, now), ThrottleState::Open);
        }
        row = after_failure(&row, now, &policy);
        let until = now + Duration::minutes(15);
        assert_eq!(check(&row, now), ThrottleState::Locked { until });
        assert_eq!(
            check(&row, until - Duration::seconds(1)),
            ThrottleState::Locked { until }
        );
        assert_eq!(check(&row, until), ThrottleState::Open);
    }

    #[test]
    fn failures_while_locked_do_not_extend_the_lock() {
        let policy = ThrottlePolicy::default();
        let now = at(10_000);
        let locked = ThrottleRow {
            failures: 10,
            window_start: now,
            locked_until: Some(now + Duration::minutes(15)),
        };
        assert_eq!(
            after_failure(&locked, now + Duration::minutes(1), &policy),
            locked
        );
    }

    #[test]
    fn a_failure_after_the_lock_expired_starts_a_new_count() {
        let policy = ThrottlePolicy::default();
        let now = at(10_000);
        let expired = ThrottleRow {
            failures: 10,
            window_start: now,
            locked_until: Some(now + Duration::minutes(15)),
        };
        let later = now + Duration::minutes(16);
        let next = after_failure(&expired, later, &policy);
        assert_eq!(next.failures, 1);
        assert_eq!(next.locked_until, None);
    }

    #[test]
    fn success_resets_the_count_and_the_lock() {
        let now = at(10_000);
        let row = ThrottleRow {
            failures: 7,
            window_start: now,
            locked_until: None,
        };
        assert_eq!(row.failures, 7);
        let reset = after_success(now);
        assert_eq!((reset.failures, reset.locked_until), (0, None));
    }

    #[test]
    fn ip_window_allows_twenty_and_blocks_the_twenty_first() {
        let policy = ThrottlePolicy::default();
        let start = at(50_000);
        let mut row = ThrottleRow::fresh(start);
        for attempt in 1..=21 {
            row = ip_after_attempt(&row, start + Duration::seconds(attempt), &policy);
            let state = ip_check(&row, start + Duration::seconds(attempt), &policy);
            if attempt <= 20 {
                assert_eq!(state, ThrottleState::Open, "percobaan {attempt}");
            } else {
                assert_eq!(
                    state,
                    ThrottleState::Locked {
                        until: start + Duration::minutes(10)
                    }
                );
            }
        }
        // Jendela berikutnya mulai dari nol.
        let later = start + Duration::minutes(10);
        assert_eq!(ip_check(&row, later, &policy), ThrottleState::Open);
        let fresh = ip_after_attempt(&row, later, &policy);
        assert_eq!((fresh.failures, fresh.window_start), (1, later));
    }

    #[test]
    fn keys_do_not_depend_on_case_whitespace_or_unicode_form() {
        assert_eq!(
            account_key(" Siti@Contoh.COM "),
            account_key("siti@contoh.com")
        );
        assert_eq!(account_key("ａ@contoh.com"), account_key("a@contoh.com"));
        assert_ne!(account_key("a@contoh.com"), account_key("b@contoh.com"));
        assert_ne!(account_key("127.0.0.1")[0], ip_key("127.0.0.1")[0]);
        assert_ne!(account_key("127.0.0.1"), ip_key("127.0.0.1"));
        assert_eq!(account_key("x").len(), 33);
    }

    #[derive(Debug, Clone, Copy)]
    enum Step {
        Fail,
        Succeed,
        Wait(i64),
    }

    fn steps() -> impl Strategy<Value = Vec<Step>> {
        proptest::collection::vec(
            prop_oneof![
                4 => Just(Step::Fail),
                1 => Just(Step::Succeed),
                1 => (1_i64..1_200).prop_map(Step::Wait),
            ],
            0..80,
        )
    }

    proptest! {
        // P8: terkunci tepat bila ada 10 kegagalan beruntun tanpa keberhasilan dan now < locked_until.
        #[test]
        fn p8_lock_matches_a_reference_model(steps in steps()) {
            let policy = ThrottlePolicy::default();
            let mut now = at(1_000_000);
            let mut row = ThrottleRow::fresh(now);
            let mut streak = 0_u32;
            let mut lock_ends: Option<Timestamp> = None;
            for step in steps {
                match step {
                    Step::Wait(secs) => now += Duration::seconds(secs),
                    Step::Succeed => {
                        row = after_success(now);
                        streak = 0;
                        lock_ends = None;
                    }
                    Step::Fail => {
                        let locked_before = lock_ends.is_some_and(|until| now < until);
                        row = after_failure(&row, now, &policy);
                        if !locked_before {
                            if lock_ends.is_some() {
                                streak = 0;
                                lock_ends = None;
                            }
                            streak += 1;
                            if streak >= policy.max_failures {
                                lock_ends = Some(now + policy.lock_for);
                            }
                        }
                    }
                }
                let expected_locked = lock_ends.is_some_and(|until| now < until);
                prop_assert_eq!(
                    matches!(check(&row, now), ThrottleState::Locked { .. }),
                    expected_locked
                );
            }
        }

        // P8 (lanjutan): hasil hanya bergantung pada kunci hash, bukan pada ada-tidaknya akun.
        #[test]
        fn p8_keys_are_stable_and_case_insensitive(local in "[a-zA-Z0-9]{1,12}") {
            let lower = format!("{}@contoh.com", local.to_lowercase());
            let upper = format!("{}@CONTOH.com", local.to_uppercase());
            prop_assert_eq!(account_key(&lower), account_key(&upper));
        }
    }
}
