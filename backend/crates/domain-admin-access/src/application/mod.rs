//! Use case akses admin di atas PostgreSQL (SPEC-006 C4 sampai C8, Requirement 4 sampai 12).
//!
//! [`AdminAccess`] menggabungkan pool, `Clock`, hasher kata sandi, dan kotak rahasia. Setiap
//! use case yang mengubah data membuka satu transaksi dan menulis event outbox di dalamnya
//! (Requirement 11.1, 11.4); percobaan yang gagal tetap dicatat (Throttle dan event) sebelum
//! error dikembalikan.

mod login;
mod maintenance;
mod profile;
mod session;
mod users;

use std::net::IpAddr;
use std::sync::Arc;

use shared_kernel::{Clock, Timestamp};
use sqlx::{PgConnection, PgPool};

use crate::domain::events::{AdminEvent, clip_user_agent, mask_ip};
use crate::domain::role::{Permission, Principal};
use crate::domain::session::{SecretToken, SessionConfig};
use crate::domain::throttle::ThrottlePolicy;
use crate::error::AccessError;
use crate::infrastructure::password_hasher::Argon2Hasher;
use secret_box::SecretBox;

pub use maintenance::PurgeReport;
pub use users::{CreateUser, UserPage};

/// Pengaturan perilaku; bawaannya sesuai requirement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessSettings {
    /// Umur Session dan Challenge.
    pub session: SessionConfig,
    /// Kebijakan penguncian.
    pub throttle: ThrottlePolicy,
    /// Nama penerbit di URI `otpauth://`.
    pub totp_issuer: String,
}

impl Default for AccessSettings {
    fn default() -> Self {
        Self {
            session: SessionConfig::default(),
            throttle: ThrottlePolicy::default(),
            totp_issuer: "Toko Online".to_owned(),
        }
    }
}

/// Keterangan klien untuk Throttle, Session, dan event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientInfo {
    /// Alamat IP klien (lihat `client_ip` di `app-api`).
    pub ip: IpAddr,
    /// Agen pengguna mentah; dipangkas saat disimpan.
    pub user_agent: String,
}

impl ClientInfo {
    pub(crate) fn ip_masked(&self) -> String {
        mask_ip(self.ip)
    }

    pub(crate) fn user_agent_clipped(&self) -> String {
        clip_user_agent(&self.user_agent)
    }
}

/// Hasil langkah pertama login (Requirement 4.1).
#[derive(Debug, Clone)]
pub struct LoginOutcome {
    /// Token Challenge untuk langkah kode TOTP.
    pub mfa_token: SecretToken,
    /// Apakah 2FA sudah terdaftar dan terkonfirmasi.
    pub totp_enrolled: bool,
    /// Wajib mengganti kata sandi setelah masuk.
    pub must_change_password: bool,
}

/// Rahasia TOTP yang baru dibuat, ditampilkan sekali (Requirement 4.7). `Debug` disamarkan.
#[derive(Clone)]
pub struct TotpEnrollment {
    /// Rahasia dalam base32.
    pub secret: String,
    /// URI `otpauth://` untuk dipindai.
    pub otpauth_uri: String,
}

impl std::fmt::Debug for TotpEnrollment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TotpEnrollment(***)")
    }
}

/// Login penuh berhasil (Requirement 4.4).
#[derive(Debug, Clone)]
pub struct SignedIn {
    /// Akun yang masuk.
    pub principal: Principal,
    /// Token Session untuk cookie.
    pub session_token: SecretToken,
    /// `CSRF_Token` untuk badan respons.
    pub csrf_token: SecretToken,
}

/// Hasil `Authenticate`: Principal beserta keadaan Session-nya.
#[derive(Debug, Clone)]
pub struct AuthContext {
    /// Admin yang terautentikasi.
    pub principal: Principal,
    /// Id Session.
    pub session_id: uuid::Uuid,
    pub(crate) csrf_hash: Vec<u8>,
    /// Waktu aktif terakhir perlu diperbarui (lebih tua dari 60 detik).
    pub should_touch: bool,
}

impl AuthContext {
    /// Membandingkan `CSRF_Token` yang dikirim klien dengan hash tersimpan, waktu-konstan.
    #[must_use]
    pub fn csrf_matches(&self, presented: &str) -> bool {
        crate::domain::session::hashes_match(
            &self.csrf_hash,
            &crate::domain::session::hash_token(presented),
        )
    }
}

/// Data untuk `GET /admin/me` (Requirement 8.6).
#[derive(Debug, Clone)]
pub struct MeView {
    /// Admin.
    pub principal: Principal,
    /// Izin yang dimiliki perannya.
    pub permissions: &'static [Permission],
    /// `CSRF_Token` baru (token lama diputar; Keputusan terbuka 5).
    pub csrf_token: SecretToken,
}

/// Pintu masuk semua use case akses admin.
#[derive(Clone)]
pub struct AdminAccess {
    pub(crate) pool: PgPool,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) hasher: Argon2Hasher,
    pub(crate) secrets: SecretBox,
    pub(crate) settings: AccessSettings,
}

impl std::fmt::Debug for AdminAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AdminAccess(***)")
    }
}

impl AdminAccess {
    /// Use case untuk pemeliharaan saja (job pembersihan worker): tidak pernah mengubah atau
    /// memeriksa kata sandi dan rahasia TOTP, jadi hasher dibuat paling murah dan kunci rahasia
    /// berisi nol (tidak pernah dipakai).
    ///
    /// # Errors
    ///
    /// [`AccessError::Internal`] bila hasher tidak dapat dibuat.
    pub fn for_maintenance(pool: PgPool, clock: Arc<dyn Clock>) -> Result<Self, AccessError> {
        Ok(Self::new(
            pool,
            clock,
            Argon2Hasher::with_params(8, 1, 1)?,
            SecretBox::from_key(&[0_u8; 32]),
            AccessSettings::default(),
        ))
    }

    /// Merakit use case dari bagian-bagiannya.
    #[must_use]
    pub fn new(
        pool: PgPool,
        clock: Arc<dyn Clock>,
        hasher: Argon2Hasher,
        secrets: SecretBox,
        settings: AccessSettings,
    ) -> Self {
        Self {
            pool,
            clock,
            hasher,
            secrets,
            settings,
        }
    }

    /// Pengaturan yang berlaku.
    #[must_use]
    pub fn settings(&self) -> &AccessSettings {
        &self.settings
    }

    pub(crate) fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// Menulis event di transaksi pemanggil.
    pub(crate) async fn emit(
        &self,
        conn: &mut PgConnection,
        event: &AdminEvent,
    ) -> Result<(), AccessError> {
        let new = event.to_new_event(self.clock.as_ref())?;
        outbox::write_event(conn, new).await?;
        Ok(())
    }
}

/// Detik sampai `until`, minimal 1, untuk `Retry-After`.
pub(crate) fn retry_after(until: Timestamp, now: Timestamp) -> u32 {
    u32::try_from((until - now).whole_seconds().max(1)).unwrap_or(u32::MAX)
}
