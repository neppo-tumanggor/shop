//! TC-089 dan TC-092: event dalam transaksi yang sama dan tanpa kebocoran sentinel.

use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

use shared_kernel::DomainError;
use sqlx::PgPool;

use super::support::{PASSWORD, client, env};
use crate::{CreateUser, Role};

#[sqlx::test(migrations = "../../migrations")]
async fn tc089_every_flow_writes_its_event_with_the_right_actor(pool: PgPool) {
    let env = env(pool);
    let (owner, session) = env.onboarded("pemilik@contoh.com", Role::Owner).await;
    let staff = env.user(owner.id(), "staf@contoh.com", Role::Staff).await;
    let ctx = env
        .access
        .authenticate(session.session_token.expose())
        .await
        .unwrap();
    env.access.reset_totp(owner.id(), staff.id()).await.unwrap();
    env.access.logout(&ctx).await.unwrap();
    env.access
        .login("hantu@contoh.com", PASSWORD, &client())
        .await
        .unwrap_err();

    let rows =
        sqlx::query!("SELECT event_type, actor_kind, event_version FROM outbox_events ORDER BY id")
            .fetch_all(&env.pool)
            .await
            .unwrap();
    let mut seen: Vec<_> = rows.iter().map(|r| r.event_type.as_str()).collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(
        seen,
        [
            "AdminDibuat",
            "AdminGagalMasuk",
            "AdminKeluar",
            "AdminMasuk",
            "AdminTotpDiubah"
        ]
    );
    assert!(rows.iter().all(|r| r.event_version == 1));
    let failed = rows
        .iter()
        .find(|r| r.event_type == "AdminGagalMasuk")
        .unwrap();
    assert_eq!(failed.actor_kind, "system");
    let enrolled = env.events("AdminTotpDiubah").await;
    let actions: Vec<_> = enrolled
        .iter()
        .map(|p| p["action"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(actions, ["enrolled", "reset"]);
}

// TC-089: kegagalan menulis event membatalkan login (tidak boleh berhasil tanpa catatan).
#[sqlx::test(migrations = "../../migrations")]
async fn tc089_a_failed_event_write_rolls_the_login_back(pool: PgPool) {
    let env = env(pool);
    let (user, _) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let outcome = env
        .access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    let sessions_before = env.count("admin_sessions").await;
    sqlx::query!("ALTER TABLE outbox_events RENAME TO outbox_events_rusak")
        .execute(&env.pool)
        .await
        .unwrap();
    let code = env.next_code(user.id()).await;
    let error = env
        .access
        .verify_totp(outcome.mfa_token.expose(), &code, &client())
        .await
        .unwrap_err();
    assert_eq!(error.code(), "INTERNAL_ERROR");
    assert_eq!(
        env.count("admin_sessions").await,
        sessions_before,
        "Session ikut dibatalkan"
    );
    assert_eq!(
        env.count("admin_challenges").await,
        1,
        "Challenge tidak habis"
    );
    let step = sqlx::query!(
        "SELECT totp_last_step FROM admin_users WHERE id = $1",
        user.id().as_uuid()
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert!(step.totp_last_step.is_some());
    // Langkah TOTP ikut dibatalkan sehingga kode yang sama masih bisa dipakai setelah pulih.
    sqlx::query!("ALTER TABLE outbox_events_rusak RENAME TO outbox_events")
        .execute(&env.pool)
        .await
        .unwrap();
    env.access
        .verify_totp(outcome.mfa_token.expose(), &code, &client())
        .await
        .unwrap();
}

#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl Write for LogBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl LogBuffer {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap_or_else(PoisonError::into_inner)).into_owned()
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuffer {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

// TC-092 (P14): sentinel di kata sandi, kode, token, dan rahasia tidak bocor ke log, event,
// pesan error, atau keluaran Debug.
#[sqlx::test(migrations = "../../migrations")]
async fn tc092_sentinels_never_leak(pool: PgPool) {
    let logs = LogBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(logs.clone())
        .with_max_level(tracing::Level::TRACE)
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let env = env(pool);
    let password_sentinel = "SENTINEL-kata-sandi-8f3a91c2";
    let new_password_sentinel = "SENTINEL-kata-sandi-baru-77d0e4b1";
    let wrong_password_sentinel = "SENTINEL-kata-sandi-salah-1b6c55aa";
    let code_sentinel = "917346";

    let owner = env
        .access
        .create_owner(
            CreateUser {
                email: "pemilik@contoh.com".into(),
                name: "Pemilik".into(),
                role: Role::Owner,
                password: password_sentinel.into(),
            },
            true,
        )
        .await
        .unwrap();
    let mut surfaces = vec![format!("{owner:?}")];
    let mut secrets: Vec<String> = Vec::new();

    let bad = env
        .access
        .login("pemilik@contoh.com", wrong_password_sentinel, &client())
        .await
        .unwrap_err();
    surfaces.push(format!("{bad:?} {bad}"));
    let outcome = env
        .access
        .login("pemilik@contoh.com", password_sentinel, &client())
        .await
        .unwrap();
    secrets.push(outcome.mfa_token.expose().to_owned());
    surfaces.push(format!("{outcome:?}"));
    let enrollment = env
        .access
        .enroll_totp(outcome.mfa_token.expose())
        .await
        .unwrap();
    secrets.push(enrollment.secret.clone());
    surfaces.push(format!("{enrollment:?}"));
    let wrong_code = env
        .access
        .verify_totp(outcome.mfa_token.expose(), code_sentinel, &client())
        .await
        .unwrap_err();
    surfaces.push(format!("{wrong_code:?} {wrong_code}"));
    let code = env.next_code(owner.id()).await;
    secrets.push(code.clone());
    let signed = env
        .access
        .verify_totp(outcome.mfa_token.expose(), &code, &client())
        .await
        .unwrap();
    secrets.push(signed.session_token.expose().to_owned());
    secrets.push(signed.csrf_token.expose().to_owned());
    surfaces.push(format!("{signed:?}"));
    let ctx = env
        .access
        .authenticate(signed.session_token.expose())
        .await
        .unwrap();
    surfaces.push(format!("{ctx:?}"));
    let me = env.access.me(&ctx).await.unwrap();
    secrets.push(me.csrf_token.expose().to_owned());
    surfaces.push(format!("{me:?}"));
    let weak = env
        .access
        .change_password(&ctx, password_sentinel, "SENT-pdk")
        .await
        .unwrap_err();
    surfaces.push(format!("{weak:?} {weak}"));
    env.access
        .change_password(&ctx, password_sentinel, new_password_sentinel)
        .await
        .unwrap();

    let hash = sqlx::query!("SELECT password_hash FROM admin_users")
        .fetch_one(&env.pool)
        .await
        .unwrap()
        .password_hash;
    secrets.push(hash);
    secrets.extend([
        password_sentinel.to_owned(),
        new_password_sentinel.to_owned(),
        wrong_password_sentinel.to_owned(),
        code_sentinel.to_owned(),
        "SENT-pdk".to_owned(),
    ]);

    let events: Vec<String> = sqlx::query!("SELECT payload FROM outbox_events")
        .fetch_all(&env.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.payload.to_string())
        .collect();
    assert_ne!(events.len(), 0);
    let log_text = logs.text();
    for secret in &secrets {
        for event in &events {
            assert!(!event.contains(secret.as_str()), "event memuat sentinel");
        }
        for surface in &surfaces {
            assert!(
                !surface.contains(secret.as_str()),
                "keluaran Debug/Display memuat sentinel: {surface}"
            );
        }
        assert!(!log_text.contains(secret.as_str()), "log memuat sentinel");
    }
}
