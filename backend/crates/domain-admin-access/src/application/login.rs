//! Login dua langkah, pendaftaran 2FA, dan logout (SPEC-006 Requirement 4, 5.5 sampai 5.8, 7).

use sqlx::PgConnection;
use uuid::Uuid;

use super::{AdminAccess, ClientInfo, LoginOutcome, SignedIn, TotpEnrollment, retry_after};
use crate::domain::admin_user::TotpState;
use crate::domain::events::{AdminEvent, FailReason, TotpAction, mask_email};
use crate::domain::role::Principal;
use crate::domain::session::{SecretToken, issue_token};
use crate::domain::throttle::{
    ThrottleState, account_key, after_failure, after_success, check, ip_after_attempt, ip_check,
    ip_key, normalize_email,
};
use crate::domain::totp;
use crate::error::AccessError;
use crate::infrastructure::password_hasher::Verification;
use crate::infrastructure::repo::{self, NewSession, UserRecord};

impl AdminAccess {
    /// Langkah pertama: email dan kata sandi → Challenge (Requirement 4.1, 4.2, 7).
    ///
    /// Urutan: batas IP, kunci akun (tanpa memeriksa kata sandi), lalu verifikasi hash (atau
    /// hash dummy untuk akun yang tidak ada atau nonaktif). Semua kegagalan memakai respons yang
    /// sama.
    ///
    /// # Errors
    ///
    /// - [`AccessError::TooManyAttempts`] bila IP atau akun terkunci;
    /// - [`AccessError::InvalidCredentials`] untuk email tak dikenal, kata sandi salah, atau akun
    ///   nonaktif;
    /// - [`AccessError::Overloaded`] bila antrean hash penuh;
    /// - kesalahan database atau internal.
    pub async fn login(
        &self,
        email: &str,
        password: &str,
        client: &ClientInfo,
    ) -> Result<LoginOutcome, AccessError> {
        let email = normalize_email(email);
        self.gate_login(&email, client).await?;

        let record = {
            let mut conn = self.pool.acquire().await?;
            repo::find_user_by_email(&mut conn, &email).await?
        };
        let Some(record) = record else {
            self.hasher.dummy_verify(password).await?;
            return self
                .fail_login(&email, client, FailReason::UnknownAccount)
                .await;
        };
        if !record.user.is_active() {
            self.hasher.dummy_verify(password).await?;
            return self.fail_login(&email, client, FailReason::Inactive).await;
        }
        let verification = self.hasher.verify(password, &record.password_hash).await?;
        if verification == Verification::Mismatch {
            return self
                .fail_login(&email, client, FailReason::BadPassword)
                .await;
        }
        // Rehash di luar transaksi; bila antrean penuh, ditunda ke login berikutnya.
        let rehashed = if verification == Verification::OkNeedsRehash {
            self.hasher.hash(password).await.ok()
        } else {
            None
        };
        self.start_challenge(&record, rehashed.as_ref()).await
    }

    /// Pemeriksaan sebelum kata sandi disentuh: menghitung percobaan IP, lalu memeriksa kunci
    /// akun (Requirement 7.2, 7.4, 11.5).
    async fn gate_login(&self, email: &str, client: &ClientInfo) -> Result<(), AccessError> {
        let now = self.now();
        let policy = self.settings.throttle;
        let mut tx = self.pool.begin().await?;
        let key = ip_key(&client.ip.to_string());
        let row = repo::lock_throttle(&mut tx, &key, now).await?;
        let row = ip_after_attempt(&row, now, &policy);
        repo::save_throttle(&mut tx, &key, &row, now).await?;
        if let ThrottleState::Locked { until } = ip_check(&row, now, &policy) {
            tx.commit().await?;
            return Err(AccessError::TooManyAttempts {
                retry_after_secs: retry_after(until, now),
            });
        }
        let account = repo::read_throttle(&mut tx, &account_key(email)).await?;
        if let Some(ThrottleState::Locked { until }) = account.map(|row| check(&row, now)) {
            let event = AdminEvent::GagalMasuk {
                email_masked: mask_email(email),
                ip_masked: client.ip_masked(),
                user_agent: client.user_agent_clipped(),
                reason: FailReason::Locked,
            };
            self.emit(&mut tx, &event).await?;
            tx.commit().await?;
            return Err(AccessError::TooManyAttempts {
                retry_after_secs: retry_after(until, now),
            });
        }
        tx.commit().await?;
        Ok(())
    }

