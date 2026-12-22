//! SPEC-011 di lapisan HTTP: produk, unggahan, media, dan daftar publik (TC-133, TC-136, TC-138, TC-141).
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

const BOUNDARY: &str = "----uji";

/// Badan multipart dengan satu bagian bernama `name`.
fn multipart(name: &str, data: &[u8]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"x.png\"\r\nContent-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn png(width: u32, height: u32) -> Vec<u8> {
    use image::codecs::png::PngEncoder;
    use image::{ExtendedColorType, ImageEncoder, RgbImage};
    let image = RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x % 251) as u8, (y % 241) as u8, 9])
    });
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(image.as_raw(), width, height, ExtendedColorType::Rgb8)
        .unwrap();
    out
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc133_tc136_tc138_product_journey_over_http(pool: PgPool) {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let csrf = owner.csrf_token.expose();
    let call = |method: Method, path: String, body: Option<Value>| {
        let (w, owner) = (&w, &owner);
        async move {
            w.send(method, &path, Some(owner), Some(csrf), Some(ORIGIN), body)
                .await
        }
    };

    let (_, _, kat) = call(
        Method::POST,
        "/admin/categories".into(),
        Some(json!({"name": "Baju"})),
    )
    .await;
    let kat_id = id_of(&kat);

    // Unggah gambar: 201, lalu Staged_Image terbaca admin tetapi bukan publik.
    let (status, _, bytes) = w
        .send_raw(
            Method::POST,
            "/admin/uploads/images",
            Some(&owner),
            Some(&format!("multipart/form-data; boundary={BOUNDARY}")),
            multipart("file", &png(60, 40)),
            &[],
        )
        .await;
    assert_eq!(
        status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let staged: Value = serde_json::from_slice(&bytes).unwrap();
    let image_id = id_of(&staged);
    assert_eq!(
        (staged["width"].clone(), staged["height"].clone()),
        (json!(60), json!(40))
    );
    assert_eq!(staged["url"], format!("/api/v1/media/images/{image_id}"));
    let (status, _, _) = w
        .send_raw(
            Method::GET,
            &format!("/admin/uploads/images/{image_id}"),
            Some(&owner),
            None,
            vec![],
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = w
        .send_raw(
            Method::GET,
            &format!("/media/images/{image_id}"),
            None,
            None,
            vec![],
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Buat produk dengan varian dan gambar: 201, Location, kolom lengkap.
    let (status, headers, product) = call(
        Method::POST,
        "/admin/products".into(),
        Some(json!({
            "name": "Kaos Polos", "category_id": kat_id,
            "variants": [
                {"options": [{"name": "Ukuran", "value": "M"}], "price": 50000, "weight_gram": 200},
                {"options": [{"name": "Ukuran", "value": "L"}], "price": 60000, "weight_gram": 220}
            ],
            "images": [{"id": image_id, "alt": "Kaos putih"}]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{product}");
    let product_id = id_of(&product);
    assert_eq!(
        headers[header::LOCATION],
        format!("/api/v1/admin/products/{product_id}")
    );
    assert_eq!(product["slug"], "kaos-polos");
    assert_eq!(
        (product["price_min"].clone(), product["price_max"].clone()),
        (json!(50000), json!(60000))
    );
    assert_eq!(product["variants"][0]["label"], "M");
    assert_eq!(product["images"][0]["alt"], "Kaos putih");

    // Kesalahan kolom bersarang menyebut jalur lengkap; SKU/slug ganda 409.
    let (status, _, bad) = call(
        Method::POST,
        "/admin/products".into(),
        Some(json!({"name": "", "category_id": kat_id,
            "variants": [{"price": 0, "weight_gram": 1}]})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
    let fields: Vec<_> = bad["details"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap().to_owned())
        .collect();
    assert!(fields.contains(&"name".to_owned()), "{fields:?}");
    assert!(
        fields.contains(&"variants[0].price".to_owned()),
        "{fields:?}"
    );
    let (status, _, _) = call(
        Method::POST,
        "/admin/products".into(),
        Some(json!({"name": "Lain", "category_id": kat_id, "unknown": 1,
            "variants": [{"price": 1000, "weight_gram": 1}]})),
    )
    .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    // PATCH tanpa variants tidak mengubah varian; null mengosongkan deskripsi.
    let (status, _, patched) = call(
        Method::PATCH,
        format!("/admin/products/{product_id}"),
        Some(json!({"description": "Katun", "name": "Kaos Katun"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{patched}");
    assert_eq!(patched["variants"].as_array().unwrap().len(), 2);
    let (_, _, cleared) = call(
        Method::PATCH,
        format!("/admin/products/{product_id}"),
        Some(json!({"description": null})),
    )
    .await;
    assert_eq!(cleared["description"], Value::Null);

    // Detail admin: produk lengkap.
    let (status, _, one) = call(Method::GET, format!("/admin/products/{product_id}"), None).await;
    assert_eq!(status, StatusCode::OK, "{one}");
    assert_eq!(one["id"], json!(product_id));
    assert_eq!(one["images"][0]["id"], json!(image_id));

    // Daftar admin dan pencarian.
    let (status, _, list) = call(Method::GET, "/admin/products?q=katun".into(), None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["items"].as_array().unwrap().len(), 1);
    assert_eq!(list["items"][0]["variant_count"], 2);
    let (status, _, bad_cursor) = call(Method::GET, "/admin/products?cursor=xx".into(), None).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{bad_cursor}");

    // Publik: daftar dan detail; media dengan ETag dan 304.
    let (status, headers, public) = w
        .send(Method::GET, "/products", None, None, None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{public}");
    assert_eq!(headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(public["items"][0]["name"], "Kaos Katun");
    assert_eq!(
        public["items"][0]["image"]["url"],
        format!("/api/v1/media/images/{image_id}")
    );
    assert!(public["items"][0].get("active").is_none());
    let (status, _, detail) = w
        .send(Method::GET, "/products/kaos-polos", None, None, None, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["options"][0]["values"], json!(["M", "L"]));
    assert!(detail["variants"][0].get("sku").is_none());
    let (status, _, _) = w
        .send(Method::GET, "/products/tidak-ada", None, None, None, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = w
        .send(
            Method::GET,
            "/products/SLUG%20TAK%20SAH",
            None,
            None,
            None,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, headers, body) = w
        .send_raw(
            Method::GET,
            &format!("/media/images/{image_id}"),
            None,
            None,
            vec![],
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers[header::CACHE_CONTROL],
        "public, max-age=31536000, immutable"
    );
    assert_eq!(headers[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert!(headers.get(header::SET_COOKIE).is_none());
    assert!(!body.is_empty());
    let etag = headers[header::ETAG].to_str().unwrap().to_owned();
    let (status, _, body) = w
        .send_raw(
            Method::GET,
            &format!("/media/images/{image_id}"),
            None,
            None,
            vec![],
            &[("if-none-match", &etag)],
        )
        .await;
    assert_eq!((status, body.len()), (StatusCode::NOT_MODIFIED, 0));
    let (status, _, _) = w
        .send_raw(
            Method::GET,
            "/media/images/bukan-uuid",
            None,
            None,
            vec![],
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Hapus: 204, lalu 404 untuk admin dan publik.
    let (status, _, _) = call(
        Method::DELETE,
        format!("/admin/products/{product_id}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, gone) = call(Method::GET, format!("/admin/products/{product_id}"), None).await;
    assert_eq!(
        (status, gone["code"].clone()),
        (StatusCode::NOT_FOUND, json!("NOT_FOUND"))
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc136_upload_rejections_map_to_documented_errors(pool: PgPool) {
    let w = world(pool);
    let owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let ct = format!("multipart/form-data; boundary={BOUNDARY}");
    let post = |content_type: Option<String>, body: Vec<u8>| {
        let (w, owner) = (&w, &owner);
        async move {
            w.send_raw(
                Method::POST,
                "/admin/uploads/images",
                Some(owner),
                content_type.as_deref(),
                body,
                &[],
            )
            .await
        }
    };
    let code_of = |bytes: &axum::body::Bytes| -> String {
        serde_json::from_slice::<Value>(bytes).unwrap()["code"]
            .as_str()
            .unwrap()
            .to_owned()
    };

    let (status, _, body) = post(Some(ct.clone()), multipart("file", b"bukan gambar")).await;
    assert_eq!(
        (status, code_of(&body)),
        (StatusCode::UNPROCESSABLE_ENTITY, "IMAGE_INVALID".to_owned())
    );
    let (status, _, body) = post(Some(ct.clone()), multipart("lain", &png(10, 10))).await;
    assert_eq!(
        (status, code_of(&body)),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_FAILED".to_owned()
        )
    );
    let (status, _, body) = post(Some("application/json".to_owned()), b"{}".to_vec()).await;
    assert_eq!(
        (status, code_of(&body)),
        (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "UNSUPPORTED_MEDIA_TYPE".to_owned()
        )
    );
    // Tanpa bagian `file` sama sekali; bagian lain dilewati; badan multipart rusak.
    let empty = format!("--{BOUNDARY}--\r\n").into_bytes();
    let (status, _, body) = post(Some(ct.clone()), empty).await;
    assert_eq!(
        (status, code_of(&body)),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_FAILED".to_owned()
        )
    );
    let mut mixed = multipart("catatan", b"abc");
    mixed.truncate(mixed.len() - format!("--{BOUNDARY}--\r\n").len());
    mixed.extend_from_slice(&multipart("file", &png(12, 12)));
    let (status, _, _) = post(Some(ct.clone()), mixed).await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _, body) = post(Some(ct.clone()), b"bukan multipart".to_vec()).await;
    assert_eq!(
        (status, code_of(&body)),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_FAILED".to_owned()
        )
    );
    // Badan terpotong sebelum penutup multipart: pembacaan bagian gagal sebagai kolom `file`.
    let mut cut = multipart("file", &png(12, 12));
    cut.truncate(cut.len() - 40);
    let (status, _, body) = post(Some(ct.clone()), cut).await;
    assert_eq!(
        (status, code_of(&body)),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            "VALIDATION_FAILED".to_owned()
        )
    );
    let big = vec![0_u8; 5 * 1024 * 1024 + 4096];
    let (status, _, body) = post(Some(ct), multipart("file", &big)).await;
    assert_eq!(
        (status, code_of(&body)),
        (
            StatusCode::PAYLOAD_TOO_LARGE,
            "PAYLOAD_TOO_LARGE".to_owned()
        )
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc141_staff_reads_but_cannot_write_and_anonymous_is_rejected(pool: PgPool) {
    let w = world(pool);
    let _owner = w.signed_in("pemilik@contoh.com", Role::Owner).await;
    let staff = w.signed_in("staf@contoh.com", Role::Staff).await;
    let csrf = staff.csrf_token.expose();
    let id = "0193a1b2-0000-7000-8000-0000000000d1";
    let as_staff = |method: Method, path: String, body: Option<Value>| {
        let (w, staff) = (&w, &staff);
        async move {
            w.send(method, &path, Some(staff), Some(csrf), Some(ORIGIN), body)
                .await
        }
    };
    let (status, _, _) = as_staff(Method::GET, "/admin/products".into(), None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = as_staff(Method::GET, format!("/admin/products/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for (method, path) in [
        (Method::POST, "/admin/products".to_owned()),
        (Method::PATCH, format!("/admin/products/{id}")),
        (Method::DELETE, format!("/admin/products/{id}")),
    ] {
        let (status, _, body) = as_staff(method, path, Some(json!({}))).await;
        assert_eq!(
            (status, body["code"].clone()),
            (StatusCode::FORBIDDEN, json!("FORBIDDEN"))
        );
    }
    let ct = format!("multipart/form-data; boundary={BOUNDARY}");
    let (status, _, _) = w
        .send_raw(
            Method::POST,
            "/admin/uploads/images",
            Some(&staff),
            Some(&ct),
            multipart("file", &png(8, 8)),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    for (method, path) in [
        (Method::GET, "/admin/products"),
        (Method::POST, "/admin/products"),
        (Method::POST, "/admin/uploads/images"),
        (
            Method::GET,
            "/admin/uploads/images/0193a1b2-0000-7000-8000-0000000000f1",
        ),
    ] {
        let (status, _, _) = w.send(method, path, None, None, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn ready_fails_when_the_file_folder_is_not_writable(pool: PgPool) {
    let dir = tempfile::tempdir().unwrap();
    let ok = world_with(
        pool.clone(),
        Arc::new(file_store::LocalFileStore::new(dir.path())),
    );
    let (status, _, _) = ok
        .send_raw(Method::GET, "/ready", None, None, vec![], &[])
        .await;
    // `ready` ada di luar `/api/v1` dokumen; jalurnya `/api/v1/ready` (send_raw menambah awalan).
    assert_eq!(status, StatusCode::OK);

    // Akar berupa berkas biasa: tidak dapat dipakai sebagai folder.
    let file = dir.path().join("bukan-folder");
    std::fs::write(&file, b"x").unwrap();
    let broken = world_with(pool, Arc::new(file_store::LocalFileStore::new(&file)));
    let (status, _, _) = broken
        .send_raw(Method::GET, "/ready", None, None, vec![], &[])
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}
