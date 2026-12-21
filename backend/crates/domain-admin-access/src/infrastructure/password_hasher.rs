//! Argon2id di luar thread async (SPEC-006 C2, Requirement 3).
//!
//! Pekerjaan berjalan di `spawn_blocking` dengan paling banyak [`MAX_CONCURRENT_HASHES`] hash
//! bersamaan; permintaan yang tidak kebagian ditolak (`SERVICE_OVERLOADED`), bukan diantrekan.

use std::sync::Arc;

use argon2::password_hash::phc::PasswordHash as PhcHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::domain::password::{PasswordHash, normalize_password};
use crate::error::AccessError;

/// Paling banyak hash yang berjalan bersamaan (Requirement 3.5).
pub const MAX_CONCURRENT_HASHES: usize = 2;
/// Memori Argon2id dalam KiB (19 MiB, minimum rekomendasi OWASP).
pub const STANDARD_M_COST: u32 = 19 * 1024;
/// Iterasi Argon2id.
pub const STANDARD_T_COST: u32 = 2;
/// Paralelisme Argon2id.
pub const STANDARD_P_COST: u32 = 1;

/// Hasil verifikasi kata sandi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verification {
    /// Cocok dengan parameter yang masih memadai.
    Ok,
    /// Cocok, tetapi hash memakai parameter yang lebih lemah dan sebaiknya dihitung ulang.
    OkNeedsRehash,
    /// Tidak cocok (atau hash tersimpan tidak terbaca).
    Mismatch,
}

/// Pembuat dan pemeriksa hash Argon2id.
#[derive(Clone)]
pub struct Argon2Hasher {
    params: Params,
    permits: Arc<Semaphore>,
    dummy: PasswordHash,
}

impl std::fmt::Debug for Argon2Hasher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Argon2Hasher(***)")
    }
}

impl Argon2Hasher {
    /// Hasher dengan parameter produksi (19 MiB, t = 2, p = 1; Requirement 3.1).
    ///
    /// # Errors
    ///
    /// `Internal` bila hash dummy tidak dapat dibuat.
    pub fn standard() -> Result<Self, AccessError> {
        Self::with_params(STANDARD_M_COST, STANDARD_T_COST, STANDARD_P_COST)
    }

    /// Hasher dengan parameter sendiri (hanya untuk uji dan penyetelan beban; produksi memakai
    /// [`Argon2Hasher::standard`]). Hash dummy dibuat sekali di sini dengan parameter yang sama.
    ///
    /// # Errors
    ///
    /// `Internal` bila parameter ditolak Argon2.
    pub fn with_params(m_cost: u32, t_cost: u32, p_cost: u32) -> Result<Self, AccessError> {
        let params = Params::new(m_cost, t_cost, p_cost, None)
            .map_err(|_| AccessError::Internal("argon2"))?;
        let dummy = hash_blocking(&params, "kata-sandi-tiruan-untuk-waktu-konstan")?;
        Ok(Self {
            params,
            permits: Arc::new(Semaphore::new(MAX_CONCURRENT_HASHES)),
            dummy,
        })
    }

    fn acquire(&self) -> Result<OwnedSemaphorePermit, AccessError> {
        Arc::clone(&self.permits)
            .try_acquire_owned()
            .map_err(|_| AccessError::Overloaded)
    }

    /// Membuat hash PHC dengan salt acak 16 byte dari kata sandi yang dinormalkan NFKC.
    ///
    /// # Errors
    ///
    /// - [`AccessError::Overloaded`] bila dua hash sedang berjalan;
    /// - `Internal` bila hashing gagal.
    pub async fn hash(&self, password: &str) -> Result<PasswordHash, AccessError> {
        let permit = self.acquire()?;
        let params = self.params.clone();
        let normalized = normalize_password(password);
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            hash_blocking(&params, &normalized)
        })
        .await
        .map_err(|_| AccessError::Internal("hash_task"))?
    }

    /// Memverifikasi `password` terhadap `hash`.
    ///
    /// # Errors
    ///
    /// - [`AccessError::Overloaded`] bila dua hash sedang berjalan;
    /// - `Internal` bila tugas latar gagal.
    pub async fn verify(
        &self,
        password: &str,
        hash: &PasswordHash,
    ) -> Result<Verification, AccessError> {
        let permit = self.acquire()?;
        let current = self.params.clone();
        let normalized = normalize_password(password);
        let stored = hash.as_phc().to_owned();
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            verify_blocking(&current, &normalized, &stored)
        })
        .await
        .map_err(|_| AccessError::Internal("hash_task"))
    }

    /// Memverifikasi terhadap hash tetap dengan parameter yang sama untuk email tak dikenal,
    /// sehingga waktunya tidak membedakan akun yang ada (Requirement 3.6). Hasilnya dibuang.
    ///
    /// # Errors
    ///
    /// Sama dengan [`Argon2Hasher::verify`].
    pub async fn dummy_verify(&self, password: &str) -> Result<(), AccessError> {
        self.verify(password, &self.dummy).await.map(|_| ())
    }
}

