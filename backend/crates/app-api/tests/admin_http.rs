//! SPEC-006 di lapisan HTTP: cookie, CSRF/Origin, sapuan otorisasi per rute dan peran, 401 seragam.
#![allow(
    unused_crate_dependencies,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::assert_is_empty,
    clippy::doc_markdown,
    clippy::similar_names
)]

mod common;

use std::net::SocketAddr;
use std::sync::Arc;

use app_api::auth::AdminRuntime;
use app_api::{AppState, build_router};
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use data_encoding::BASE32_NOPAD;
use domain_admin_access::{
    AccessSettings, AdminAccess, Argon2Hasher, ClientInfo, CreateUser, Permission, Role, SecretBox,
    SignedIn, permissions_of,
};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha1::Sha1;
use shared_kernel::{Clock, SystemClock};
use sqlx::PgPool;
use tower::ServiceExt;

const PASSWORD: &str = "kata sandi awal yang kuat";
const ORIGIN: &str = "https://toko.test";
const KEY: [u8; 32] = [7; 32];

struct World {
    app: Router,
    access: AdminAccess,
    pool: PgPool,
    secrets: SecretBox,
}

fn world(pool: PgPool) -> World {
    let secrets = SecretBox::from_key(&KEY);
    let access = AdminAccess::new(
        pool.clone(),
        Arc::new(SystemClock),
        Argon2Hasher::with_params(64, 1, 1).unwrap(),
        secrets.clone(),
        AccessSettings::default(),
    );
    let admin = AdminRuntime::new(access.clone(), ORIGIN);
    let state = AppState::new(
        pool.clone(),
        Arc::new(SystemClock),
        admin,
        Arc::new(file_store::MemoryFileStore::new(Arc::new(SystemClock))),
    );
    World {
        app: build_router(&state),
        access,
        pool,
        secrets,
    }
}

fn client() -> ClientInfo {
    ClientInfo {
        ip: "203.0.113.9".parse().unwrap(),
        user_agent: "UjiAgen".to_owned(),
    }
}

fn totp_code(secret: &[u8], step: u64) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(secret).unwrap();
    mac.update(&step.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let offset = usize::from(digest[19] & 0x0f);
    let bin = u32::from_be_bytes([
        digest[offset] & 0x7f,
        digest[offset + 1],
        digest[offset + 2],
        digest[offset + 3],
    ]);
    format!("{:06}", bin % 1_000_000)
}

