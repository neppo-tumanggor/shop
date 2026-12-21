//! TC-086: manajemen pengguna dan invarian Pemilik terakhir.

use shared_kernel::{DomainError, PageRequest};
use sqlx::PgPool;

use super::support::{PASSWORD, env};
use crate::{AccessError, Change, CreateUser, Role};

fn new_user(email: &str, role: Role, password: &str) -> CreateUser {
    CreateUser {
        email: email.to_owned(),
        name: "Nama Baru".to_owned(),
        role,
        password: password.to_owned(),
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn create_validates_and_emails_are_unique_case_insensitively(pool: PgPool) {
    let env = env(pool);
    let owner = env.owner("pemilik@contoh.com").await;
    let created = env
        .access
        .create_user(
            owner.id(),
            new_user("Baru@Contoh.com", Role::Admin, PASSWORD),
        )
        .await
        .unwrap();
    assert_eq!(created.email(), "baru@contoh.com");
    assert!(created.is_active() && created.must_change_password());
    assert_eq!(created.totp(), crate::TotpState::None);

    let dup = env
        .access
        .create_user(
            owner.id(),
            new_user("BARU@contoh.com", Role::Staff, PASSWORD),
        )
        .await
        .unwrap_err();
    assert_eq!(dup.code(), "ADMIN_EMAIL_TAKEN");
    let weak = env
        .access
        .create_user(owner.id(), new_user("x@contoh.com", Role::Staff, "pendek"))
        .await
        .unwrap_err();
    assert_eq!(weak.code(), "PASSWORD_WEAK");
    let same_as_email = env
        .access
        .create_user(
            owner.id(),
            new_user(
                "panjang-sekali@contoh.com",
                Role::Staff,
                "panjang-sekali@contoh.com",
            ),
        )
        .await
        .unwrap_err();
    assert!(matches!(same_as_email, AccessError::PasswordWeak(_)));
    let bad_email = env
        .access
        .create_user(owner.id(), new_user("bukan email", Role::Staff, PASSWORD))
        .await
        .unwrap_err();
    assert_eq!(bad_email.code(), "ADMIN_INVALID");
    assert_eq!(bad_email.field_errors()[0].field, "email");
    let bad_name = env
        .access
        .create_user(
            owner.id(),
            CreateUser {
                name: " ".into(),
                ..new_user("n@contoh.com", Role::Staff, PASSWORD)
            },
        )
        .await
        .unwrap_err();
    assert_eq!(bad_name.field_errors()[0].field, "name");
    assert_eq!(env.count("admin_users").await, 2);
    let created_events = env.events("AdminDibuat").await;
    assert_eq!(created_events.len(), 2);
    assert_eq!(created_events[1]["email_masked"], "b***@contoh.com");
    assert_eq!(created_events[1]["role"], "admin");
}

#[sqlx::test(migrations = "../../migrations")]
async fn list_is_paged_by_cursor_and_never_exposes_secrets(pool: PgPool) {
    let env = env(pool);
    let owner = env.owner("pemilik@contoh.com").await;
    for n in 0..4 {
        env.user(owner.id(), &format!("u{n}@contoh.com"), Role::Staff)
            .await;
    }
    let first = env
        .access
        .list_users(&PageRequest::new(Some(2), None).unwrap())
        .await
        .unwrap();
    assert_eq!(first.items.len(), 2);
    let cursor = first.next_cursor.clone().unwrap();
    let second = env
        .access
        .list_users(&PageRequest::new(Some(2), Some(&cursor)).unwrap())
        .await
        .unwrap();
    let third = env
        .access
        .list_users(&PageRequest::new(Some(2), Some(&second.next_cursor.clone().unwrap())).unwrap())
        .await
        .unwrap();
    assert_eq!((second.items.len(), third.items.len()), (2, 1));
    assert!(third.next_cursor.is_none());
    let all: Vec<_> = first
        .items
        .iter()
        .chain(&second.items)
        .chain(&third.items)
        .map(|u| u.email().to_owned())
        .collect();
    assert_eq!(all.len(), 5);
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), 5);
    let debug = format!("{first:?}").to_lowercase();
    assert!(!debug.contains("argon2") && !debug.contains("password_hash"));
}