fn hash_blocking(params: &Params, normalized: &str) -> Result<PasswordHash, AccessError> {
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params.clone());
    let phc = argon
        .hash_password(normalized.as_bytes())
        .map_err(|_| AccessError::Internal("argon2"))?;
    Ok(PasswordHash::from_phc(phc.to_string()))
}

fn verify_blocking(current: &Params, normalized: &str, stored: &str) -> Verification {
    let Ok(parsed) = PhcHash::new(stored) else {
        tracing::error!("hash kata sandi tersimpan tidak terbaca");
        return Verification::Mismatch;
    };
    let verified = Argon2::default().verify_password(normalized.as_bytes(), &parsed);
    if verified.is_err() {
        return Verification::Mismatch;
    }
    let weaker = parsed.algorithm.as_str() != Algorithm::Argon2id.ident().as_str()
        || Params::try_from(&parsed).map_or(true, |stored_params| {
            stored_params.m_cost() < current.m_cost()
                || stored_params.t_cost() < current.t_cost()
                || stored_params.p_cost() < current.p_cost()
        });
    if weaker {
        Verification::OkNeedsRehash
    } else {
        Verification::Ok
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn cheap() -> Argon2Hasher {
        Argon2Hasher::with_params(64, 1, 1).unwrap()
    }

    #[tokio::test]
    async fn standard_parameters_meet_the_requirement() {
        let hasher = Argon2Hasher::standard().unwrap();
        let hash = hasher.hash("kata sandi yang cukup panjang").await.unwrap();
        let text = hash.as_phc();
        assert!(
            text.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
            "{text}"
        );
        assert_eq!(
            hasher
                .verify("kata sandi yang cukup panjang", &hash)
                .await
                .unwrap(),
            Verification::Ok
        );
        assert_eq!(
            hasher.verify("salah", &hash).await.unwrap(),
            Verification::Mismatch
        );
    }

    #[tokio::test]
    async fn weaker_stored_parameters_ask_for_a_rehash() {
        let weak = Argon2Hasher::with_params(32, 1, 1).unwrap();
        let strong = Argon2Hasher::with_params(64, 2, 1).unwrap();
        let hash = weak.hash("kata sandi panjang").await.unwrap();
        assert_eq!(
            strong.verify("kata sandi panjang", &hash).await.unwrap(),
            Verification::OkNeedsRehash
        );
        assert_eq!(
            weak.verify("kata sandi panjang", &hash).await.unwrap(),
            Verification::Ok
        );
        assert_eq!(
            strong.verify("lain", &hash).await.unwrap(),
            Verification::Mismatch
        );
    }

    #[tokio::test]
    async fn password_is_normalized_with_nfkc_before_hashing() {
        let hasher = cheap();
        let hash = hasher.hash("ｋａｔａ-ｓａｎｄｉ-ｌａｎｇ").await.unwrap();
        assert_eq!(
            hasher.verify("kata-sandi-lang", &hash).await.unwrap(),
            Verification::Ok
        );
    }

    #[tokio::test]
    async fn garbage_and_foreign_hashes_never_verify() {
        let hasher = cheap();
        for stored in [
            "",
            "bukan-phc",
            "$argon2id$v=19$m=64,t=1,p=1$c2FsdA$aGFzaA",
            "$2b$12$abc",
        ] {
            let hash = PasswordHash::from_phc(stored);
            assert_eq!(
                hasher.verify("apa saja", &hash).await.unwrap(),
                Verification::Mismatch
            );
        }
    }

    #[tokio::test]
    async fn at_most_two_hashes_run_and_the_third_is_overloaded() {
        let hasher = Argon2Hasher::with_params(64 * 1024, 3, 1).unwrap();
        let (first, second, third) = tokio::join!(
            hasher.hash("kata sandi panjang"),
            hasher.hash("kata sandi panjang"),
            async {
                // Beri kesempatan dua tugas pertama mengambil izin.
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                hasher.hash("kata sandi panjang").await
            }
        );
        assert_eq!(third.unwrap_err(), AccessError::Overloaded);
        assert!(first.is_ok() && second.is_ok());
        assert!(
            hasher.hash("kata sandi panjang").await.is_ok(),
            "izin kembali setelah selesai"
        );
    }

    #[tokio::test]
    async fn dummy_verify_runs_without_error_and_debug_is_masked() {
        let hasher = cheap();
        hasher.dummy_verify("apa saja").await.unwrap();
        assert_eq!(format!("{hasher:?}"), "Argon2Hasher(***)");
    }

    // P3: roundtrip, salt acak, dan password lain ditolak.
    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]
        #[test]
        fn p3_roundtrip_and_salting(p in "\\PC{1,40}", q in "\\PC{1,40}") {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            runtime.block_on(async {
                let hasher = cheap();
                let first = hasher.hash(&p).await.unwrap();
                let second = hasher.hash(&p).await.unwrap();
                prop_assert_ne!(first.as_phc(), second.as_phc());
                prop_assert_eq!(hasher.verify(&p, &first).await.unwrap(), Verification::Ok);
                if normalize_password(&p) != normalize_password(&q) {
                    prop_assert_eq!(hasher.verify(&q, &first).await.unwrap(), Verification::Mismatch);
                }
                Ok(())
            })?;
        }
    }
}