impl World {
    /// Membuat akun (Pemilik bila belum ada) dan menyelesaikan login penuh via use case.
    async fn signed_in(&self, email: &str, role: Role) -> SignedIn {
        let owner_exists = sqlx::query!("SELECT 1 AS one FROM admin_users WHERE role = 'owner'")
            .fetch_optional(&self.pool)
            .await
            .unwrap()
            .is_some();
        let create = CreateUser {
            email: email.to_owned(),
            name: "Uji".to_owned(),
            role,
            password: PASSWORD.to_owned(),
        };
        if owner_exists {
            let actor = sqlx::query!("SELECT id FROM admin_users WHERE role = 'owner' LIMIT 1")
                .fetch_one(&self.pool)
                .await
                .unwrap();
            self.access
                .create_user(shared_kernel::AdminUserId::from_uuid(actor.id), create)
                .await
                .unwrap();
        } else {
            let owner = CreateUser {
                role: Role::Owner,
                ..create
            };
            self.access.create_owner(owner, true).await.unwrap();
        }
        sqlx::query!(
            "UPDATE admin_users SET must_change_password = false WHERE email = $1",
            email
        )
        .execute(&self.pool)
        .await
        .unwrap();
        let outcome = self.access.login(email, PASSWORD, &client()).await.unwrap();
        self.access
            .enroll_totp(outcome.mfa_token.expose())
            .await
            .unwrap();
        let row = sqlx::query!(
            "SELECT id, totp_secret_sealed FROM admin_users WHERE email = $1",
            email
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let secret = self
            .secrets
            .open(&row.totp_secret_sealed.unwrap(), row.id.as_bytes())
            .unwrap();
        let now = u64::try_from(SystemClock.now().unix_timestamp()).unwrap();
        let code = totp_code(&secret, now / 30);
        self.access
            .verify_totp(outcome.mfa_token.expose(), &code, &client())
            .await
            .unwrap()
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        session: Option<&SignedIn>,
        csrf: Option<&str>,
        origin: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, axum::http::HeaderMap, Value) {
        let mut builder = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"));
        if let Some(signed) = session {
            builder = builder.header(
                header::COOKIE,
                format!("__Host-admin_session={}", signed.session_token.expose()),
            );
        }
        if let Some(token) = csrf {
            builder = builder.header("x-csrf-token", token);
        }
        if let Some(origin) = origin {
            builder = builder.header(header::ORIGIN, origin);
        }
        let body = match body {
            Some(value) => {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let mut request = builder.body(body).unwrap();
        request.extensions_mut().insert(ConnectInfo(
            "203.0.113.9:4000".parse::<SocketAddr>().unwrap(),
        ));
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
            .await
            .unwrap();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, headers, json)
    }
}

/// (metode, path, izin yang diwajibkan; `None` = cukup masuk).
fn protected_routes() -> Vec<(Method, &'static str, Option<Permission>)> {
    let id = "00000000-0000-7000-8000-000000000001";
    let _ = id;
    vec![
        (Method::GET, "/admin/roles", Some(Permission::UsersManage)),
        (Method::GET, "/admin/users", Some(Permission::UsersManage)),
        (Method::POST, "/admin/users", Some(Permission::UsersManage)),
        (
            Method::PATCH,
            "/admin/users/00000000-0000-7000-8000-000000000001",
            Some(Permission::UsersManage),
        ),
        (
            Method::DELETE,
            "/admin/users/00000000-0000-7000-8000-000000000001",
            Some(Permission::UsersManage),
        ),
        (
            Method::POST,
            "/admin/users/00000000-0000-7000-8000-000000000001/totp/reset",
            Some(Permission::UsersManage),
        ),
        (
            Method::GET,
            "/admin/categories",
            Some(Permission::ProductsRead),
        ),
        (
            Method::GET,
            "/admin/categories/00000000-0000-7000-8000-000000000001",
            Some(Permission::ProductsRead),
        ),
        (
            Method::POST,
            "/admin/categories",
            Some(Permission::ProductsWrite),
        ),
        (
            Method::PATCH,
            "/admin/categories/00000000-0000-7000-8000-000000000001",
            Some(Permission::ProductsWrite),
        ),
        (
            Method::PUT,
            "/admin/categories/order",
            Some(Permission::ProductsWrite),
        ),
        (
            Method::DELETE,
            "/admin/categories/00000000-0000-7000-8000-000000000001",
            Some(Permission::ProductsWrite),
        ),
        (
            Method::GET,
            "/admin/products",
            Some(Permission::ProductsRead),
        ),
        (
            Method::GET,
            "/admin/products/00000000-0000-7000-8000-000000000001",
            Some(Permission::ProductsRead),
        ),
        (
            Method::POST,
            "/admin/products",
            Some(Permission::ProductsWrite),
        ),
        (
            Method::PATCH,
            "/admin/products/00000000-0000-7000-8000-000000000001",
            Some(Permission::ProductsWrite),
        ),
        (
            Method::DELETE,
            "/admin/products/00000000-0000-7000-8000-000000000001",
            Some(Permission::ProductsWrite),
        ),
        (
            Method::POST,
            "/admin/uploads/images",
            Some(Permission::ProductsWrite),
        ),
        (
            Method::GET,
            "/admin/uploads/images/00000000-0000-7000-8000-000000000001",
            Some(Permission::ProductsRead),
        ),
        // SPEC-012 (TC-157): inventori.
        (
            Method::GET,
            "/admin/inventory/stock",
            Some(Permission::ProductsRead),
        ),
        (
            Method::GET,
            "/admin/inventory/stock/00000000-0000-7000-8000-000000000001",
            Some(Permission::ProductsRead),
        ),
        (
            Method::PATCH,
            "/admin/inventory/stock/00000000-0000-7000-8000-000000000001",
            Some(Permission::ProductsWrite),
        ),
        (
            Method::POST,
            "/admin/inventory/adjustments",
            Some(Permission::ProductsWrite),
        ),
        (
            Method::GET,
            "/admin/inventory/stock/00000000-0000-7000-8000-000000000001/movements",
            Some(Permission::ProductsRead),
        ),
        // `/admin/me` memutar CSRF_Token, jadi harus paling akhir.
        (Method::GET, "/admin/me", None),
    ]
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc085_every_admin_route_enforces_its_permission_for_every_role(pool: PgPool) {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let admin = w.signed_in("admin@contoh.com", Role::Admin).await;
    let staff = w.signed_in("staf@contoh.com", Role::Staff).await;
    for (method, path, needed) in protected_routes() {
        for (role, signed) in [
            (Role::Owner, &owner),
            (Role::Admin, &admin),
            (Role::Staff, &staff),
        ] {
            let allowed = needed.is_none_or(|p| permissions_of(role).contains(&p));
            let csrf = signed.csrf_token.expose();
            let body = (method != Method::GET && method != Method::DELETE).then(|| json!({}));
            let (status, _, json) = w
                .send(
                    method.clone(),
                    path,
                    Some(signed),
                    Some(csrf),
                    Some(ORIGIN),
                    body,
                )
                .await;
            if allowed {
                assert!(
                    status != StatusCode::FORBIDDEN && status != StatusCode::UNAUTHORIZED,
                    "{method} {path} {role:?} -> {status} {json}"
                );
            } else {
                assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path} {role:?}");
                assert_eq!(json["code"], "FORBIDDEN");
            }
        }
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn p9_unauthenticated_requests_all_get_the_same_401_body(pool: PgPool) {
    let w = world(pool);
    let _ = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let mut bodies = Vec::new();
    for (method, path, _) in protected_routes() {
        let (status, _, json) = w.send(method, path, None, None, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        bodies.push(json);
    }
    let forged = SignedIn {
        principal: w.signed_in("lain@contoh.com", Role::Staff).await.principal,
        session_token: domain_admin_access::SecretToken::parse(&"a".repeat(43)).unwrap(),
        csrf_token: domain_admin_access::SecretToken::parse(&"b".repeat(43)).unwrap(),
    };
    let (status, _, json) = w
        .send(Method::GET, "/admin/me", Some(&forged), None, None, None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    bodies.push(json);
    assert!(
        bodies.windows(2).all(|pair| pair[0] == pair[1]),
        "{bodies:?}"
    );
    assert_eq!(bodies[0]["code"], "AUTH_REQUIRED");
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc084_mutating_methods_require_csrf_token_and_matching_origin(pool: PgPool) {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let good = owner.csrf_token.expose();
    for method in [Method::POST, Method::PATCH, Method::DELETE] {
        let path = "/admin/users/00000000-0000-7000-8000-000000000001";
        let path = if method == Method::POST {
            "/admin/users"
        } else {
            path
        };
        let body = (method != Method::DELETE).then(|| json!({}));
        let cases = [
            (None, Some(ORIGIN)),
            (Some("salah"), Some(ORIGIN)),
            (Some(good), Some("https://jahat.test")),
            (Some(good), Some("null")),
        ];
        for (csrf, origin) in cases {
            let (status, _, json) = w
                .send(
                    method.clone(),
                    path,
                    Some(&owner),
                    csrf,
                    origin,
                    body.clone(),
                )
                .await;
            assert_eq!(
                status,
                StatusCode::FORBIDDEN,
                "{method} {csrf:?} {origin:?}"
            );
            assert_eq!(json["code"], "CSRF_INVALID");
        }
    }
    // GET tidak butuh token CSRF.
    let (status, _, _) = w
        .send(Method::GET, "/admin/me", Some(&owner), None, None, None)
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrations = "../../migrations")]
async fn login_over_http_sets_a_hardened_cookie_and_logout_expires_it(pool: PgPool) {
    let w = world(pool);
    let signed = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    // Login ulang lewat HTTP: langkah 1 lalu langkah 2 dengan kode langkah berikutnya.
    let (status, _, login) = w
        .send(
            Method::POST,
            "/admin/auth/login",
            None,
            None,
            None,
            Some(json!({"email": "pemilik@contoh.com", "password": PASSWORD})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{login}");
    let mfa = login["mfa_token"].as_str().unwrap();
    let row = sqlx::query!("SELECT id, totp_secret_sealed FROM admin_users")
        .fetch_one(&w.pool)
        .await
        .unwrap();
    let secret = w
        .secrets
        .open(&row.totp_secret_sealed.unwrap(), row.id.as_bytes())
        .unwrap();
    let now = u64::try_from(SystemClock.now().unix_timestamp()).unwrap();
    let code = totp_code(&secret, now / 30 + 1);
    let (status, headers, body) = w
        .send(
            Method::POST,
            "/admin/auth/totp",
            None,
            None,
            None,
            Some(json!({"mfa_token": mfa, "code": code})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(cookie.starts_with("__Host-admin_session="));
    for attribute in ["Path=/", "Secure", "HttpOnly", "SameSite=Strict"] {
        assert!(cookie.contains(attribute), "{cookie}");
    }
    assert!(!cookie.contains("Domain") && !cookie.contains("Max-Age"));
    assert!(
        !body
            .to_string()
            .contains(cookie.split(';').next().unwrap().split('=').nth(1).unwrap())
    );

    let (status, headers, _) = w
        .send(
            Method::POST,
            "/admin/auth/logout",
            Some(&signed),
            Some(signed.csrf_token.expose()),
            Some(ORIGIN),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(
        headers
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .contains("Max-Age=0")
    );
    let (status, _, _) = w
        .send(Method::GET, "/admin/me", Some(&signed), None, None, None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let _ = BASE32_NOPAD;
}

fn login_body(email: &str, password: &str) -> Value {
    json!({"email": email, "password": password})
}

#[sqlx::test(migrations = "../../migrations")]
async fn user_management_journey_over_http(pool: PgPool) {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let mut csrf = owner.csrf_token.expose().to_owned();

    // GET /admin/me memutar CSRF_Token: yang lama tidak berlaku lagi.
    let (status, _, me) = w
        .send(Method::GET, "/admin/me", Some(&owner), None, None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(me["role"], "owner");
    assert!(me["permissions"].as_array().unwrap().len() >= 10);
    let (status, _, stale) = w
        .send(
            Method::POST,
            "/admin/users",
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{stale}");
    assert_eq!(stale["code"], "CSRF_INVALID");
    csrf = me["csrf_token"].as_str().unwrap().to_owned();

    let (status, _, roles) = w
        .send(Method::GET, "/admin/roles", Some(&owner), None, None, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(roles.as_array().unwrap().len(), 3);

    // Buat akun; peran tak dikenal ditolak dengan 422.
    let create = |email: &str, role: &str, password: &str| json!({"email": email, "name": "Staf Baru", "role": role, "password": password});
    let (status, _, bad) = w
        .send(
            Method::POST,
            "/admin/users",
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            Some(create("staf1@contoh.com", "raja", PASSWORD)),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    let (status, _, weak) = w
        .send(
            Method::POST,
            "/admin/users",
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            Some(create("staf1@contoh.com", "staff", "123")),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{weak}");
    assert_eq!(weak["code"], "PASSWORD_WEAK");
    let (status, _, created) = w
        .send(
            Method::POST,
            "/admin/users",
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            Some(create("Staf1@contoh.com", "staff", PASSWORD)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["email"], "staf1@contoh.com");
    assert_eq!(created["must_change_password"], true);
    assert!(created.get("password").is_none() && created.get("password_hash").is_none());
    let id = created["id"].as_str().unwrap().to_owned();
    let (status, _, dup) = w
        .send(
            Method::POST,
            "/admin/users",
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            Some(create("staf1@contoh.com", "staff", PASSWORD)),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{dup}");
    assert_eq!(dup["code"], "ADMIN_EMAIL_TAKEN");

    // Daftar dengan paginasi kursor.
    let (status, _, page1) = w
        .send(
            Method::GET,
            "/admin/users?limit=1",
            Some(&owner),
            None,
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page1}");
    assert_eq!(page1["items"].as_array().unwrap().len(), 1);
    let cursor = page1["next_cursor"].as_str().unwrap().to_owned();
    let (status, _, page2) = w
        .send(
            Method::GET,
            &format!("/admin/users?limit=1&after={cursor}"),
            Some(&owner),
            None,
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{page2}");
    assert_eq!(page2["items"][0]["email"], "staf1@contoh.com");
    let (status, _, _) = w
        .send(
            Method::GET,
            "/admin/users?limit=0",
            Some(&owner),
            None,
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Ubah, nonaktifkan, reset 2FA; diri sendiri dan akun yang tak ada ditolak.
    let path = format!("/admin/users/{id}");
    let (status, _, updated) = w
        .send(
            Method::PATCH,
            &path,
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            Some(json!({"name": "Nama Baru", "role": "admin"})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["name"], "Nama Baru");
    assert_eq!(updated["role"], "admin");
    let own = format!("/admin/users/{}", me["id"].as_str().unwrap());
    let (status, _, own_change) = w
        .send(
            Method::DELETE,
            &own,
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{own_change}");
    let missing = "/admin/users/00000000-0000-7000-8000-0000000000ff";
    let (status, _, nf) = w
        .send(
            Method::PATCH,
            missing,
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            Some(json!({"name": "X"})),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{nf}");
    let (status, _, _) = w
        .send(
            Method::POST,
            &format!("{path}/totp/reset"),
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = w
        .send(
            Method::DELETE,
            &path,
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, nf) = w
        .send(
            Method::DELETE,
            missing,
            Some(&owner),
            Some(&csrf),
            Some(ORIGIN),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{nf}");
}

#[sqlx::test(migrations = "../../migrations")]
async fn change_password_over_http_and_forced_change_gate(pool: PgPool) {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    // Akun baru: wajib ganti kata sandi, 2FA didaftarkan lewat HTTP penuh.
    w.access
        .create_user(
            owner.principal.id,
            CreateUser {
                email: "baru@contoh.com".to_owned(),
                name: "Baru".to_owned(),
                role: Role::Staff,
                password: PASSWORD.to_owned(),
            },
        )
        .await
        .unwrap();
    let (status, _, login) = w
        .send(
            Method::POST,
            "/admin/auth/login",
            None,
            None,
            None,
            Some(login_body("baru@contoh.com", PASSWORD)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{login}");
    assert_eq!(login["totp_enrolled"], false);
    assert_eq!(login["must_change_password"], true);
    let mfa = login["mfa_token"].as_str().unwrap().to_owned();
    let (status, _, enroll) = w
        .send(
            Method::POST,
            "/admin/auth/totp/enroll",
            None,
            None,
            None,
            Some(json!({"mfa_token": mfa})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{enroll}");
    let secret = BASE32_NOPAD
        .decode(enroll["secret"].as_str().unwrap().as_bytes())
        .unwrap();
    assert!(
        enroll["otpauth_uri"]
            .as_str()
            .unwrap()
            .starts_with("otpauth://totp/")
    );
    let now = u64::try_from(SystemClock.now().unix_timestamp()).unwrap();
    let (status, _, wrong) = w
        .send(
            Method::POST,
            "/admin/auth/totp",
            None,
            None,
            None,
            Some(json!({"mfa_token": mfa, "code": "000000"})),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{wrong}");
    assert_eq!(wrong["code"], "AUTH_INVALID_CODE");
    let (status, headers, signed) = w
        .send(
            Method::POST,
            "/admin/auth/totp",
            None,
            None,
            None,
            Some(json!({"mfa_token": mfa, "code": totp_code(&secret, now / 30)})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{signed}");
    assert_eq!(signed["principal"]["must_change_password"], true);
    let cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    let token = cookie
        .split(';')
        .next()
        .unwrap()
        .split_once('=')
        .unwrap()
        .1
        .to_owned();
    let csrf = signed["csrf_token"].as_str().unwrap().to_owned();
    let session = SignedIn {
        principal: owner.principal.clone(),
        session_token: domain_admin_access::SecretToken::parse(&token).unwrap(),
        csrf_token: domain_admin_access::SecretToken::parse(&csrf).unwrap(),
    };

    // Selama wajib ganti kata sandi, rute lain ditolak.
    let (status, _, gate) = w
        .send(
            Method::GET,
            "/admin/roles",
            Some(&session),
            None,
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{gate}");
    assert_eq!(gate["code"], "PASSWORD_CHANGE_REQUIRED");

    let change =
        |current: &str, new: &str| json!({"current_password": current, "new_password": new});
    for (current, new, expected, code) in [
        (
            "salah sekali bukan ini",
            "kata sandi baru yang kuat 1",
            StatusCode::UNAUTHORIZED,
            "AUTH_INVALID_CREDENTIALS",
        ),
        (
            PASSWORD,
            "123",
            StatusCode::UNPROCESSABLE_ENTITY,
            "PASSWORD_WEAK",
        ),
    ] {
        let (status, _, body) = w
            .send(
                Method::POST,
                "/admin/me/password",
                Some(&session),
                Some(&csrf),
                Some(ORIGIN),
                Some(change(current, new)),
            )
            .await;
        assert_eq!(status, expected, "{body}");
        assert_eq!(body["code"], code);
    }
    let (status, _, _) = w
        .send(
            Method::POST,
            "/admin/me/password",
            Some(&session),
            Some(&csrf),
            Some(ORIGIN),
            Some(change(PASSWORD, "kata sandi baru yang kuat 1")),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, _) = w
        .send(Method::GET, "/admin/me", Some(&session), None, None, None)
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrations = "../../migrations")]
async fn login_failures_look_identical_and_lock_with_retry_after(pool: PgPool) {
    let w = world(pool);
    let _ = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let attempt = |email: &'static str, password: &'static str| {
        w.send(
            Method::POST,
            "/admin/auth/login",
            None,
            None,
            None,
            Some(login_body(email, password)),
        )
    };
    let (s1, _, unknown) = attempt("tidak.ada@contoh.com", "kata sandi apa saja").await;
    let (s2, _, wrong) = attempt("pemilik@contoh.com", "kata sandi apa saja").await;
    assert_eq!(
        (s1, s2),
        (StatusCode::UNAUTHORIZED, StatusCode::UNAUTHORIZED)
    );
    assert_eq!(unknown, wrong);
    assert_eq!(wrong["code"], "AUTH_INVALID_CREDENTIALS");
    let mut locked = None;
    for _ in 0..12 {
        let (status, headers, body) = attempt("pemilik@contoh.com", "kata sandi apa saja").await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            locked = Some((headers, body));
            break;
        }
    }
    let (headers, body) = locked.expect("akun harus terkunci setelah 10 kegagalan");
    assert_eq!(body["code"], "AUTH_TOO_MANY_ATTEMPTS");
    assert!(headers.get(header::RETRY_AFTER).is_some());
    // Kunci berlaku juga untuk kata sandi yang benar.
    let (status, _, _) = attempt("pemilik@contoh.com", PASSWORD).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}