    /// Mencatat kegagalan (Throttle dan event) dalam satu transaksi, lalu menolak seragam.
    async fn fail_login<T>(
        &self,
        email: &str,
        client: &ClientInfo,
        reason: FailReason,
    ) -> Result<T, AccessError> {
        let now = self.now();
        let mut tx = self.pool.begin().await?;
        self.record_failure(&mut tx, email, now).await?;
        let event = AdminEvent::GagalMasuk {
            email_masked: mask_email(email),
            ip_masked: client.ip_masked(),
            user_agent: client.user_agent_clipped(),
            reason,
        };
        self.emit(&mut tx, &event).await?;
        tx.commit().await?;
        Err(AccessError::InvalidCredentials)
    }

    /// Menambah hitungan kegagalan kunci akun di transaksi pemanggil.
    pub(crate) async fn record_failure(
        &self,
        conn: &mut PgConnection,
        email: &str,
        now: shared_kernel::Timestamp,
    ) -> Result<(), AccessError> {
        let key = account_key(email);
        let row = repo::lock_throttle(conn, &key, now).await?;
        let next = after_failure(&row, now, &self.settings.throttle);
        repo::save_throttle(conn, &key, &next, now).await
    }

    /// Membuat Challenge setelah kata sandi benar (dan menyimpan rehash bila ada).
    async fn start_challenge(
        &self,
        record: &UserRecord,
        rehashed: Option<&crate::domain::password::PasswordHash>,
    ) -> Result<LoginOutcome, AccessError> {
        let now = self.now();
        let issued = issue_token()?;
        let mut tx = self.pool.begin().await?;
        if let Some(hash) = rehashed {
            repo::set_password(
                &mut tx,
                record.user.id(),
                hash,
                record.user.must_change_password(),
                now,
            )
            .await?;
        }
        repo::insert_challenge(
            &mut tx,
            Uuid::now_v7(),
            record.user.id(),
            &issued.hash,
            now,
            now + self.settings.session.challenge_ttl,
        )
        .await?;
        tx.commit().await?;
        Ok(LoginOutcome {
            mfa_token: issued.raw,
            totp_enrolled: record.user.totp() == TotpState::Active,
            must_change_password: record.user.must_change_password(),
        })
    }

    /// Membuat rahasia TOTP "menunggu konfirmasi" untuk akun yang belum mendaftar 2FA
    /// (Requirement 4.7). Rahasia dikembalikan sekali dan tersimpan terenkripsi dengan AAD id akun.
    ///
    /// # Errors
    ///
    /// [`AccessError::InvalidCode`] bila Challenge tidak sah, kedaluwarsa, habis percobaannya,
    /// atau 2FA akun itu sudah aktif; kesalahan database atau internal.
    pub async fn enroll_totp(&self, mfa_token: &str) -> Result<TotpEnrollment, AccessError> {
        let now = self.now();
        let token = SecretToken::parse(mfa_token).ok_or(AccessError::InvalidCode)?;
        let mut tx = self.pool.begin().await?;
        let challenge = repo::find_challenge_for_update(&mut tx, &token.hash())
            .await?
            .filter(|c| now < c.expires_at && c.attempts < self.settings.session.challenge_attempts)
            .ok_or(AccessError::InvalidCode)?;
        let record = repo::find_user_by_id(&mut tx, challenge.user, true)
            .await?
            .filter(|r| r.user.is_active() && r.user.totp() != TotpState::Active)
            .ok_or(AccessError::InvalidCode)?;
        let secret = totp::generate_secret()?;
        let sealed = self
            .secrets
            .seal(&secret, record.user.id().as_uuid().as_bytes())?;
        repo::set_totp_pending(&mut tx, record.user.id(), &sealed, now).await?;
        tx.commit().await?;
        let secret_b32 = totp::secret_to_base32(&secret);
        Ok(TotpEnrollment {
            otpauth_uri: totp::otpauth_uri(
                &self.settings.totp_issuer,
                record.user.email(),
                &secret_b32,
            ),
            secret: secret_b32,
        })
    }

