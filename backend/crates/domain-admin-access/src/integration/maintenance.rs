//! TC-090: pembersihan per kelompok.

use shared_kernel::DomainError;
use sqlx::PgPool;

use super::support::{PASSWORD, client, env};
use crate::Role;

#[sqlx::test(migrations = "../../migrations")]
async fn tc090_purge_deletes_only_expired_rows_in_batches(pool: PgPool) {
    let env = env(pool);
    let (user, live) = env.onboarded("staf@contoh.com", Role::Staff).await;
    let pending = env
        .access
        .login("staf@contoh.com", PASSWORD, &client())
        .await
        .unwrap();
    let now = env.clock_now();

    // 2.300 Session kedaluwarsa (mutlak), 5 yang idle terlalu lama, dan 2.300 Challenge basi.
    sqlx::query!(
        "INSERT INTO admin_sessions (id, admin_user_id, token_hash, csrf_token_hash, ip_masked, user_agent,
                                     last_seen_at, expires_at, created_at, updated_at)
         SELECT gen_random_uuid(), $1, sha256(g::text::bytea), sha256(('c' || g)::bytea), '1.2.3.0', 'UA',
                $2, $2, $2, $2
           FROM generate_series(1, 2300) g",
        user.id().as_uuid(),
        now - time::Duration::hours(1)
    )
    .execute(&env.pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO admin_sessions (id, admin_user_id, token_hash, csrf_token_hash, ip_masked, user_agent,
                                     last_seen_at, expires_at, created_at, updated_at)
         SELECT gen_random_uuid(), $1, sha256(('i' || g)::bytea), sha256(('j' || g)::bytea), '1.2.3.0', 'UA',
                $2, $3, $2, $2
           FROM generate_series(1, 5) g",
        user.id().as_uuid(),
        now - time::Duration::hours(9),
        now + time::Duration::hours(10)
    )
    .execute(&env.pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO admin_challenges (id, admin_user_id, token_hash, expires_at, created_at, updated_at)
         SELECT gen_random_uuid(), $1, sha256(('x' || g)::bytea), $2, $2, $2 FROM generate_series(1, 2300) g",
        user.id().as_uuid(),
        now - time::Duration::minutes(1)
    )
    .execute(&env.pool)
    .await
    .unwrap();
    // Throttle: satu basi, satu baru, satu masih terkunci.
    sqlx::query!(
        "INSERT INTO admin_login_throttle (key_hash, failures, window_start, locked_until, updated_at) VALUES
            (sha256('basi'::bytea) || '\\x00', 3, $1, NULL, $1),
            (sha256('baru'::bytea) || '\\x00', 3, $2, NULL, $2),
            (sha256('kunci'::bytea) || '\\x00', 10, $1, $3, $1)",
        now - time::Duration::days(2),
        now,
        now + time::Duration::minutes(5),
    )
    .execute(&env.pool)
    .await
    .unwrap();
    let throttle_before = env.count("admin_login_throttle").await;

    let report = env.access.purge_expired().await.unwrap();
    assert_eq!(
        (report.sessions, report.challenges, report.throttle),
        (2305, 2300, 1)
    );
    assert_eq!(
        env.count("admin_sessions").await,
        1,
        "hanya Session sah yang tersisa"
    );
    assert_eq!(
        env.count("admin_challenges").await,
        1,
        "Challenge sah tersisa"
    );
    assert_eq!(env.count("admin_login_throttle").await, throttle_before - 1);
    assert!(
        env.access
            .authenticate(live.session_token.expose())
            .await
            .is_ok()
    );
    let again = env.access.purge_expired().await.unwrap();
    assert_eq!(
        (again.sessions, again.challenges, again.throttle),
        (0, 0, 0)
    );
    let _ = pending;
}

#[sqlx::test(migrations = "../../migrations")]
async fn migration_enforces_its_check_constraints(pool: PgPool) {
    let env = env(pool);
    let owner = env.owner("pemilik@contoh.com").await;
    let bad_updates = [
        "UPDATE admin_users SET email = 'HURUF@BESAR.com'",
        "UPDATE admin_users SET role = 'superuser'",
        "UPDATE admin_users SET totp_state = 'active'",
        "UPDATE admin_users SET totp_state = 'none', totp_secret_sealed = '\\x01'",
        "UPDATE admin_users SET totp_state = 'bebas'",
    ];
    for sql in bad_updates {
        assert!(sqlx::query(sql).execute(&env.pool).await.is_err(), "{sql}");
    }
    let dup = sqlx::query(
        "INSERT INTO admin_users (id, email, name, role, password_hash, created_at, updated_at)
         VALUES (gen_random_uuid(), 'pemilik@contoh.com', 'X', 'staff', 'h', now(), now())",
    )
    .execute(&env.pool)
    .await;
    assert!(dup.is_err(), "email unik");
    let _ = owner;
    let error = crate::AccessError::from(sqlx::Error::RowNotFound);
    assert_eq!(error.code(), "INTERNAL_ERROR");
}
