//! TOTP RFC 6238 (HMAC-SHA1, 6 digit, langkah 30 detik) di atas HOTP RFC 4226 (SPEC-006 C3).
//!
//! Ditulis sendiri di atas `hmac` dan `sha1` (Keputusan terbuka 4) dan dibuktikan dengan vektor
//! uji RFC 6238. Perbandingan kode memakai waktu-konstan.

use data_encoding::BASE32_NOPAD;
use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use subtle::ConstantTimeEq;

use crate::error::AccessError;

/// Panjang satu langkah waktu dalam detik.
pub const STEP: u64 = 30;
/// Jumlah digit kode.
pub const DIGITS: u32 = 6;
/// Panjang rahasia dalam byte (160 bit).
pub const SECRET_LEN: usize = 20;
/// Toleransi langkah di kiri dan kanan langkah sekarang.
pub const SKEW: u64 = 1;

/// HOTP (RFC 4226): HMAC-SHA1 atas penghitung 8 byte, dipotong dinamis, modulo 10^6.
#[must_use]
pub fn hotp(secret: &[u8], counter: u64) -> u32 {
    // HMAC menerima kunci dengan panjang berapa pun; `new_from_slice` tidak pernah gagal di sini.
    let Ok(mut mac) = Hmac::<Sha1>::new_from_slice(secret) else {
        return 0;
    };
    mac.update(&counter.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = usize::from(digest[digest.len() - 1] & 0x0f);
    let binary = u32::from_be_bytes([
        digest[offset] & 0x7f,
        digest[offset + 1],
        digest[offset + 2],
        digest[offset + 3],
    ]);
    binary % 10_u32.pow(DIGITS)
}

/// Kode TOTP untuk `unix_time` (detik sejak epoch).
#[must_use]
pub fn totp_at(secret: &[u8], unix_time: u64) -> u32 {
    hotp(secret, unix_time / STEP)
}

/// Langkah waktu (nomor jendela 30 detik) untuk `unix_time`.
#[must_use]
pub const fn step_of(unix_time: u64) -> u64 {
    unix_time / STEP
}

/// Kode yang diterima beserta langkahnya (disimpan sebagai `totp_last_step`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accepted {
    /// Langkah waktu yang cocok.
    pub step: u64,
}

/// Memeriksa `code` terhadap langkah `now/30 − 1 ..= +1`.
///
/// Kode harus tepat 6 digit angka ASCII. Langkah yang cocok harus lebih besar daripada
/// `last_step` (anti-pakai-ulang). Semua langkah kandidat selalu dihitung dan dibandingkan
/// dengan waktu-konstan; bila beberapa cocok, langkah terbesar yang dipilih.
#[must_use]
pub fn verify(secret: &[u8], code: &str, now: u64, last_step: Option<u64>) -> Option<Accepted> {
    let bytes = code.as_bytes();
    let well_formed = bytes.len() == DIGITS as usize && bytes.iter().all(u8::is_ascii_digit);
    // Kode salah bentuk tetap dibandingkan terhadap nilai nol agar jalurnya sama.
    let probe: [u8; DIGITS as usize] = if well_formed {
        let mut buf = [b'0'; DIGITS as usize];
        buf.copy_from_slice(bytes);
        buf
    } else {
        [b'x'; DIGITS as usize]
    };
    let center = step_of(now);
    let mut best: Option<u64> = None;
    for step in center.saturating_sub(SKEW)..=center.saturating_add(SKEW) {
        let expected = format_code(hotp(secret, step));
        let matches = bool::from(expected.as_slice().ct_eq(probe.as_slice()));
        let fresh = last_step.is_none_or(|last| step > last);
        if matches && fresh && well_formed {
            best = Some(best.map_or(step, |current| current.max(step)));
        }
    }
    best.map(|step| Accepted { step })
}

fn format_code(value: u32) -> [u8; DIGITS as usize] {
    let text = format!("{value:0>width$}", width = DIGITS as usize);
    let mut out = [b'0'; DIGITS as usize];
    out.copy_from_slice(text.as_bytes());
    out
}

/// Rahasia acak 160 bit dari sumber acak sistem operasi.
///
/// # Errors
///
/// `Internal` bila sumber acak tidak tersedia.
pub fn generate_secret() -> Result<[u8; SECRET_LEN], AccessError> {
    let mut secret = [0_u8; SECRET_LEN];
    getrandom::fill(&mut secret).map_err(|_| AccessError::Internal("random"))?;
    Ok(secret)
}

/// Rahasia dalam base32 tanpa padding, untuk dimasukkan manual atau di URI.
#[must_use]
pub fn secret_to_base32(secret: &[u8]) -> String {
    BASE32_NOPAD.encode(secret)
}

