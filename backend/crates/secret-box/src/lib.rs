//! Enkripsi rahasia AES-256-GCM dengan format tersimpan berversi (SPEC-006 C9, ADR-015).
//!
//! Dipakai `domain-admin-access` (rahasia TOTP) dan kelak `domain-store` (kata sandi SMTP).
//! Format tersimpan: `versi (1 byte) | nonce (12 byte acak) | ciphertext + tag`. Data tambahan
//! terautentikasi (AAD) mengikat ciphertext pada pemiliknya, sehingga tidak bisa dipindah ke
//! baris lain. Byte versi memungkinkan rotasi kunci atau algoritma kelak.

use std::fmt;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// Versi format yang ditulis dan satu-satunya yang dibaca saat ini.
const FORMAT_VERSION: u8 = 1;
/// Panjang kunci AES-256 dalam byte.
pub const KEY_LEN: usize = 32;
/// Panjang nonce AES-GCM dalam byte.
const NONCE_LEN: usize = 12;
/// Panjang tag autentikasi GCM dalam byte.
const TAG_LEN: usize = 16;

/// Kegagalan memakai [`SecretBox`]. Pesan tidak pernah memuat kunci, plaintext, atau ciphertext.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SecretBoxError {
    /// Kunci bukan base64 yang sah atau panjangnya bukan 32 byte.
    #[error("kunci rahasia harus 32 byte yang disandikan base64")]
    InvalidKey,
    /// Sumber acak sistem operasi tidak tersedia.
    #[error("sumber acak sistem tidak tersedia")]
    Random,
    /// Data tersimpan terlalu pendek atau berversi tidak dikenal.
    #[error("data terenkripsi rusak atau berversi tidak dikenal")]
    Malformed,
    /// Autentikasi gagal: kunci, AAD, atau byte data tidak cocok.
    #[error("data terenkripsi tidak dapat dibuka")]
    Decrypt,
}

/// Kotak rahasia berkunci AES-256-GCM. `Debug` tidak memuat kunci.
#[derive(Clone)]
pub struct SecretBox {
    cipher: Aes256Gcm,
}

impl fmt::Debug for SecretBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretBox(***)")
    }
}

impl SecretBox {
    /// Membuat kotak dari 32 byte kunci mentah.
    #[must_use]
    pub fn from_key(key: &[u8; KEY_LEN]) -> Self {
        Self {
            cipher: Aes256Gcm::new(&Key::<Aes256Gcm>::from(*key)),
        }
    }

    /// Membuat kotak dari nilai lingkungan `APP_SECRET_KEY`: 32 byte yang disandikan base64
    /// standar (spasi di tepi diabaikan).
    ///
    /// # Errors
    ///
    /// [`SecretBoxError::InvalidKey`] bila bukan base64 sah atau panjangnya bukan 32 byte.
    pub fn from_env_value(base64_key: &str) -> Result<Self, SecretBoxError> {
        let bytes = STANDARD
            .decode(base64_key.trim())
            .map_err(|_| SecretBoxError::InvalidKey)?;
        let key: [u8; KEY_LEN] = bytes.try_into().map_err(|_| SecretBoxError::InvalidKey)?;
        Ok(Self::from_key(&key))
    }

