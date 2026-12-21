//! SPEC-010 di lapisan HTTP: API admin dan publik kategori (TC-116, TC-117, TC-121, TC-122, P11).
#![allow(
    unused_crate_dependencies,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_lines,
    clippy::assert_is_empty,
    clippy::doc_markdown,
    clippy::similar_names
)]

use std::net::SocketAddr;
use std::sync::Arc;

use app_api::auth::AdminRuntime;
use app_api::{AppState, build_router};
use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use domain_admin_access::{
    AccessSettings, AdminAccess, Argon2Hasher, ClientInfo, CreateUser, Role, SecretBox, SignedIn,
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

fn id_of(json: &Value) -> String {
    json["id"].as_str().unwrap().to_owned()
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc116_admin_journey_over_http(pool: PgPool) {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let csrf = owner.csrf_token.expose();
    let call = |method: Method, path: String, body: Option<Value>| {
        let w = &w;
        let owner = &owner;
        async move {
            w.send(method, &path, Some(owner), Some(csrf), Some(ORIGIN), body)
                .await
        }
    };

    // Buat: 201, Location, kolom lengkap, slug otomatis.
    let (status, headers, baju) = call(
        Method::POST,
        "/admin/categories".into(),
        Some(json!({"name": " Baju Pria ", "description": "Semua baju"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{baju}");
    assert_eq!(
        headers[header::LOCATION],
        format!("/api/v1/admin/categories/{}", id_of(&baju))
    );
    assert_eq!(baju["name"], "Baju Pria");
    assert_eq!(baju["slug"], "baju-pria");
    assert_eq!(baju["parent_id"], Value::Null);
    assert_eq!(
        (baju["position"].clone(), baju["active"].clone()),
        (json!(0), json!(true))
    );
    assert_eq!(baju["children_count"], 0);
    let baju_id = id_of(&baju);

    let (status, _, kaos) = call(
        Method::POST,
        "/admin/categories".into(),
        Some(json!({"name": "Kaos", "parent_id": baju_id, "active": false})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{kaos}");
    assert_eq!(kaos["active"], false);
    let kaos_id = id_of(&kaos);

    // Daftar datar terurut dengan children_count; detail satu kategori.
    let (status, _, list) = call(Method::GET, "/admin/categories".into(), None).await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<_> = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Baju Pria", "Kaos"]);
    assert_eq!(list["items"][0]["children_count"], 1);
    let (status, _, one) = call(Method::GET, format!("/admin/categories/{kaos_id}"), None).await;
    assert_eq!(
        (status, one["slug"].clone()),
        (StatusCode::OK, json!("kaos"))
    );

    // PATCH: kolom yang tidak dikirim tidak berubah; null mengosongkan deskripsi.
    let (status, _, patched) = call(
        Method::PATCH,
        format!("/admin/categories/{baju_id}"),
        Some(json!({"name": "Pakaian"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched}");
    assert_eq!(patched["description"], "Semua baju");
    assert_eq!(patched["slug"], "baju-pria");
    let (_, _, cleared) = call(
        Method::PATCH,
        format!("/admin/categories/{baju_id}"),
        Some(json!({"description": null})),
    )
    .await;
    assert_eq!(
        (cleared["description"].clone(), cleared["name"].clone()),
        (Value::Null, json!("Pakaian"))
    );
    // parent_id null menjadikan kategori utama; dikirim ulang tanpa kolom tidak mengubah.
    let (status, _, moved) = call(
        Method::PATCH,
        format!("/admin/categories/{kaos_id}"),
        Some(json!({"parent_id": null})),
    )
    .await;
    assert_eq!(
        (
            status,
            moved["parent_id"].clone(),
            moved["position"].clone()
        ),
        (StatusCode::OK, Value::Null, json!(1))
    );

    // Urutkan ulang kategori utama.
    let (status, _, ordered) = call(
        Method::PUT,
        "/admin/categories/order".into(),
        Some(json!({"parent_id": null, "ids": [kaos_id, baju_id]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{ordered}");
    assert_eq!(ordered["items"][0]["id"], json!(kaos_id));
    assert_eq!(ordered["items"][1]["position"], 1);

    // Hapus: 204, lalu 404.
    let (status, _, _) = call(Method::DELETE, format!("/admin/categories/{kaos_id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, gone) = call(Method::GET, format!("/admin/categories/{kaos_id}"), None).await;
    assert_eq!(
        (status, gone["code"].clone()),
        (StatusCode::NOT_FOUND, json!("NOT_FOUND"))
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc117_and_p11_errors_map_to_the_documented_statuses_and_codes(pool: PgPool) {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let csrf = owner.csrf_token.expose();
    let send = |method: Method, path: &str, body: Option<Value>| {
        let (w, owner, path) = (&w, &owner, path.to_owned());
        async move {
            w.send(method, &path, Some(owner), Some(csrf), Some(ORIGIN), body)
                .await
        }
    };
    let post = |body: Value| send(Method::POST, "/admin/categories", Some(body));

    let (_, _, a) = post(json!({"name": "A"})).await;
    let (_, _, child) = post(json!({"name": "A1", "parent_id": id_of(&a)})).await;
    let a_id = id_of(&a);

    let cases = [
        (json!({"name": "a"}), 409, "CATEGORY_NAME_TAKEN"),
        (
            json!({"name": "B", "slug": "a"}),
            409,
            "CATEGORY_SLUG_TAKEN",
        ),
        (
            json!({"name": "B", "parent_id": id_of(&child)}),
            409,
            "CATEGORY_PARENT_INVALID",
        ),
        (
            json!({"name": "B", "parent_id": "00000000-0000-7000-8000-0000000000ff"}),
            422,
            "VALIDATION_FAILED",
        ),
        (json!({"name": " "}), 422, "VALIDATION_FAILED"),
        (
            json!({"name": "B", "slug": "Bukan Slug"}),
            422,
            "VALIDATION_FAILED",
        ),
        (json!({"name": "B", "extra": 1}), 422, "VALIDATION_FAILED"),
        (
            json!({"name": "B", "parent_id": "bukan-uuid"}),
            422,
            "VALIDATION_FAILED",
        ),
        (json!({"name": 5}), 422, "VALIDATION_FAILED"),
    ];
    for (body, status, code) in cases {
        let (got, _, json) = post(body.clone()).await;
        assert_eq!(
            (got.as_u16(), json["code"].as_str().unwrap()),
            (status, code),
            "{body}"
        );
    }
    // Kesalahan kolom menyebut nama kolom, bukan nilai.
    let (_, _, json) =
        post(json!({"name": "B", "parent_id": "00000000-0000-7000-8000-0000000000ff"})).await;
    assert_eq!(json["details"]["fields"][0]["field"], "parent_id");

    // Hapus yang punya anak; id bukan UUID; id tidak ada.
    let (status, _, json) = send(Method::DELETE, &format!("/admin/categories/{a_id}"), None).await;
    assert_eq!(
        (status, json["code"].clone()),
        (StatusCode::CONFLICT, json!("CATEGORY_NOT_EMPTY"))
    );
    assert!(json["message"].as_str().unwrap().contains("nonaktifkan"));
    for method in [Method::GET, Method::DELETE] {
        let (status, _, _) = send(method, "/admin/categories/bukan-uuid", None).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let (status, _, _) = send(
        Method::PATCH,
        "/admin/categories/bukan-uuid",
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _, json) = send(
        Method::PATCH,
        "/admin/categories/00000000-0000-7000-8000-0000000000ff",
        Some(json!({"name": "X"})),
    )
    .await;
    assert_eq!(
        (status, json["code"].clone()),
        (StatusCode::NOT_FOUND, json!("NOT_FOUND"))
    );
    // Urutan tidak cocok: 422 pada kolom ids.
    let (status, _, json) = send(
        Method::PUT,
        "/admin/categories/order",
        Some(json!({"parent_id": null, "ids": []})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["details"]["fields"][0]["field"], "ids");
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc122_staff_can_read_but_not_write_and_anonymous_gets_401(pool: PgPool) {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let staff = w.signed_in("staf@contoh.com", Role::Staff).await;
    let (status, _, made) = w
        .send(
            Method::POST,
            "/admin/categories",
            Some(&owner),
            Some(owner.csrf_token.expose()),
            Some(ORIGIN),
            Some(json!({"name": "Baju"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let csrf = staff.csrf_token.expose();
    let (status, _, list) = w
        .send(
            Method::GET,
            "/admin/categories",
            Some(&staff),
            None,
            None,
            None,
        )
        .await;
    assert_eq!(
        (status, list["items"].as_array().unwrap().len()),
        (StatusCode::OK, 1)
    );
    for (method, path, body) in [
        (
            Method::POST,
            "/admin/categories".to_owned(),
            Some(json!({"name": "X"})),
        ),
        (
            Method::PATCH,
            format!("/admin/categories/{}", id_of(&made)),
            Some(json!({"active": false})),
        ),
        (
            Method::DELETE,
            format!("/admin/categories/{}", id_of(&made)),
            None,
        ),
        (
            Method::PUT,
            "/admin/categories/order".to_owned(),
            Some(json!({"parent_id": null, "ids": []})),
        ),
    ] {
        let (status, _, json) = w
            .send(
                method.clone(),
                &path,
                Some(&staff),
                Some(csrf),
                Some(ORIGIN),
                body,
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        assert_eq!(json["code"], "FORBIDDEN");
    }
    let (status, _, json) = w
        .send(Method::GET, "/admin/categories", None, None, None, None)
        .await;
    assert_eq!(
        (status, json["code"].clone()),
        (StatusCode::UNAUTHORIZED, json!("AUTH_REQUIRED"))
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc121_public_api_is_anonymous_cookie_free_and_hides_inactive_branches(pool: PgPool) {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let csrf = owner.csrf_token.expose();
    let create = |body: Value| {
        let (w, owner) = (&w, &owner);
        async move {
            let (status, _, json) = w
                .send(
                    Method::POST,
                    "/admin/categories",
                    Some(owner),
                    Some(csrf),
                    Some(ORIGIN),
                    Some(body),
                )
                .await;
            assert_eq!(status, StatusCode::CREATED, "{json}");
            json
        }
    };
    let baju = create(json!({"name": "Baju", "description": "Pakaian"})).await;
    create(json!({"name": "Kaos", "parent_id": id_of(&baju)})).await;
    let tersembunyi = create(json!({"name": "Rahasia", "active": false})).await;
    create(json!({"name": "Anak Rahasia", "parent_id": id_of(&tersembunyi)})).await;

    let get = |path: &str| {
        let (w, path) = (&w, path.to_owned());
        async move { w.send(Method::GET, &path, None, None, None, None).await }
    };
    let (status, headers, tree) = get("/categories").await;
    assert_eq!(status, StatusCode::OK, "{tree}");
    assert!(headers.get(header::SET_COOKIE).is_none());
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(tree["items"].as_array().unwrap().len(), 1);
    assert_eq!(tree["items"][0]["slug"], "baju");
    assert_eq!(tree["items"][0]["children"][0]["slug"], "kaos");
    let text = tree.to_string();
    for internal in [
        "\"active\"",
        "\"position\"",
        "\"created_at\"",
        "\"parent_id\"",
    ] {
        assert!(!text.contains(internal), "{internal} bocor: {text}");
    }

    let (status, _, detail) = get("/categories/kaos").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["category"]["slug"], "kaos");
    assert_eq!(detail["ancestors"][0]["slug"], "baju");
    let (_, _, parent) = get("/categories/baju").await;
    assert_eq!(parent["children"][0]["slug"], "kaos");

    // Tidak aktif, anak dari induk tidak aktif, tidak ada, dan slug tak sah: respons identik.
    let (status, _, reference) = get("/categories/tidak-ada").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(reference["code"], "NOT_FOUND");
    for slug in ["rahasia", "anak-rahasia", "Bukan%20Slug", "A--B", "-x"] {
        let (status, _, json) = get(&format!("/categories/{slug}")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{slug}");
        assert_eq!(json, reference, "{slug}");
    }
}