    /// Langkah kedua: kode TOTP → Session (Requirement 4.4 sampai 4.9).
    ///
    /// Tidak ada jalur lain yang membuat Session. Kode salah, kedaluwarsa, atau terpakai
    /// menambah hitungan percobaan Challenge dan Throttle akun. Keberhasilan menghabiskan
    /// Challenge, mengaktifkan 2FA yang menunggu, mereset Throttle akun, dan menulis `AdminMasuk`.
    ///
    /// # Errors
    ///
    /// - [`AccessError::InvalidCode`] untuk Challenge tidak sah/habis atau kode salah;
    /// - [`AccessError::TooManyAttempts`] bila akun terkunci;
    /// - kesalahan database atau internal.
    pub async fn verify_totp(
        &self,
        mfa_token: &str,
        code: &str,
        client: &ClientInfo,
    ) -> Result<SignedIn, AccessError> {
        let now = self.now();
        let token = SecretToken::parse(mfa_token).ok_or(AccessError::InvalidCode)?;
        let mut tx = self.pool.begin().await?;
        let challenge = repo::find_challenge_for_update(&mut tx, &token.hash())
            .await?
            .filter(|c| now < c.expires_at && c.attempts < self.settings.session.challenge_attempts)
            .ok_or(AccessError::InvalidCode)?;
        let record = repo::find_user_by_id(&mut tx, challenge.user, true)
            .await?
            .filter(|r| r.user.is_active())
            .ok_or(AccessError::InvalidCode)?;
        let user = record.user.id();
        let email = record.user.email().to_owned();

        let key = account_key(&email);
        let row = repo::lock_throttle(&mut tx, &key, now).await?;
        if let ThrottleState::Locked { until } = check(&row, now) {
            tx.commit().await?;
            return Err(AccessError::TooManyAttempts {
                retry_after_secs: retry_after(until, now),
            });
        }

        let accepted = self.check_code(&mut tx, &record, code, now).await?;
        if !accepted {
            repo::bump_challenge_attempts(&mut tx, challenge.id, now).await?;
            let next = after_failure(&row, now, &self.settings.throttle);
            repo::save_throttle(&mut tx, &key, &next, now).await?;
            let event = AdminEvent::GagalMasuk {
                email_masked: mask_email(&email),
                ip_masked: client.ip_masked(),
                user_agent: client.user_agent_clipped(),
                reason: FailReason::BadCode,
            };
            self.emit(&mut tx, &event).await?;
            tx.commit().await?;
            return Err(AccessError::InvalidCode);
        }

        repo::delete_challenge(&mut tx, challenge.id).await?;
        if record.user.totp() == TotpState::Pending {
            repo::activate_totp(&mut tx, user, now).await?;
            let event = AdminEvent::TotpDiubah {
                actor: Some(user),
                admin: user,
                action: TotpAction::Enrolled,
            };
            self.emit(&mut tx, &event).await?;
        }
        let signed_in = self.create_session(&mut tx, &record, client, now).await?;
        repo::save_throttle(&mut tx, &key, &after_success(now), now).await?;
        let event = AdminEvent::Masuk {
            admin: user,
            ip_masked: client.ip_masked(),
            user_agent: client.user_agent_clipped(),
        };
        self.emit(&mut tx, &event).await?;
        tx.commit().await?;
        Ok(signed_in)
    }

    /// Memeriksa kode terhadap rahasia tersimpan dan memajukan langkah terakhir secara atomik.
    async fn check_code(
        &self,
        conn: &mut PgConnection,
        record: &UserRecord,
        code: &str,
        now: shared_kernel::Timestamp,
    ) -> Result<bool, AccessError> {
        let user = record.user.id();
        let (Some(sealed), TotpState::Pending | TotpState::Active) =
            (&record.totp_secret_sealed, record.user.totp())
        else {
            return Ok(false);
        };
        let secret = self.secrets.open(sealed, user.as_uuid().as_bytes())?;
        let now_unix = u64::try_from(now.unix_timestamp()).unwrap_or(0);
        let last = record.totp_last_step.and_then(|s| u64::try_from(s).ok());
        let Some(accepted) = totp::verify(&secret, code, now_unix, last) else {
            return Ok(false);
        };
        let step = i64::try_from(accepted.step).map_err(|_| AccessError::Internal("totp_step"))?;
        repo::advance_totp_step(conn, user, step).await
    }

    /// Membuat Session baru (token tidak pernah dipakai ulang) dan memangkas yang berlebih.
    async fn create_session(
        &self,
        conn: &mut PgConnection,
        record: &UserRecord,
        client: &ClientInfo,
        now: shared_kernel::Timestamp,
    ) -> Result<SignedIn, AccessError> {
        let session = issue_token()?;
        let csrf = issue_token()?;
        let user = record.user.id();
        repo::insert_session(
            conn,
            &NewSession {
                id: Uuid::now_v7(),
                user,
                token_hash: session.hash,
                csrf_hash: csrf.hash,
                ip_masked: &client.ip_masked(),
                user_agent: &client.user_agent_clipped(),
                now,
                expires_at: now + self.settings.session.absolute,
            },
        )
        .await?;
        let keep = i64::try_from(self.settings.session.max_per_user).unwrap_or(i64::MAX);
        repo::trim_sessions(conn, user, keep).await?;
        Ok(SignedIn {
            principal: principal_of(record),
            session_token: session.raw,
            csrf_token: csrf.raw,
        })
    }
}

pub(crate) fn principal_of(record: &UserRecord) -> Principal {
    principal_from_user(&record.user)
}

pub(crate) fn principal_from_user(user: &crate::domain::admin_user::AdminUser) -> Principal {
    Principal {
        id: user.id(),
        name: user.name().to_owned(),
        email: user.email().to_owned(),
        role: user.role(),
        must_change_password: user.must_change_password(),
    }
}