    /// Mengenkripsi `plaintext` dengan nonce acak baru dan mengikatnya pada `aad`.
    ///
    /// # Errors
    ///
    /// [`SecretBoxError::Random`] bila sumber acak sistem gagal; [`SecretBoxError::Decrypt`] bila
    /// pustaka enkripsi menolak masukan (tidak terjadi untuk ukuran wajar).
    pub fn seal(&self, plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>, SecretBoxError> {
        let mut nonce_bytes = [0_u8; NONCE_LEN];
        getrandom::fill(&mut nonce_bytes).map_err(|_| SecretBoxError::Random)?;
        let ciphertext = self
            .cipher
            .encrypt(
                &Nonce::from(nonce_bytes),
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .map_err(|_| SecretBoxError::Decrypt)?;
        let mut sealed = Vec::with_capacity(1 + NONCE_LEN + ciphertext.len());
        sealed.push(FORMAT_VERSION);
        sealed.extend_from_slice(&nonce_bytes);
        sealed.extend_from_slice(&ciphertext);
        Ok(sealed)
    }

    /// Membuka data hasil [`SecretBox::seal`] dengan `aad` yang sama.
    ///
    /// # Errors
    ///
    /// - [`SecretBoxError::Malformed`] bila data terlalu pendek atau versinya tidak dikenal;
    /// - [`SecretBoxError::Decrypt`] bila kunci, `aad`, atau byte data berbeda dari saat `seal`.
    pub fn open(&self, sealed: &[u8], aad: &[u8]) -> Result<Vec<u8>, SecretBoxError> {
        if sealed.len() < 1 + NONCE_LEN + TAG_LEN || sealed[0] != FORMAT_VERSION {
            return Err(SecretBoxError::Malformed);
        }
        let (nonce, ciphertext) = sealed[1..].split_at(NONCE_LEN);
        let nonce = Nonce::try_from(nonce).map_err(|_| SecretBoxError::Malformed)?;
        self.cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: ciphertext,
                    aad,
                },
            )
            .map_err(|_| SecretBoxError::Decrypt)
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn boxed(byte: u8) -> SecretBox {
        SecretBox::from_key(&[byte; KEY_LEN])
    }

    #[test]
    fn env_value_must_be_32_bytes_of_base64() {
        let good = STANDARD.encode([7_u8; 32]);
        assert!(SecretBox::from_env_value(&good).is_ok());
        assert!(SecretBox::from_env_value(&format!("  {good}\n")).is_ok());
        for bad in [
            "",
            "bukan-base64!!",
            &STANDARD.encode([1_u8; 31]),
            &STANDARD.encode([1_u8; 33]),
        ] {
            assert_eq!(
                SecretBox::from_env_value(bad).unwrap_err(),
                SecretBoxError::InvalidKey
            );
        }
    }

    #[test]
    fn stored_format_is_version_nonce_ciphertext_tag() {
        let sealed = boxed(1).seal(b"abc", b"aad").unwrap();
        assert_eq!(sealed[0], FORMAT_VERSION);
        assert_eq!(sealed.len(), 1 + NONCE_LEN + 3 + TAG_LEN);
    }

    #[test]
    fn unknown_version_and_short_input_are_malformed() {
        let mut sealed = boxed(1).seal(b"abc", b"aad").unwrap();
        assert_eq!(
            boxed(1).open(&sealed[..10], b"aad").unwrap_err(),
            SecretBoxError::Malformed
        );
        sealed[0] = 2;
        assert_eq!(
            boxed(1).open(&sealed, b"aad").unwrap_err(),
            SecretBoxError::Malformed
        );
        assert_eq!(
            boxed(1).open(&[], b"").unwrap_err(),
            SecretBoxError::Malformed
        );
    }

    #[test]
    fn debug_hides_the_key() {
        let text = format!("{:?}", boxed(0xAB));
        assert_eq!(text, "SecretBox(***)");
        assert!(!text.contains("171"));
    }

    #[test]
    fn error_messages_carry_no_data() {
        for error in [
            SecretBoxError::InvalidKey,
            SecretBoxError::Random,
            SecretBoxError::Malformed,
            SecretBoxError::Decrypt,
        ] {
            assert_ne!(error.to_string(), "");
        }
    }

    proptest! {
        // P15: roundtrip, AAD lain, kunci lain, byte diubah, dan nonce acak.
        #[test]
        fn p15_seal_and_open(
            plaintext in proptest::collection::vec(any::<u8>(), 0..200),
            aad in proptest::collection::vec(any::<u8>(), 0..40),
            other_aad in proptest::collection::vec(any::<u8>(), 0..40),
            flip in any::<proptest::sample::Index>(),
        ) {
            let secret_box = boxed(1);
            let sealed = secret_box.seal(&plaintext, &aad).unwrap();
            prop_assert_eq!(secret_box.open(&sealed, &aad).unwrap(), plaintext.clone());
            if other_aad != aad {
                prop_assert!(secret_box.open(&sealed, &other_aad).is_err());
            }
            prop_assert!(boxed(2).open(&sealed, &aad).is_err());
            let mut tampered = sealed.clone();
            let at = flip.index(tampered.len());
            tampered[at] ^= 0x01;
            prop_assert!(secret_box.open(&tampered, &aad).is_err());
            prop_assert_ne!(secret_box.seal(&plaintext, &aad).unwrap(), sealed);
        }
    }
}