/// URI `otpauth://` untuk aplikasi autentikator. `issuer` dan `account` di-percent-encode.
#[must_use]
pub fn otpauth_uri(issuer: &str, account: &str, secret_b32: &str) -> String {
    let issuer = percent_encode(issuer);
    let label = format!("{issuer}:{}", percent_encode(account));
    format!(
        "otpauth://totp/{label}?secret={secret_b32}&issuer={issuer}&algorithm=SHA1&digits={DIGITS}&period={STEP}"
    )
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            {
                use std::fmt::Write as _;
                let _ = write!(out, "%{byte:02X}");
            }
        }
    }
    out
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// Rahasia ASCII "12345678901234567890" dari lampiran RFC 6238.
    const RFC_SECRET: &[u8] = b"12345678901234567890";

    fn code(value: u32) -> String {
        format!("{value:06}")
    }

    #[test]
    fn p5_rfc_6238_sha1_vectors() {
        // Nilai 8 digit di RFC; 6 digit = 6 digit terakhirnya.
        let vectors: [(u64, u32); 6] = [
            (59, 287_082),
            (1_111_111_109, 81_804),
            (1_111_111_111, 50_471),
            (1_234_567_890, 5_924),
            (2_000_000_000, 279_037),
            (20_000_000_000, 353_130),
        ];
        for (time, expected) in vectors {
            assert_eq!(totp_at(RFC_SECRET, time), expected, "t={time}");
        }
    }

    #[test]
    fn hotp_matches_the_rfc_4226_vectors() {
        let expected = [
            755_224, 287_082, 359_152, 969_429, 338_314, 254_676, 287_922, 162_583, 399_871,
            520_489,
        ];
        for (counter, value) in expected.into_iter().enumerate() {
            assert_eq!(hotp(RFC_SECRET, counter as u64), value);
        }
    }

    #[test]
    fn verify_accepts_the_window_and_rejects_outside_it() {
        let now = 1_700_000_000_u64;
        let center = step_of(now);
        for (delta, ok) in [
            (-2_i64, false),
            (-1, true),
            (0, true),
            (1, true),
            (2, false),
        ] {
            let step = center.checked_add_signed(delta).unwrap();
            let text = code(hotp(RFC_SECRET, step));
            assert_eq!(
                verify(RFC_SECRET, &text, now, None).is_some(),
                ok,
                "delta={delta}"
            );
        }
    }

    #[test]
    fn verify_rejects_replay_of_the_same_or_older_step() {
        let now = 1_700_000_000_u64;
        let step = step_of(now);
        let text = code(hotp(RFC_SECRET, step));
        let accepted = verify(RFC_SECRET, &text, now, None).unwrap();
        assert_eq!(accepted.step, step);
        assert!(verify(RFC_SECRET, &text, now, Some(step)).is_none());
        assert!(verify(RFC_SECRET, &text, now, Some(step + 5)).is_none());
        assert!(verify(RFC_SECRET, &text, now, Some(step - 1)).is_some());
    }

    #[test]
    fn verify_rejects_malformed_codes() {
        let now = 1_700_000_000_u64;
        let good = code(hotp(RFC_SECRET, step_of(now)));
        for bad in [
            "",
            "12345",
            "1234567",
            " 123456",
            "12345a",
            "１２３４５６",
            &format!("{good} "),
        ] {
            assert!(verify(RFC_SECRET, bad, now, None).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn verify_near_the_epoch_does_not_underflow() {
        let text = code(hotp(RFC_SECRET, 0));
        assert!(verify(RFC_SECRET, &text, 0, None).is_some());
        assert!(verify(RFC_SECRET, &text, u64::MAX, None).is_none());
    }

    #[test]
    fn secrets_are_160_bit_and_differ() {
        let first = generate_secret().unwrap();
        assert_eq!(first.len(), 20);
        assert_ne!(first, generate_secret().unwrap());
        assert_eq!(secret_to_base32(&first).len(), 32);
    }

    #[test]
    fn otpauth_uri_encodes_label_and_parameters() {
        let uri = otpauth_uri("Toko Online", "a+b@contoh.com", "JBSWY3DPEHPK3PXP");
        assert_eq!(
            uri,
            "otpauth://totp/Toko%20Online:a%2Bb%40contoh.com?secret=JBSWY3DPEHPK3PXP\
             &issuer=Toko%20Online&algorithm=SHA1&digits=6&period=30"
        );
    }

    proptest! {
        // P4: jendela ±1, anti-ulang, dan bentuk kode; tidak pernah panic.
        #[test]
        fn p4_window_and_replay(
            secret in proptest::collection::vec(any::<u8>(), 1..40),
            now in 100_u64..4_000_000_000,
            offset in -3_i64..=3,
            last in proptest::option::of(0_u64..140_000_000),
        ) {
            let center = step_of(now);
            let step = center.checked_add_signed(offset).unwrap();
            let text = code(hotp(&secret, step));
            let in_window = offset.unsigned_abs() <= SKEW;
            let fresh = last.is_none_or(|l| step > l);
            let result = verify(&secret, &text, now, last);
            // Kode dari langkah lain bisa kebetulan sama (1 dari 10^6); hanya periksa arah pasti.
            if in_window && fresh {
                prop_assert!(result.is_some());
            }
            if let Some(accepted) = result {
                prop_assert!(accepted.step.abs_diff(center) <= SKEW);
                prop_assert!(last.is_none_or(|l| accepted.step > l));
            }
        }

        #[test]
        fn p4_arbitrary_text_never_panics_and_only_six_digits_pass(
            secret in proptest::collection::vec(any::<u8>(), 1..40),
            text in "\\PC{0,12}",
        ) {
            let result = verify(&secret, &text, 1_700_000_000, None);
            if result.is_some() {
                prop_assert!(text.len() == 6 && text.bytes().all(|b| b.is_ascii_digit()));
            }
        }
    }
}
