//! TC-016: penguncian akun dan batas IP.

use shared_kernel::DomainError;
use sqlx::PgPool;

use super::support::{PASSWORD, client, client_at, env};
use crate::{AccessError, Role};

fn retry_after(error: &AccessError) -> u32 {
    match error {
        AccessError::TooManyAttempts { retry_after_secs } => *retry_after_secs,
        other => panic!("bukan 429: {other:?}"),
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc016_ten_failures_lock_the_account_for_fifteen_minutes(pool: PgPool) {
    let env = env(pool);
    env.onboarded("staf@contoh.com", Role::Staff).await;
    // Pakai IP berbeda agar batas IP tidak ikut bekerja.
    for n in 0..10 {
        let ip = format!("198.51.100.{}", n + 1);
        let error = env
            .access
            .login("staf@contoh.com", "kata sandi salah semua", &client_at(&ip))
            .await
            .unwrap_err();
        assert_eq!(error.code(), "AUTH_INVALID_CREDENTIALS", "percobaan {n}");
    }
    // Terkunci: kata sandi yang benar pun ditolak dengan 429 tanpa memeriksa kata sandi.
    let locked = env
        .access
        .login("staf@contoh.com", PASSWORD, &client_at("198.51.100.99"))
        .await
        .unwrap_err();
    assert_eq!(retry_after(&locked), 15 * 60);
    env.advance(14 * 60 + 59);
    let still = env
        .access
        .login("staf@contoh.com", PASSWORD, &client_at("198.51.100.98"))
        .await
        .unwrap_err();
    assert_eq!(retry_after(&still), 1);
    // Akun yang tidak ada diperlakukan sama (tidak membedakan).
    for _ in 0..10 {
        env.access
            .login(
                "hantu@contoh.com",
                "kata sandi salah semua",
                &client_at("198.51.100.50"),
            )
            .await
            .unwrap_err();
        env.advance(1);
    }
    // Catatan lock-out dicatat sebagai event `locked`.
    let reasons: Vec<_> = env
        .events("AdminGagalMasuk")
        .await
        .iter()
        .map(|p| p["reason"].as_str().unwrap().to_owned())
        .collect();
    assert!(reasons.iter().any(|r| r == "locked"));

    // Berakhir otomatis.
    env.advance(2 * 60);
    env.access
        .login("staf@contoh.com", PASSWORD, &client_at("198.51.100.97"))
        .await
        .unwrap();
}

#[sqlx::test(migrations = "../../migrations")]
async fn lock_never_extends_while_locked_so_an_owner_cannot_be_locked_out_forever(pool: PgPool) {
    let env = env(pool);
    env.onboarded("staf@contoh.com", Role::Staff).await;
    for n in 0..10 {
        let ip = format!("198.51.100.{}", n + 1);
        env.access
            .login("staf@contoh.com", "salah salah salah", &client_at(&ip))
            .await
            .unwrap_err();
    }
    for step in 0..30 {
        let ip = format!("198.51.101.{}", step + 1);
        env.advance(30);
        let _ = env
            .access
            .login("staf@contoh.com", "salah salah salah", &client_at(&ip))
            .await;
    }
    // 15 menit sejak kunci pertama sudah lewat (30 x 30 detik = 15 menit).
    env.access
        .login("staf@contoh.com", PASSWORD, &client_at("198.51.102.1"))
        .await
        .unwrap();
}

#[sqlx::test(migrations = "../../migrations")]
async fn totp_failures_count_and_only_a_full_login_resets_the_count(pool: PgPool) {
    let env = env(pool);
    let (user, _) = env.onboarded("staf@contoh.com", Role::Staff).await;
    for round in 0..2 {
        let outcome = env
            .access
            .login(
                "staf@contoh.com",
                PASSWORD,
                &client_at(&format!("198.51.100.{}", round + 1)),
            )
            .await
            .unwrap();
        for _ in 0..4 {
            let _ = env
                .access
                .verify_totp(outcome.mfa_token.expose(), "000000", &client())
                .await;
        }
    }
    let key = crate::domain::throttle::account_key("staf@contoh.com");
    let failures = sqlx::query!(
        "SELECT failures FROM admin_login_throttle WHERE key_hash = $1",
        &key[..]
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert_eq!(
        failures.failures, 8,
        "kata sandi benar saja tidak mereset hitungan"
    );
    let outcome = env
        .access
        .login("staf@contoh.com", PASSWORD, &client_at("198.51.100.30"))
        .await
        .unwrap();
    let code = env.next_code(user.id()).await;
    env.access
        .verify_totp(outcome.mfa_token.expose(), &code, &client())
        .await
        .unwrap();
    let key = crate::domain::throttle::account_key("staf@contoh.com");
    let failures = sqlx::query!(
        "SELECT failures FROM admin_login_throttle WHERE key_hash = $1",
        &key[..]
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert_eq!(failures.failures, 0);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc016_ip_is_limited_to_twenty_attempts_per_ten_minutes(pool: PgPool) {
    let env = env(pool);
    // Email berbeda tiap kali agar kunci akun tidak ikut menolak.
    for n in 0..20 {
        let error = env
            .access
            .login(&format!("a{n}@contoh.com"), PASSWORD, &client())
            .await
            .unwrap_err();
        assert_eq!(error.code(), "AUTH_INVALID_CREDENTIALS", "percobaan {n}");
    }
    let blocked = env
        .access
        .login("a99@contoh.com", PASSWORD, &client())
        .await
        .unwrap_err();
    assert_eq!(blocked.code(), "AUTH_TOO_MANY_ATTEMPTS");
    assert_eq!(retry_after(&blocked), 10 * 60);
    // IP lain tidak terpengaruh.
    let other = env
        .access
        .login("a1@contoh.com", PASSWORD, &client_at("192.0.2.77"))
        .await
        .unwrap_err();
    assert_eq!(other.code(), "AUTH_INVALID_CREDENTIALS");
    // Banjir kegagalan tidak membanjiri event: hanya 20 yang tercatat dari IP pertama.
    let before = env.events("AdminGagalMasuk").await.len();
    for n in 0..5 {
        env.access
            .login(&format!("b{n}@contoh.com"), PASSWORD, &client())
            .await
            .unwrap_err();
    }
    assert_eq!(
        env.events("AdminGagalMasuk").await.len(),
        before,
        "ditolak IP tanpa event"
    );
    // Jendela baru setelah 10 menit.
    env.advance(10 * 60);
    let again = env
        .access
        .login("a1@contoh.com", PASSWORD, &client())
        .await
        .unwrap_err();
    assert_eq!(again.code(), "AUTH_INVALID_CREDENTIALS");
}

#[sqlx::test(migrations = "../../migrations")]
async fn throttle_keys_hide_the_email_and_ip(pool: PgPool) {
    let env = env(pool);
    env.access
        .login("rahasia@contoh.com", PASSWORD, &client())
        .await
        .unwrap_err();
    let rows = sqlx::query!("SELECT key_hash FROM admin_login_throttle")
        .fetch_all(&env.pool)
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row.key_hash.len(), 33);
        assert!(matches!(row.key_hash[0], b'a' | b'i'));
        assert!(!String::from_utf8_lossy(&row.key_hash).contains("rahasia"));
    }
}
