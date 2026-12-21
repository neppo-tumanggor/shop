//! Alat bantu uji integrasi.

use std::net::IpAddr;
use std::sync::Arc;

use data_encoding::BASE32_NOPAD;
use shared_kernel::{AdminUserId, Clock, ManualClock, Timestamp};
use sqlx::PgPool;

use crate::domain::totp;
use crate::{
    AccessSettings, AdminAccess, AdminUser, Argon2Hasher, ClientInfo, CreateUser, Role, SecretBox,
    SignedIn,
};

/// Kata sandi sah yang dipakai semua akun uji.
pub(super) const PASSWORD: &str = "kata sandi awal yang kuat";

/// Waktu awal semua uji: 2026-12-20 12:00 UTC.
pub(super) fn t0() -> Timestamp {
    Timestamp::from_unix_timestamp(1_797_768_000).expect("waktu sah")
}

pub(super) struct Env {
    pub access: AdminAccess,
    pub clock: ManualClock,
    pub pool: PgPool,
    pub secrets: SecretBox,
}

pub(super) fn env(pool: PgPool) -> Env {
    let clock = ManualClock::at(t0());
    let secrets = SecretBox::from_key(&[9_u8; 32]);
    let access = AdminAccess::new(
        pool.clone(),
        Arc::new(clock.clone()),
        Argon2Hasher::with_params(64, 1, 1).unwrap(),
        secrets.clone(),
        AccessSettings::default(),
    );
    Env {
        access,
        clock,
        pool,
        secrets,
    }
}

pub(super) fn client() -> ClientInfo {
    client_at("203.0.113.9")
}

pub(super) fn client_at(ip: &str) -> ClientInfo {
    ClientInfo {
        ip: ip.parse::<IpAddr>().unwrap(),
        user_agent: "UjiAgen/1.0".to_owned(),
    }
}

impl Env {
    pub fn clock_now(&self) -> Timestamp {
        self.clock.now()
    }

    pub fn advance(&self, secs: i64) {
        self.clock.advance(time::Duration::seconds(secs));
    }

    /// Membuat Pemilik pertama lewat jalur CLI.
    pub async fn owner(&self, email: &str) -> AdminUser {
        self.access
            .create_owner(
                CreateUser {
                    email: email.to_owned(),
                    name: "Pemilik Uji".to_owned(),
                    role: Role::Owner,
                    password: PASSWORD.to_owned(),
                },
                true,
            )
            .await
            .unwrap()
    }

    /// Membuat akun biasa lewat use case dengan `actor` sebagai pelaku.
    pub async fn user(&self, actor: AdminUserId, email: &str, role: Role) -> AdminUser {
        self.access
            .create_user(
                actor,
                CreateUser {
                    email: email.to_owned(),
                    name: "Pengguna Uji".to_owned(),
                    role,
                    password: PASSWORD.to_owned(),
                },
            )
            .await
            .unwrap()
    }

    /// Membuat akun, menghapus penanda wajib ganti kata sandi, dan menyelesaikan login penuh
    /// pertama (pendaftaran 2FA). Mengembalikan akun dan Session-nya.
    pub async fn onboarded(&self, email: &str, role: Role) -> (AdminUser, SignedIn) {
        let owner = self.owner_if_missing().await;
        let user = if role == Role::Owner && email_is(&owner, email) {
            owner
        } else {
            self.user(owner.id(), email, role).await
        };
        sqlx::query!(
            "UPDATE admin_users SET must_change_password = false WHERE id = $1",
            user.id().as_uuid()
        )
        .execute(&self.pool)
        .await
        .unwrap();
        let signed_in = self.full_login(email).await;
        (user, signed_in)
    }

    async fn owner_if_missing(&self) -> AdminUser {
        let existing = sqlx::query!(
            "SELECT id FROM admin_users WHERE role = 'owner' AND active ORDER BY id LIMIT 1"
        )
        .fetch_optional(&self.pool)
        .await
        .unwrap();
        match existing {
            Some(row) => self
                .access
                .list_users(&shared_kernel::PageRequest::new(Some(100), None).unwrap())
                .await
                .unwrap()
                .items
                .into_iter()
                .find(|u| u.id().as_uuid() == row.id)
                .unwrap(),
            None => self.owner("pemilik@contoh.com").await,
        }
    }

    /// Kode TOTP sah untuk `user` pada langkah berikutnya (jam dimajukan 30 detik lebih dulu agar
    /// tidak pernah memakai ulang langkah yang sudah diterima).
    pub async fn next_code(&self, user: AdminUserId) -> String {
        self.advance(30);
        self.code_now(user).await
    }

    /// Kode TOTP untuk waktu sekarang tanpa memajukan jam.
    pub async fn code_now(&self, user: AdminUserId) -> String {
        let row = sqlx::query!(
            "SELECT totp_secret_sealed FROM admin_users WHERE id = $1",
            user.as_uuid()
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let secret = self
            .secrets
            .open(&row.totp_secret_sealed.unwrap(), user.as_uuid().as_bytes())
            .unwrap();
        let now = u64::try_from(self.clock.now().unix_timestamp()).unwrap();
        format!("{:06}", totp::totp_at(&secret, now))
    }

    /// Login dua langkah penuh dengan kata sandi standar; mendaftarkan 2FA bila belum.
    pub async fn full_login(&self, email: &str) -> SignedIn {
        let outcome = self.access.login(email, PASSWORD, &client()).await.unwrap();
        let id = self.id_of(email).await;
        if !outcome.totp_enrolled {
            self.access
                .enroll_totp(outcome.mfa_token.expose())
                .await
                .unwrap();
        }
        let code = self.next_code(id).await;
        self.access
            .verify_totp(outcome.mfa_token.expose(), &code, &client())
            .await
            .unwrap()
    }

    pub async fn id_of(&self, email: &str) -> AdminUserId {
        let row = sqlx::query!("SELECT id FROM admin_users WHERE email = $1", email)
            .fetch_one(&self.pool)
            .await
            .unwrap();
        AdminUserId::from_uuid(row.id)
    }

    pub async fn count(&self, table: &str) -> i64 {
        let sql = format!("SELECT count(*) FROM {table}");
        let row: (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .fetch_one(&self.pool)
            .await
            .unwrap();
        row.0
    }

    pub async fn events(&self, event_type: &str) -> Vec<serde_json::Value> {
        sqlx::query!(
            "SELECT payload FROM outbox_events WHERE event_type = $1 ORDER BY id",
            event_type
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.payload)
        .collect()
    }
}

fn email_is(user: &AdminUser, email: &str) -> bool {
    user.email() == email
}

/// Rahasia base32 hasil `enroll_totp` menjadi byte.
pub(super) fn decode_secret(base32: &str) -> Vec<u8> {
    BASE32_NOPAD.decode(base32.as_bytes()).unwrap()
}
