//! SPEC-012 di lapisan HTTP: stok admin, penyesuaian, riwayat, dan ketersediaan publik
//! (TC-153, TC-156, TC-157).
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
    world_with(
        pool,
        Arc::new(file_store::MemoryFileStore::new(Arc::new(SystemClock))),
    )
}

fn world_with(pool: PgPool, files: Arc<dyn file_store::FileStore>) -> World {
    let secrets = SecretBox::from_key(&KEY);
    let access = AdminAccess::new(
        pool.clone(),
        Arc::new(SystemClock),
        Argon2Hasher::with_params(64, 1, 1).unwrap(),
        secrets.clone(),
        AccessSettings::default(),
    );
    let admin = AdminRuntime::new(access.clone(), ORIGIN);
    let state = AppState::new(pool.clone(), Arc::new(SystemClock), admin, files);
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

    /// Mengirim permintaan mentah (mis. multipart) dan mengembalikan status, header, dan badan.
    async fn send_raw(
        &self,
        method: Method,
        path: &str,
        session: Option<&SignedIn>,
        content_type: Option<&str>,
        body: Vec<u8>,
        extra: &[(&str, &str)],
    ) -> (StatusCode, axum::http::HeaderMap, axum::body::Bytes) {
        let mut builder = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"));
        if let Some(signed) = session {
            builder = builder
                .header(
                    header::COOKIE,
                    format!("__Host-admin_session={}", signed.session_token.expose()),
                )
                .header("x-csrf-token", signed.csrf_token.expose())
                .header(header::ORIGIN, ORIGIN);
        }
        if let Some(content_type) = content_type {
            builder = builder.header(header::CONTENT_TYPE, content_type);
        }
        for (name, value) in extra {
            builder = builder.header(*name, *value);
        }
        let mut request = builder.body(Body::from(body)).unwrap();
        request.extensions_mut().insert(ConnectInfo(
            "203.0.113.9:4000".parse::<SocketAddr>().unwrap(),
        ));
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = axum::body::to_bytes(response.into_body(), 8 << 20)
            .await
            .unwrap();
        (status, headers, bytes)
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

/// Pemilik masuk, satu kategori, dan satu produk dengan dua varian (Hitam, Putih).
struct Shop {
    w: World,
    owner: SignedIn,
    product: Value,
    variants: Vec<String>,
}

impl Shop {
    async fn call(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let csrf = self.owner.csrf_token.expose();
        let (status, _, json) = self
            .w
            .send(
                method,
                path,
                Some(&self.owner),
                Some(csrf),
                Some(ORIGIN),
                body,
            )
            .await;
        (status, json)
    }

    async fn adjust(&self, variant: &str, delta: i64) {
        let (status, json) = self
            .call(
                Method::POST,
                "/admin/inventory/adjustments",
                Some(json!({"items": [{"variant_id": variant, "delta": delta}]})),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{json}");
    }

    fn inventory(&self) -> domain_inventory::Inventory {
        domain_inventory::Inventory::new(self.w.pool.clone(), Arc::new(SystemClock))
    }

    async fn reserve(&self, variant: &str, quantity: u32) -> shared_kernel::OrderId {
        let order = shared_kernel::OrderId::new();
        let mut tx = self.w.pool.begin().await.unwrap();
        self.inventory()
            .reserve(
                &mut tx,
                order,
                &[domain_inventory::ReserveItem {
                    variant_id: shared_kernel::VariantId::parse(variant).unwrap(),
                    quantity,
                }],
            )
            .await
            .unwrap();
        tx.commit().await.unwrap();
        order
    }
}

async fn shop(pool: PgPool) -> Shop {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let csrf = owner.csrf_token.expose().to_owned();
    let send = |method: Method, path: &'static str, body: Value| {
        let (w, owner, csrf) = (&w, &owner, csrf.clone());
        async move {
            w.send(
                method,
                path,
                Some(owner),
                Some(&csrf),
                Some(ORIGIN),
                Some(body),
            )
            .await
        }
    };
    let (_, _, category) = send(Method::POST, "/admin/categories", json!({"name": "Baju"})).await;
    let (status, _, product) = send(
        Method::POST,
        "/admin/products",
        json!({
            "name": "Kaos Polos", "category_id": id_of(&category),
            "variants": [
                {"options": [{"name": "Warna", "value": "Hitam"}], "price": 50000, "weight_gram": 200},
                {"options": [{"name": "Warna", "value": "Putih"}], "price": 55000, "weight_gram": 200}
            ]
        }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{product}");
    let variants = product["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(id_of)
        .collect();
    Shop {
        w,
        owner,
        product,
        variants,
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc153_stock_journey_over_http(pool: PgPool) {
    let s = shop(pool).await;
    let (black, white) = (s.variants[0].clone(), s.variants[1].clone());
    // Varian baru langsung punya stok 0.
    let (status, list) = s.call(Method::GET, "/admin/inventory/stock", None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["items"].as_array().unwrap().len(), 2);
    let first = &list["items"][0];
    assert_eq!(
        (
            first["on_hand"].clone(),
            first["available"].clone(),
            first["low"].clone()
        ),
        (json!(0), json!(0), json!(true))
    );
    assert_eq!(first["product"]["name"], "Kaos Polos");
    assert!(first["sku"].is_string() && first["label"].is_string());
    assert_eq!(first["variant_active"], true);
    assert_eq!(first["low_stock_threshold"], Value::Null);
    assert_eq!(first["effective_threshold"], 5);

    // Penyesuaian batch; urutan respons mengikuti butir permintaan.
    let (status, out) = s
        .call(
            Method::POST,
            "/admin/inventory/adjustments",
            Some(json!({"items": [
                {"variant_id": white, "delta": 20, "note": "Barang masuk"},
                {"variant_id": black, "delta": 8}
            ]})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{out}");
    assert_eq!(out["items"][0]["variant_id"], json!(white));
    assert_eq!(out["items"][0]["on_hand"], 20);
    assert_eq!(out["items"][1]["on_hand"], 8);

    // Satu butir gagal: tidak ada yang berubah, jalur kolom bersarang.
    let (status, err) = s
        .call(
            Method::POST,
            "/admin/inventory/adjustments",
            Some(json!({"items": [{"variant_id": black, "delta": 1}, {"variant_id": white, "delta": "x"}]})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{err}");
    assert_eq!(err["details"]["fields"][0]["field"], "items[1].delta");
    let (status, err) = s
        .call(
            Method::POST,
            "/admin/inventory/adjustments",
            Some(json!({"items": [{"variant_id": black, "delta": 1}, {"variant_id": white, "delta": 0}]})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(err["details"]["fields"][0]["field"], "items[1].delta");
    let (_, one) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock/{black}"),
            None,
        )
        .await;
    assert_eq!(one["on_hand"], 8, "batch atomik");
    let (status, _) = s
        .call(
            Method::POST,
            "/admin/inventory/adjustments",
            Some(json!({"items": []})),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Tidak boleh memotong yang ditahan.
    s.reserve(&black, 6).await;
    let (status, err) = s
        .call(
            Method::POST,
            "/admin/inventory/adjustments",
            Some(json!({"items": [{"variant_id": black, "delta": -3}]})),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{err}");
    assert_eq!(err["code"], "STOCK_BELOW_RESERVED");
    assert_eq!(
        err["details"]["fields"][0]["field"],
        format!("variants[{black}]")
    );

    // Penyaringan dan paginasi.
    let (_, low) = s
        .call(Method::GET, "/admin/inventory/stock?status=low", None)
        .await;
    assert_eq!(
        low["items"].as_array().unwrap().len(),
        1,
        "hanya Hitam (tersedia 2)"
    );
    assert_eq!(low["items"][0]["variant_id"], json!(black));
    let (_, out_of) = s
        .call(Method::GET, "/admin/inventory/stock?status=out", None)
        .await;
    assert!(out_of["items"].as_array().unwrap().is_empty());
    let pid = id_of(&s.product);
    let (_, by_product) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock?product_id={pid}&limit=1"),
            None,
        )
        .await;
    assert_eq!(by_product["items"].as_array().unwrap().len(), 1);
    let cursor = by_product["next_cursor"].as_str().unwrap().to_owned();
    let (_, second) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock?product_id={pid}&limit=1&cursor={cursor}"),
            None,
        )
        .await;
    assert_eq!(second["items"].as_array().unwrap().len(), 1);
    assert_eq!(second["next_cursor"], Value::Null);
    let other = shared_kernel::ProductId::new();
    let (status, none) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock?product_id={other}"),
            None,
        )
        .await;
    assert_eq!(
        (status, none["items"].as_array().unwrap().len()),
        (StatusCode::OK, 0)
    );
    for query in [
        "status=weird",
        "limit=0",
        "limit=101",
        "cursor=bukan-kursor",
        "tak_dikenal=1",
    ] {
        let (status, _) = s
            .call(
                Method::GET,
                &format!("/admin/inventory/stock?{query}"),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
    }

    // Ambang.
    let (status, patched) = s
        .call(
            Method::PATCH,
            &format!("/admin/inventory/stock/{white}"),
            Some(json!({"low_stock_threshold": 30})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{patched}");
    assert_eq!(
        (
            patched["low_stock_threshold"].clone(),
            patched["low"].clone()
        ),
        (json!(30), json!(true))
    );
    let (_, reset) = s
        .call(
            Method::PATCH,
            &format!("/admin/inventory/stock/{white}"),
            Some(json!({"low_stock_threshold": null})),
        )
        .await;
    assert_eq!(
        (
            reset["low_stock_threshold"].clone(),
            reset["effective_threshold"].clone()
        ),
        (Value::Null, json!(5))
    );
    for body in [
        json!({}),
        json!({"low_stock_threshold": 100_001}),
        json!({"low_stock_threshold": -1}),
        json!({"x": 1}),
    ] {
        let (status, _) = s
            .call(
                Method::PATCH,
                &format!("/admin/inventory/stock/{white}"),
                Some(body.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    let ghost = shared_kernel::VariantId::new();
    let (status, err) = s
        .call(
            Method::PATCH,
            &format!("/admin/inventory/stock/{ghost}"),
            Some(json!({"low_stock_threshold": 1})),
        )
        .await;
    assert_eq!(
        (status, err["code"].clone()),
        (StatusCode::NOT_FOUND, json!("NOT_FOUND"))
    );
    let (status, _) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock/{ghost}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = s
        .call(Method::GET, "/admin/inventory/stock/bukan-uuid", None)
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Riwayat: terbaru lebih dulu, berpaginasi.
    let (status, moves) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock/{white}/movements?limit=1"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moves}");
    assert_eq!(moves["items"][0]["kind"], "adjust");
    assert_eq!(moves["items"][0]["note"], "Barang masuk");
    assert!(moves["items"][0]["admin_id"].is_string());
    let cursor = moves["next_cursor"].as_str().unwrap().to_owned();
    let (_, older) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock/{white}/movements?cursor={cursor}"),
            None,
        )
        .await;
    assert_eq!(older["items"][0]["kind"], "initial");
    let (status, _) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock/{ghost}/movements"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock/{white}/movements?limit=201"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // Event StokDiubah tanpa catatan.
    let notes =
        sqlx::query_scalar!("SELECT payload FROM outbox_events WHERE event_type = 'StokDiubah'")
            .fetch_all(&s.w.pool)
            .await
            .unwrap();
    assert!(!notes.is_empty() && notes.iter().all(|p| p.get("note").is_none()));
}

#[sqlx::test(migrations = "../../migrations")]
async fn variant_in_use_is_a_409_with_the_variant_ids(pool: PgPool) {
    let s = shop(pool).await;
    let (black, white) = (s.variants[0].clone(), s.variants[1].clone());
    s.adjust(&white, 5).await;
    let order = s.reserve(&white, 2).await;
    let pid = id_of(&s.product);
    let keep = s.product["variants"][0].clone();
    let body = json!({"variants": [{
        "id": keep["id"], "options": keep["options"], "price": keep["price"],
        "weight_gram": keep["weight_gram"]
    }]});
    let (status, err) = s
        .call(
            Method::PATCH,
            &format!("/admin/products/{pid}"),
            Some(body.clone()),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "{err}");
    assert_eq!(err["code"], "VARIANT_IN_USE");
    assert_eq!(
        err["details"]["fields"][0]["field"],
        format!("variants[{white}]")
    );
    let (status, err) = s
        .call(Method::DELETE, &format!("/admin/products/{pid}"), None)
        .await;
    assert_eq!(
        (status, err["code"].clone()),
        (StatusCode::CONFLICT, json!("VARIANT_IN_USE"))
    );
    // Setelah dilepas, penghapusan varian berhasil dan stoknya hilang.
    let mut tx = s.w.pool.begin().await.unwrap();
    s.inventory()
        .release_reservation(&mut tx, order)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let (status, _) = s
        .call(Method::PATCH, &format!("/admin/products/{pid}"), Some(body))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock/{white}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = s
        .call(
            Method::GET,
            &format!("/admin/inventory/stock/{black}"),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc156_public_api_shows_availability_but_never_internals(pool: PgPool) {
    let s = shop(pool).await;
    let (black, white) = (s.variants[0].clone(), s.variants[1].clone());
    let slug = s.product["slug"].as_str().unwrap().to_owned();
    let public = |path: String| {
        let w = &s.w;
        async move {
            let (status, _, bytes) = w
                .send_raw(Method::GET, &path, None, None, vec![], &[])
                .await;
            (
                status,
                serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
                bytes,
            )
        }
    };
    // Habis: tetap tampil, available 0, in_stock false.
    let (status, product, _) = public(format!("/products/{slug}")).await;
    assert_eq!(status, StatusCode::OK, "{product}");
    assert!(
        product["variants"]
            .as_array()
            .unwrap()
            .iter()
            .all(|v| v["available"] == 0)
    );
    let (_, list, _) = public("/products".to_owned()).await;
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    assert_eq!(list["items"][0]["in_stock"], false);

    s.adjust(&white, 7).await;
    s.adjust(&black, 2).await;
    s.reserve(&white, 3).await;
    let (_, product, raw) = public(format!("/products/{slug}")).await;
    let available: Vec<(String, u64)> = product["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["id"].as_str().unwrap().to_owned(),
                v["available"].as_u64().unwrap(),
            )
        })
        .collect();
    assert!(available.contains(&(white.clone(), 4)) && available.contains(&(black.clone(), 2)));
    let (_, list, raw_list) = public("/products".to_owned()).await;
    assert_eq!(list["items"][0]["in_stock"], true);
    for text in [
        String::from_utf8_lossy(&raw),
        String::from_utf8_lossy(&raw_list),
    ] {
        for forbidden in [
            "on_hand",
            "reserved",
            "low_stock",
            "threshold",
            "movement",
            "active_variant_ids",
        ] {
            assert!(!text.contains(forbidden), "{forbidden} bocor: {text}");
        }
    }
    // Hanya varian nonaktif yang punya stok: tidak dihitung.
    let pid = id_of(&s.product);
    let variants: Vec<Value> = s.product["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            json!({"id": v["id"], "options": v["options"], "price": v["price"],
            "weight_gram": v["weight_gram"], "active": v["id"] == json!(black)})
        })
        .collect();
    let (status, _) = s
        .call(
            Method::PATCH,
            &format!("/admin/products/{pid}"),
            Some(json!({"variants": variants})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    s.adjust(&black, -2).await;
    let (_, list, _) = public("/products".to_owned()).await;
    assert_eq!(
        list["items"][0]["in_stock"], false,
        "varian aktif habis meski varian nonaktif punya stok"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc157_roles_csrf_and_anonymous_access(pool: PgPool) {
    let s = shop(pool).await;
    let variant = s.variants[0].clone();
    let staff = s.w.signed_in("staf@contoh.com", Role::Staff).await;
    let admin = s.w.signed_in("admin@contoh.com", Role::Admin).await;
    let csrf = staff.csrf_token.expose();
    let read = |path: String| {
        let (w, staff) = (&s.w, &staff);
        async move {
            w.send(Method::GET, &path, Some(staff), None, None, None)
                .await
        }
    };
    for path in [
        "/admin/inventory/stock".to_owned(),
        format!("/admin/inventory/stock/{variant}"),
        format!("/admin/inventory/stock/{variant}/movements"),
    ] {
        let (status, _, _) = read(path.clone()).await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
    for (method, path, body) in [
        (
            Method::PATCH,
            format!("/admin/inventory/stock/{variant}"),
            json!({"low_stock_threshold": 3}),
        ),
        (
            Method::POST,
            "/admin/inventory/adjustments".to_owned(),
            json!({"items": [{"variant_id": variant, "delta": 1}]}),
        ),
    ] {
        let (status, _, json) =
            s.w.send(
                method.clone(),
                &path,
                Some(&staff),
                Some(csrf),
                Some(ORIGIN),
                Some(body.clone()),
            )
            .await;
        assert_eq!(
            (status, json["code"].clone()),
            (StatusCode::FORBIDDEN, json!("FORBIDDEN")),
            "{method} {path}"
        );
        // Anonim: 401; CSRF salah: 403 untuk peran yang berhak.
        let (status, _, _) =
            s.w.send(method.clone(), &path, None, None, None, Some(body.clone()))
                .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        let (status, _, json) =
            s.w.send(
                method.clone(),
                &path,
                Some(&admin),
                Some("salah"),
                Some(ORIGIN),
                Some(body.clone()),
            )
            .await;
        assert_eq!(
            (status, json["code"].clone()),
            (StatusCode::FORBIDDEN, json!("CSRF_INVALID"))
        );
        let (status, _, _) =
            s.w.send(
                method,
                &path,
                Some(&admin),
                Some(admin.csrf_token.expose()),
                Some(ORIGIN),
                Some(body),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "Admin boleh menulis stok");
    }
}
