//! Token, Session, dan aturan kedaluwarsanya (SPEC-006 C4, Requirement 5). Murni.

use std::fmt;

use data_encoding::BASE64URL_NOPAD;
use sha2::{Digest, Sha256};
use shared_kernel::Timestamp;
use subtle::ConstantTimeEq;
use time::Duration;

use crate::error::AccessError;

/// Panjang token mentah dalam byte (256 bit).
pub const TOKEN_BYTES: usize = 32;
/// Panjang token mentah setelah base64url tanpa padding.
pub const TOKEN_TEXT_LEN: usize = 43;

/// Aturan umur Session (Requirement 5.3, 5.4, 5.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionConfig {
    /// Batas tidak aktif (bawaan 8 jam).
    pub idle: Duration,
    /// Batas mutlak sejak dibuat (bawaan 24 jam).
    pub absolute: Duration,
    /// Jarak minimum antar pembaruan waktu aktif (bawaan 60 detik).
    pub touch_every: Duration,
    /// Maksimum Session aktif per akun (bawaan 5).
    pub max_per_user: usize,
    /// Masa berlaku Challenge (bawaan 5 menit).
    pub challenge_ttl: Duration,
    /// Maksimum percobaan kode per Challenge (bawaan 5).
    pub challenge_attempts: i16,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            idle: Duration::hours(8),
            absolute: Duration::hours(24),
            touch_every: Duration::seconds(60),
            max_per_user: 5,
            challenge_ttl: Duration::minutes(5),
            challenge_attempts: 5,
        }
    }
}

/// Session kedaluwarsa bila tidak aktif ≥ `idle` atau berumur ≥ `absolute` (Requirement 5.3).
#[must_use]
pub fn is_expired(
    created_at: Timestamp,
    last_seen_at: Timestamp,
    now: Timestamp,
    cfg: &SessionConfig,
) -> bool {
    now - last_seen_at >= cfg.idle || now - created_at >= cfg.absolute
}

/// Waktu aktif terakhir diperbarui hanya bila sudah ≥ `touch_every` (Requirement 5.4).
#[must_use]
pub fn should_touch(last_seen_at: Timestamp, now: Timestamp, cfg: &SessionConfig) -> bool {
    now - last_seen_at >= cfg.touch_every
}

/// Token mentah (base64url, 43 karakter). `Debug` disamarkan dan tidak ada `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretToken(String);

impl SecretToken {
    /// Membungkus teks token yang diterima dari klien, bila bentuknya masuk akal (43 karakter
    /// base64url); selain itu `None` sehingga tidak perlu menyentuh database.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let well_formed = text.len() == TOKEN_TEXT_LEN
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        well_formed.then(|| Self(text.to_owned()))
    }

    /// Nilai mentah; panggil hanya saat dikirim ke pemilik token (badan respons atau cookie).
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Hash SHA-256 yang disimpan di database.
    #[must_use]
    pub fn hash(&self) -> [u8; 32] {
        hash_token(&self.0)
    }
}

impl fmt::Debug for SecretToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretToken(***)")
    }
}

/// Token baru beserta hash-nya.
#[derive(Debug, Clone)]
pub struct IssuedToken {
    /// Nilai mentah untuk klien.
    pub raw: SecretToken,
    /// SHA-256 dari nilai mentah untuk database.
    pub hash: [u8; 32],
}

/// SHA-256 dari teks token.
#[must_use]
pub fn hash_token(raw: &str) -> [u8; 32] {
    Sha256::digest(raw.as_bytes()).into()
}

/// Membuat token acak 256 bit.
///
/// # Errors
///
/// `Internal` bila sumber acak sistem operasi tidak tersedia.
pub fn issue_token() -> Result<IssuedToken, AccessError> {
    let mut bytes = [0_u8; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|_| AccessError::Internal("random"))?;
    let raw = BASE64URL_NOPAD.encode(&bytes);
    let hash = hash_token(&raw);
    Ok(IssuedToken {
        raw: SecretToken(raw),
        hash,
    })
}

