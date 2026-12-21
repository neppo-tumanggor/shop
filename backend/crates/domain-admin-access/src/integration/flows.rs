//! TC-014, TC-080, TC-081, TC-082, TC-083, TC-087, TC-088: login dua langkah, 2FA, Session.

use shared_kernel::DomainError;
use sqlx::PgPool;

use super::support::{PASSWORD, client, decode_secret, env};
use crate::domain::totp;
use crate::{AccessError, Role, SecretToken};

#[sqlx::test(migrations = "../../migrations")]
async fn full_login_enrolls_totp_then_issues_a_session(pool: PgPool) {
    let env = env(pool);
    let owner = env.owner("pemilik@contoh.com").await;
    assert!(owner.must_change_password());

    let outcome = env
        .access
        .login("  PEMILIK@contoh.com ", PASSWORD, &client())
        .await
        .unwrap();
    assert!(!outcome.totp_enrolled && outcome.must_change_password);
    assert_eq!(
        env.count("admin_sessions").await,
        0,
        "langkah pertama tanpa Session"
    );

    // TC-081: rahasia dibuat, tersimpan terenkripsi, dikembalikan sekali.
    let enrollment = env
        .access
        .enroll_totp(outcome.mfa_token.expose())
        .await
        .unwrap();
    assert!(
        enrollment
            .otpauth_uri
            .starts_with("otpauth://totp/Toko%20Online:pemilik%40contoh.com")
    );
    let secret = decode_secret(&enrollment.secret);
    assert_eq!(secret.len(), 20);
    let stored = sqlx::query!(
        "SELECT totp_secret_sealed, totp_state FROM admin_users WHERE id = $1",
        owner.id().as_uuid()
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    let sealed = stored.totp_secret_sealed.unwrap();
    assert_eq!(stored.totp_state, "pending");
    assert!(!sealed.windows(secret.len()).any(|w| w == secret.as_slice()));
    assert_eq!(
        env.secrets
            .open(&sealed, owner.id().as_uuid().as_bytes())
            .unwrap(),
        secret
    );
    // AAD mengikat akun: dipindah ke akun lain tidak bisa dibuka.
    assert!(
        env.secrets
            .open(
                &sealed,
                shared_kernel::AdminUserId::new().as_uuid().as_bytes()
            )
            .is_err()
    );

    // Kode benar mengonfirmasi 2FA dan menghasilkan Session.
    env.advance(30);
    let now = u64::try_from(env.clock_now().unix_timestamp()).unwrap();
    let code = format!("{:06}", totp::totp_at(&secret, now));
    let signed = env
        .access
        .verify_totp(outcome.mfa_token.expose(), &code, &client())
        .await
        .unwrap();
    assert_eq!(signed.principal.id, owner.id());
    assert_eq!(signed.principal.role, Role::Owner);
    assert_eq!(env.count("admin_sessions").await, 1);
    assert_eq!(
        env.count("admin_challenges").await,
        0,
        "Challenge habis dipakai"
    );
    let state = sqlx::query!(
        "SELECT totp_state FROM admin_users WHERE id = $1",
        owner.id().as_uuid()
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert_eq!(state.totp_state, "active");

    // Hanya hash yang tersimpan (Requirement 5.1, 6.1).
    let row = sqlx::query!(
        "SELECT token_hash, csrf_token_hash, ip_masked, user_agent FROM admin_sessions"
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert_eq!(row.token_hash, signed.session_token.hash().to_vec());
    assert_eq!(row.csrf_token_hash, signed.csrf_token.hash().to_vec());
    assert_ne!(signed.session_token.expose(), signed.csrf_token.expose());
    assert_eq!(row.ip_masked, "203.0.113.0");
    assert_eq!(row.user_agent, "UjiAgen/1.0");
}

#[sqlx::test(migrations = "../../migrations")]
async fn a_second_login_on_an_enrolled_account_needs_a_fresh_code(pool: PgPool) {
    let env = env(pool);
    let (user, first) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let outcome = env
        .access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    assert!(outcome.totp_enrolled);
    // Enroll ulang pada akun aktif ditolak dan tidak menimpa rahasia.
    let error = env
        .access
        .enroll_totp(outcome.mfa_token.expose())
        .await
        .unwrap_err();
    assert_eq!(error.code(), "AUTH_INVALID_CODE");
    let code = env.next_code(user.id()).await;
    let second = env
        .access
        .verify_totp(outcome.mfa_token.expose(), &code, &client())
        .await
        .unwrap();
    // Token Session selalu baru (Requirement 5.6).
    assert_ne!(first.session_token.expose(), second.session_token.expose());
    assert_eq!(env.count("admin_sessions").await, 2);
}

// TC-014: tanpa kode atau dengan kode salah tidak pernah ada Session, termasuk untuk Pemilik.
#[sqlx::test(migrations = "../../migrations")]
async fn tc014_wrong_or_missing_code_never_creates_a_session(pool: PgPool) {
    let env = env(pool);
    let owner = env.owner("pemilik@contoh.com").await;
    let outcome = env
        .access
        .login("pemilik@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    env.access
        .enroll_totp(outcome.mfa_token.expose())
        .await
        .unwrap();
    let mfa = outcome.mfa_token.expose();
    for bad in ["", "000000", "12345", "abcdef", "1234567", " "] {
        let error = env.access.verify_totp(mfa, bad, &client()).await;
        assert!(matches!(error, Err(AccessError::InvalidCode)), "{bad:?}");
    }
    // Token Challenge salah/ngawur.
    let garbage = env
        .access
        .verify_totp("bukan-token", "123456", &client())
        .await;
    assert!(matches!(garbage, Err(AccessError::InvalidCode)));
    assert_eq!(env.count("admin_sessions").await, 0);
    // Lima percobaan gagal menghabiskan Challenge: kode yang benar pun ditolak sesudahnya.
    let code = env.next_code(owner.id()).await;
    let spent = env.access.verify_totp(mfa, &code, &client()).await;
    assert!(matches!(spent, Err(AccessError::InvalidCode)));
    assert_eq!(env.count("admin_sessions").await, 0);
    let attempts = sqlx::query!("SELECT attempts FROM admin_challenges")
        .fetch_one(&env.pool)
        .await
        .unwrap();
    assert_eq!(attempts.attempts, 5);
}

#[sqlx::test(migrations = "../../migrations")]
async fn challenges_expire_after_five_minutes_and_are_single_use(pool: PgPool) {
    let env = env(pool);
    let (user, _) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let outcome = env
        .access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    env.advance(5 * 60);
    let code = env.code_now(user.id()).await;
    let expired = env
        .access
        .verify_totp(outcome.mfa_token.expose(), &code, &client())
        .await;
    assert!(matches!(expired, Err(AccessError::InvalidCode)));
    // Sekali pakai: setelah berhasil, token yang sama tidak bisa dipakai lagi.
    let fresh = env
        .access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    let code = env.next_code(user.id()).await;
    env.access
        .verify_totp(fresh.mfa_token.expose(), &code, &client())
        .await
        .unwrap();
    let code = env.next_code(user.id()).await;
    let again = env
        .access
        .verify_totp(fresh.mfa_token.expose(), &code, &client())
        .await;
    assert!(matches!(again, Err(AccessError::InvalidCode)));
}

// TC-080: kode dari langkah yang sama atau lebih lama ditolak, juga pada permintaan serentak.
#[sqlx::test(migrations = "../../migrations")]
async fn tc080_a_code_cannot_be_reused_even_concurrently(pool: PgPool) {
    let env = env(pool);
    let (user, _) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let first = env
        .access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    let second = env
        .access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    let code = env.next_code(user.id()).await;
    let who = client();
    let (a, b) = tokio::join!(
        env.access
            .verify_totp(first.mfa_token.expose(), &code, &who),
        env.access
            .verify_totp(second.mfa_token.expose(), &code, &who),
    );
    assert_eq!(
        usize::from(a.is_ok()) + usize::from(b.is_ok()),
        1,
        "tepat satu yang lolos"
    );
    // Kode yang sama sesudahnya juga ditolak.
    let third = env
        .access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    let replay = env
        .access
        .verify_totp(third.mfa_token.expose(), &code, &client())
        .await;
    assert!(matches!(replay, Err(AccessError::InvalidCode)));
}

// TC-083 (sisi respons): tiga kegagalan kredensial menghasilkan error yang sama persis.
#[sqlx::test(migrations = "../../migrations")]
async fn tc083_unknown_wrong_and_inactive_accounts_fail_identically(pool: PgPool) {
    let env = env(pool);
    let (user, _) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let owner = env.id_of("pemilik@contoh.com").await;
    let inactive = env.user(owner, "mati@contoh.com", Role::Staff).await;
    env.access
        .deactivate_user(owner, inactive.id())
        .await
        .unwrap();
    let _ = user;
    let attempts = [
        ("tidak-ada@contoh.com", PASSWORD),
        ("staf@contoh.com", "kata sandi yang salah sekali"),
        ("mati@contoh.com", PASSWORD),
    ];
    let mut codes = Vec::new();
    for (email, password) in attempts {
        let error = env
            .access
            .login(email, password, &client())
            .await
            .unwrap_err();
        codes.push((error.code(), error.kind(), error.to_string()));
    }
    assert!(codes.windows(2).all(|pair| pair[0] == pair[1]), "{codes:?}");
    assert_eq!(codes[0].0, "AUTH_INVALID_CREDENTIALS");
    // Semuanya tercatat dengan alasan masing-masing, email tersamar.
    let reasons: Vec<String> = env
        .events("AdminGagalMasuk")
        .await
        .iter()
        .map(|p| p["reason"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(reasons, ["unknown_account", "bad_password", "inactive"]);
    assert!(
        env.events("AdminGagalMasuk")
            .await
            .iter()
            .all(|p| p["email_masked"].as_str().unwrap().contains("***@"))
    );
}

// TC-082: Session, kedaluwarsa idle dan mutlak, sentuh tiap 60 detik, batas lima, logout.
#[sqlx::test(migrations = "../../migrations")]
async fn tc082_session_expiry_touch_limit_and_logout(pool: PgPool) {
    let env = env(pool);
    let (user, signed) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let token = signed.session_token.expose().to_owned();

    let ctx = env.access.authenticate(&token).await.unwrap();
    assert_eq!(ctx.principal.id, user.id());
    assert!(!ctx.should_touch);
    assert!(ctx.csrf_matches(signed.csrf_token.expose()));
    assert!(!ctx.csrf_matches("salah"));

    // Sentuh tiap 60 detik.
    env.advance(59);
    assert!(!env.access.authenticate(&token).await.unwrap().should_touch);
    env.advance(1);
    let ctx = env.access.authenticate(&token).await.unwrap();
    assert!(ctx.should_touch);
    env.access.touch_session(ctx.session_id).await.unwrap();
    assert!(!env.access.authenticate(&token).await.unwrap().should_touch);

    // Idle 8 jam.
    env.advance(8 * 3600 - 1);
    assert!(env.access.authenticate(&token).await.is_ok());
    env.advance(1);
    assert!(matches!(
        env.access.authenticate(&token).await,
        Err(AccessError::Unauthenticated)
    ));

    // Batas mutlak 24 jam walau terus aktif.
    let again = env.full_login("staf@contoh.com").await;
    let token = again.session_token.expose().to_owned();
    for _ in 0..3 {
        env.advance(7 * 3600);
        let ctx = env.access.authenticate(&token).await.unwrap();
        env.access.touch_session(ctx.session_id).await.unwrap();
    }
    env.advance(7 * 3600);
    assert!(matches!(
        env.access.authenticate(&token).await,
        Err(AccessError::Unauthenticated)
    ));

    // Token ngawur atau tidak dikenal.
    for bad in ["", "abc", &"a".repeat(43)] {
        assert!(matches!(
            env.access.authenticate(bad).await,
            Err(AccessError::Unauthenticated)
        ));
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc082_at_most_five_sessions_and_the_idlest_is_revoked(pool: PgPool) {
    let env = env(pool);
    let (_, first) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let mut tokens = vec![first.session_token];
    for _ in 0..5 {
        env.advance(120);
        tokens.push(env.full_login("staf@contoh.com").await.session_token);
    }
    assert_eq!(env.count("admin_sessions").await, 5);
    assert!(matches!(
        env.access.authenticate(tokens[0].expose()).await,
        Err(AccessError::Unauthenticated)
    ));
    for token in &tokens[1..] {
        assert!(env.access.authenticate(token.expose()).await.is_ok());
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn logout_removes_the_session_and_writes_an_event(pool: PgPool) {
    let env = env(pool);
    let (user, signed) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let ctx = env
        .access
        .authenticate(signed.session_token.expose())
        .await
        .unwrap();
    env.access.logout(&ctx).await.unwrap();
    assert!(matches!(
        env.access.authenticate(signed.session_token.expose()).await,
        Err(AccessError::Unauthenticated)
    ));
    let events = env.events("AdminKeluar").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["admin_id"], user.id().to_string());
}

// `GET /admin/me` memutar CSRF_Token (Keputusan terbuka 5).
#[sqlx::test(migrations = "../../migrations")]
async fn me_rotates_the_csrf_token_and_lists_permissions(pool: PgPool) {
    let env = env(pool);
    let (_, signed) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let ctx = env
        .access
        .authenticate(signed.session_token.expose())
        .await
        .unwrap();
    let me = env.access.me(&ctx).await.unwrap();
    assert_eq!(me.permissions, crate::permissions_of(Role::Staff));
    assert_ne!(me.csrf_token.expose(), signed.csrf_token.expose());
    let ctx = env
        .access
        .authenticate(signed.session_token.expose())
        .await
        .unwrap();
    assert!(ctx.csrf_matches(me.csrf_token.expose()));
    assert!(!ctx.csrf_matches(signed.csrf_token.expose()));
}

// TC-087: pencabutan Session pada nonaktif, ganti peran, reset 2FA, ganti kata sandi.
#[sqlx::test(migrations = "../../migrations")]
async fn tc087_changes_revoke_sessions(pool: PgPool) {
    let env = env(pool);
    let (owner, owner_session) = env.onboarded("pemilik@contoh.com", Role::Owner).await;
    let (staff, session) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let alive = |token: &SecretToken| {
        let access = env.access.clone();
        let raw = token.expose().to_owned();
        async move { access.authenticate(&raw).await.is_ok() }
    };

    // Ganti peran.
    assert!(alive(&session.session_token).await);
    env.access
        .update_user(
            owner.id(),
            staff.id(),
            crate::Change {
                role: Some(Role::Admin),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(!alive(&session.session_token).await);

    // Reset 2FA: login berikutnya wajib mendaftar ulang.
    let session = env.full_login("staf@contoh.com").await;
    assert!(alive(&session.session_token).await);
    env.access.reset_totp(owner.id(), staff.id()).await.unwrap();
    assert!(!alive(&session.session_token).await);
    let outcome = env
        .access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    assert!(!outcome.totp_enrolled);

    // Nonaktifkan.
    let session = env.full_login("staf@contoh.com").await;
    env.access
        .deactivate_user(owner.id(), staff.id())
        .await
        .unwrap();
    assert!(!alive(&session.session_token).await);
    let error = env
        .access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap_err();
    assert_eq!(error.code(), "AUTH_INVALID_CREDENTIALS");
    assert!(
        alive(&owner_session.session_token).await,
        "sesi akun lain tidak terpengaruh"
    );
}

// TC-088: wajib ganti kata sandi, kata sandi baru ≠ lama, kata sandi lama salah dihitung Throttle.
#[sqlx::test(migrations = "../../migrations")]
async fn tc088_change_password_flow(pool: PgPool) {
    let env = env(pool);
    let (user, other) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let third = env.full_login("staf@contoh.com").await;
    let ctx = env
        .access
        .authenticate(third.session_token.expose())
        .await
        .unwrap();

    let same = env
        .access
        .change_password(&ctx, PASSWORD, PASSWORD)
        .await
        .unwrap_err();
    assert!(
        matches!(same, AccessError::PasswordWeak(ref rules) if rules.contains(&crate::domain::password::PasswordRule::SameAsCurrent))
    );
    let weak = env
        .access
        .change_password(&ctx, PASSWORD, "pendek")
        .await
        .unwrap_err();
    assert_eq!(weak.code(), "PASSWORD_WEAK");
    let wrong = env
        .access
        .change_password(&ctx, "bukan kata sandi saya", "kata sandi baru yang kuat")
        .await
        .unwrap_err();
    assert_eq!(wrong.code(), "AUTH_INVALID_CREDENTIALS");
    let key = crate::domain::throttle::account_key("staf@contoh.com");
    let failures = sqlx::query!(
        "SELECT failures FROM admin_login_throttle WHERE key_hash = $1",
        &key[..]
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert_eq!(failures.failures, 1, "kata sandi lama yang salah dihitung");

    env.access
        .change_password(&ctx, PASSWORD, "kata sandi baru yang kuat")
        .await
        .unwrap();
    // Session lain dicabut, yang dipakai tetap hidup.
    assert!(
        env.access
            .authenticate(third.session_token.expose())
            .await
            .is_ok()
    );
    assert!(
        env.access
            .authenticate(other.session_token.expose())
            .await
            .is_err()
    );
    let after = sqlx::query!(
        "SELECT must_change_password FROM admin_users WHERE id = $1",
        user.id().as_uuid()
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert!(!after.must_change_password);
    // Kata sandi lama tidak berlaku lagi; yang baru berlaku.
    assert!(
        env.access
            .login("staf@contoh.com", PASSWORD, &client())
            .await
            .is_err()
    );
    assert!(
        env.access
            .login("staf@contoh.com", "kata sandi baru yang kuat", &client())
            .await
            .is_ok()
    );
    let events = env.events("AdminKataSandiDiubah").await;
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["by"], "self");
}

#[sqlx::test(migrations = "../../migrations")]
async fn weak_hashes_are_upgraded_on_a_successful_login(pool: PgPool) {
    let env = env(pool);
    let (user, _) = env.onboarded("staf@contoh.com", Role::Staff).await;
    // Hash lama dengan parameter lebih lemah daripada hasher saat ini.
    let weak = crate::Argon2Hasher::with_params(16, 1, 1)
        .unwrap()
        .hash(PASSWORD)
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE admin_users SET password_hash = $2 WHERE id = $1",
        user.id().as_uuid(),
        weak.as_phc()
    )
    .execute(&env.pool)
    .await
    .unwrap();
    env.access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    let row = sqlx::query!(
        "SELECT password_hash FROM admin_users WHERE id = $1",
        user.id().as_uuid()
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert!(
        row.password_hash.contains("m=64,t=1,p=1"),
        "{}",
        row.password_hash
    );
    env.access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
}