// TC-086: Pemilik terakhir dan ubah diri sendiri.
#[sqlx::test(migrations = "../../migrations")]
async fn tc086_last_owner_and_self_change(pool: PgPool) {
    let env = env(pool);
    let owner = env.owner("pemilik@contoh.com").await;
    let second = env.user(owner.id(), "dua@contoh.com", Role::Owner).await;

    // Diri sendiri.
    let demote_self = Change {
        role: Some(Role::Admin),
        ..Change::default()
    };
    let own = env
        .access
        .update_user(owner.id(), owner.id(), demote_self.clone())
        .await
        .unwrap_err();
    assert_eq!(own.code(), "SELF_CHANGE_FORBIDDEN");
    let own = env
        .access
        .deactivate_user(owner.id(), owner.id())
        .await
        .unwrap_err();
    assert_eq!(own.code(), "SELF_CHANGE_FORBIDDEN");
    // Mengubah nama sendiri boleh.
    env.access
        .update_user(
            owner.id(),
            owner.id(),
            Change {
                name: Some("Nama Baru".into()),
                ..Change::default()
            },
        )
        .await
        .unwrap();

    // Dua Pemilik: satu boleh diturunkan, yang terakhir tidak.
    env.access
        .update_user(owner.id(), second.id(), demote_self)
        .await
        .unwrap();
    let last = env
        .access
        .deactivate_user(second.id(), owner.id())
        .await
        .unwrap_err();
    assert_eq!(last.code(), "LAST_OWNER");
    // Aktor lain (Admin) yang mencoba menurunkan Pemilik terakhir mendapat LAST_OWNER.
    let error = env
        .access
        .update_user(
            second.id(),
            owner.id(),
            Change {
                role: Some(Role::Staff),
                ..Change::default()
            },
        )
        .await
        .unwrap_err();
    assert_eq!(error.code(), "LAST_OWNER");
    let error = env
        .access
        .deactivate_user(second.id(), owner.id())
        .await
        .unwrap_err();
    assert_eq!(error.code(), "LAST_OWNER");
    let owners =
        sqlx::query!("SELECT count(*) AS \"n!\" FROM admin_users WHERE role = 'owner' AND active")
            .fetch_one(&env.pool)
            .await
            .unwrap();
    assert_eq!(owners.n, 1);
    let missing = env
        .access
        .deactivate_user(owner.id(), shared_kernel::AdminUserId::new())
        .await
        .unwrap_err();
    assert_eq!(missing.code(), "NOT_FOUND");
}

// TC-086: dua perubahan serentak tidak sama-sama lolos.
#[sqlx::test(migrations = "../../migrations")]
async fn tc086_concurrent_demotions_leave_one_owner(pool: PgPool) {
    let env = env(pool);
    let a = env.owner("a@contoh.com").await;
    let b = env.user(a.id(), "b@contoh.com", Role::Owner).await;
    for _ in 0..5 {
        sqlx::query!("UPDATE admin_users SET role = 'owner', active = true")
            .execute(&env.pool)
            .await
            .unwrap();
        let demote = Change {
            role: Some(Role::Staff),
            ..Change::default()
        };
        let (first, second) = tokio::join!(
            env.access.update_user(a.id(), b.id(), demote.clone()),
            env.access.update_user(b.id(), a.id(), demote.clone()),
        );
        assert_eq!(
            usize::from(first.is_ok()) + usize::from(second.is_ok()),
            1,
            "{first:?} {second:?}"
        );
        let owners = sqlx::query!(
            "SELECT count(*) AS \"n!\" FROM admin_users WHERE role = 'owner' AND active"
        )
        .fetch_one(&env.pool)
        .await
        .unwrap();
        assert_eq!(owners.n, 1);
    }
}