/// Membandingkan hash token yang dikirim klien dengan hash tersimpan, waktu-konstan.
#[must_use]
pub fn hashes_match(stored: &[u8], presented: &[u8; 32]) -> bool {
    stored.len() == presented.len() && bool::from(stored.ct_eq(presented))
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
        let cfg = SessionConfig::default();
        assert_eq!(cfg.idle, Duration::hours(8));
        assert_eq!(cfg.absolute, Duration::hours(24));
        assert_eq!(cfg.touch_every, Duration::seconds(60));
        assert_eq!(cfg.max_per_user, 5);
        assert_eq!(cfg.challenge_ttl, Duration::minutes(5));
        assert_eq!(cfg.challenge_attempts, 5);
    }

    #[test]
    fn expiry_boundaries_are_inclusive() {
        let cfg = SessionConfig::default();
        let created = at(1_000_000);
        let just_before_idle = created + Duration::hours(8) - Duration::seconds(1);
        assert!(!is_expired(created, created, just_before_idle, &cfg));
        assert!(is_expired(
            created,
            created,
            created + Duration::hours(8),
            &cfg
        ));
        let seen = created + Duration::hours(20);
        assert!(!is_expired(
            created,
            seen,
            created + Duration::hours(24) - Duration::seconds(1),
            &cfg
        ));
        assert!(is_expired(
            created,
            seen,
            created + Duration::hours(24),
            &cfg
        ));
    }

    #[test]
    fn touch_boundary_is_sixty_seconds() {
        let cfg = SessionConfig::default();
        let seen = at(5_000);
        assert!(!should_touch(seen, seen + Duration::seconds(59), &cfg));
        assert!(should_touch(seen, seen + Duration::seconds(60), &cfg));
    }

    #[test]
    fn parse_accepts_only_well_formed_tokens() {
        let issued = issue_token().unwrap();
        assert!(SecretToken::parse(issued.raw.expose()).is_some());
        for bad in [
            "",
            "abc",
            &"a".repeat(42),
            &"a".repeat(44),
            &format!("{}!", "a".repeat(42)),
        ] {
            assert!(SecretToken::parse(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn hashes_compare_in_constant_time_helper() {
        let hash = hash_token("x");
        assert!(hashes_match(&hash, &hash));
        assert!(!hashes_match(&hash[..31], &hash));
        assert!(!hashes_match(&[0_u8; 32], &hash));
    }

    #[test]
    fn debug_never_shows_the_token() {
        let issued = issue_token().unwrap();
        let text = format!("{:?} {:?}", issued.raw, issued);
        assert!(!text.contains(issued.raw.expose()));
        assert!(text.contains("SecretToken(***)"));
    }

    proptest! {
        // P6: token unik, hash cocok, Debug tanpa nilai mentah.
        #[test]
        fn p6_tokens(_n in 0..64_u8) {
            let first = issue_token().unwrap();
            let second = issue_token().unwrap();
            prop_assert_ne!(first.raw.expose(), second.raw.expose());
            prop_assert_eq!(first.raw.expose().len(), TOKEN_TEXT_LEN);
            prop_assert_eq!(first.hash, hash_token(first.raw.expose()));
            prop_assert_eq!(first.raw.hash(), first.hash);
            let shown = format!("{:?}", first.raw);
            prop_assert!(!shown.contains(first.raw.expose()));
        }

        // P7: tepat sesuai definisi.
        #[test]
        fn p7_expiry_and_touch(
            created in 0_i64..2_000_000_000,
            seen_delta in 0_i64..200_000,
            now_delta in 0_i64..200_000,
        ) {
            let cfg = SessionConfig::default();
            let created_at = at(created);
            let last_seen = created_at + Duration::seconds(seen_delta);
            let now = last_seen + Duration::seconds(now_delta);
            let idle = (now - last_seen).whole_seconds() >= 8 * 3600;
            let absolute = (now - created_at).whole_seconds() >= 24 * 3600;
            prop_assert_eq!(is_expired(created_at, last_seen, now, &cfg), idle || absolute);
            prop_assert_eq!(should_touch(last_seen, now, &cfg), (now - last_seen).whole_seconds() >= 60);
        }
    }
}