// P10: urutan operasi acak (deterministik) tidak pernah menurunkan Pemilik aktif ke nol.
#[sqlx::test(migrations = "../../migrations")]
async fn p10_random_operation_sequences_keep_an_owner(pool: PgPool) {
    let env = env(pool);
    let first = env.owner("pemilik@contoh.com").await;
    let mut ids = vec![first.id()];
    for n in 0..4 {
        ids.push(
            env.user(first.id(), &format!("u{n}@contoh.com"), Role::Staff)
                .await
                .id(),
        );
    }
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..120 {
        let actor = ids[usize::try_from(next() % 5).unwrap()];
        let target = ids[usize::try_from(next() % 5).unwrap()];
        let change = Change {
            name: None,
            role: [
                None,
                Some(Role::Owner),
                Some(Role::Admin),
                Some(Role::Staff),
            ][usize::try_from(next() % 4).unwrap()],
            active: [None, Some(true), Some(false)][usize::try_from(next() % 3).unwrap()],
        };
        let result = env.access.update_user(actor, target, change).await;
        if actor == target {
            // Tidak ada perubahan diri sendiri pada peran/status yang lolos kecuali no-op.
            if let Err(error) = &result {
                assert!(matches!(error.code(), "SELF_CHANGE_FORBIDDEN"), "{error:?}");
            }
        }
        let owners = sqlx::query!(
            "SELECT count(*) AS \"n!\" FROM admin_users WHERE role = 'owner' AND active"
        )
        .fetch_one(&env.pool)
        .await
        .unwrap();
        assert!(owners.n >= 1, "Pemilik aktif habis");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn update_writes_an_event_with_only_the_changes(pool: PgPool) {
    let env = env(pool);
    let owner = env.owner("pemilik@contoh.com").await;
    let staff = env.user(owner.id(), "staf@contoh.com", Role::Staff).await;
    // Tanpa perubahan nyata: tanpa event.
    env.access
        .update_user(
            owner.id(),
            staff.id(),
            Change {
                role: Some(Role::Staff),
                ..Change::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(env.events("AdminDiubah").await.len(), 0);
    env.access
        .update_user(
            owner.id(),
            staff.id(),
            Change {
                name: Some("Staf Baru".into()),
                role: Some(Role::Admin),
                active: None,
            },
        )
        .await
        .unwrap();
    let events = env.events("AdminDiubah").await;
    assert_eq!(events.len(), 1);
    assert_eq!(
        events[0]["changes"],
        serde_json::json!({"role": "admin", "name_changed": true})
    );
    assert_eq!(events[0]["admin_id"], staff.id().to_string());
    let actor = sqlx::query!(
        "SELECT actor_kind, actor_id FROM outbox_events WHERE event_type = 'AdminDiubah'"
    )
    .fetch_one(&env.pool)
    .await
    .unwrap();
    assert_eq!(
        (actor.actor_kind.as_str(), actor.actor_id),
        ("admin", Some(owner.id().as_uuid()))
    );
}

// Req 12.4: create-owner menolak bila sudah ada Pemilik aktif kecuali --force.
#[sqlx::test(migrations = "../../migrations")]
async fn create_owner_refuses_a_second_owner_unless_forced(pool: PgPool) {
    let env = env(pool);
    let input = |email: &str| new_user(email, Role::Staff, PASSWORD);
    let first = env
        .access
        .create_owner(input("satu@contoh.com"), false)
        .await
        .unwrap();
    assert_eq!(first.role(), Role::Owner);
    assert!(first.must_change_password());
    let refused = env
        .access
        .create_owner(input("dua@contoh.com"), false)
        .await
        .unwrap_err();
    assert_eq!(refused.code(), "OWNER_EXISTS");
    env.access
        .create_owner(input("dua@contoh.com"), true)
        .await
        .unwrap();
    // Peristiwa pembuatan dari CLI dicatat dengan aktor sistem.
    let actors =
        sqlx::query!("SELECT actor_kind FROM outbox_events WHERE event_type = 'AdminDibuat'")
            .fetch_all(&env.pool)
            .await
            .unwrap();
    assert!(actors.iter().all(|row| row.actor_kind == "system"));
}

#[sqlx::test(migrations = "../../migrations")]
async fn reset_totp_of_a_missing_account_is_not_found(pool: PgPool) {
    let env = env(pool);
    let owner = env.owner("pemilik@contoh.com").await;
    let error = env
        .access
        .reset_totp(owner.id(), shared_kernel::AdminUserId::new())
        .await
        .unwrap_err();
    assert_eq!(error.code(), "NOT_FOUND");
}
