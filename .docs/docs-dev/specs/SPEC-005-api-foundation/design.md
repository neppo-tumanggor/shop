# Design Document — SPEC-005 Fondasi API

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | 2026-12-20 | Neppo | Ditinjau |

## Overview

`app-api` dibagi menjadi pustaka dan binary tipis, seperti `app-worker`. Pustaka membentuk `Router` yang dapat diuji tanpa membuka port (`tower::ServiceExt::oneshot`). Semua rute bisnis didaftarkan lewat satu pembentuk OpenAPI (`utoipa-axum`), sehingga rute dan dokumentasinya lahir bersama. Di sekeliling rute ada **tumpukan middleware** yang menjamin tiga hal untuk setiap endpoint di masa depan: (1) setiap error berbentuk sama, (2) satu permintaan yang gagal, lambat, atau terlalu besar tidak mengganggu yang lain, dan (3) log memuat `request_id` tetapi tidak memuat data pribadi.

Kunci desainnya adalah **penormal error** sebagai lapisan terluar kedua: apa pun yang menghasilkan status 4xx/5xx tanpa badan Api_Error (batas ukuran, timeout, rute tidak ada, metode salah, panic) diubah menjadi Api_Error di satu tempat, sehingga Requirement 2.1 tidak bergantung pada kedisiplinan tiap middleware.

Memenuhi Requirement 1–9.

## Architecture

```
backend/crates/app-api/
├── Cargo.toml
└── src/
    ├── lib.rs            # build_router(AppState), with_middleware(Router), re-export
    ├── main.rs           # perintah `openapi`; selain itu: config → log → pool → serve → shutdown
    ├── config.rs         # ApiConfig::parse(env)                                         (Req 1)
    ├── db.rs             # pool API (max 10, acquire 3 s, statement_timeout 5 s)         (Req 1.5)
    ├── state.rs          # AppState { pool, clock, stats, lifecycle }
    ├── errors/
    │   ├── mod.rs        # ApiError, ErrorBody, From<DomainError>, IntoResponse          (Req 2)
    │   ├── catalog.rs    # kode → pesan Indonesia; pesan umum per ErrorKind
    │   └── normalize.rs  # penormal error (middleware)
    ├── extract.rs        # ApiJson, ApiQuery, ApiPath, trait Validate                    (Req 2.7, 2.8)
    ├── middleware/
    │   ├── request_id.rs # validasi/buat Request_Id, header respons                      (Req 4.1–4.2)
    │   ├── access_log.rs # span + log akhir tanpa PII                                    (Req 4.3–4.6)
    │   ├── headers.rs    # header keamanan, Cache-Control bawaan                         (Req 5)
    │   ├── panic.rs      # CatchPanicLayer → Api_Error 500                               (Req 3.1, 3.2)
    │   └── limits.rs     # timeout, batas badan, batas beban (shed), limits_for(route)   (Req 3.3–3.6)
    ├── stats.rs          # penghitung atomik + histogram + snapshot JSON                 (Req 6.5)
    ├── lifecycle.rs      # sinyal, flag shutdown, serve + grace 20 s                     (Req 7)
    ├── routes/
    │   ├── mod.rs        # api_router(): OpenApiRouter di bawah /api/v1
    │   ├── health.rs     # GET /health (terdokumentasi)
    │   └── internal.rs   # GET /api/v1/ready dan GET /internal/stats (tidak di OpenAPI)
    └── openapi.rs        # ApiDoc, komponen bersama, Modify (error standar), print      (Req 8)

backend/openapi.json      # hasil `cargo run -p app-api -- openapi`, di-commit
```

Urutan lapisan (terluar → terdalam), semuanya dipasang oleh `with_middleware`:

```
 permintaan ─► [1 request_id] ─► [2 normalisasi error] ─► [3 access_log (span)] ─► [4 header keamanan]
            ─► [5 catch panic] ─► [6 shed + batas beban] ─► [7 timeout] ─► [8 batas badan] ─► handler/rute
```

| # | Lapisan | Alasan urutan |
|---|---------|---------------|
| 1 | `request_id` | Terluar agar semua respons, termasuk dari lapisan lain, membawa ID |
| 2 | Penormal error | Menangkap semua status ≥ 400 tanpa badan Api_Error dari lapisan di dalamnya |
| 3 | `access_log` | Membuat span `request_id` yang dipakai semua log di dalamnya |
| 4 | Header keamanan | Berlaku untuk respons normal dan error |
| 5 | Catch panic | Di luar pembatas beban, sehingga panic apa pun menjadi 500 yang terlog |
| 6 | Shed | Menolak segera saat 256 permintaan sedang berjalan, tanpa antre |
| 7 | Timeout | Membatalkan handler yang melewati batas |
| 8 | Batas badan | Menolak sebelum handler menyentuh badan |

Posisi dalam peta: `../../module-map.md` 2.2 baris `app-api` (middleware `catch-panic`, `timeout`, `batas konkurensi`, `security headers`, `openapi`, `errors`); middleware `auth`, `CSRF`, dan `rate limit` ditambahkan spec berikutnya di antara lapisan 4 dan 5 tanpa mengubah urutan di atas.

## Components and Interfaces

### Dependensi

| Crate | Fitur | Alasan |
|-------|-------|--------|
| `shared-kernel`, `outbox` | — | Error dasar, `Clock`, paginasi; `outbox::queue_stats` |
| `axum` 0.8 | `json`, `query`, `tokio`, `http1`, `matched-path` | Server; tanpa HTTP/2 (di belakang Caddy lewat localhost) |
| `tower` 0.5, `tower-http` 0.6 | `catch-panic`, `set-header`, `sensitive-headers`; fitur lain bila perlu | Panic dan header; pengganti lain ditulis sendiri agar mudah diuji |
| `utoipa` 5, `utoipa-axum` 0.2 | `axum_extras`, `uuid`, `time` | OpenAPI dari kode (versi dikonfirmasi saat implementasi) |
| `serde`, `serde_json`, `uuid`, `time` | — | Badan, Request_Id (UUID v7), waktu |
| `http-body-util` | — | `Limited` untuk batas badan streaming |
| `tokio`, `tracing`, `tracing-subscriber`, `thiserror`, `sqlx` | seperti `app-worker` | Runtime, log, pool |

Tanpa `futures-util` langsung, tanpa `validator` (Keputusan terbuka 2), dan tanpa antarmuka Swagger UI (Req 8.6).

### C1. Konfigurasi dan startup: `config.rs`, `db.rs`, `main.rs` (Req 1)

```rust
pub struct ApiConfig { pub database_url: Secret /* tipe sendiri; Debug dan Display menyamarkan nilainya */, pub bind: SocketAddr }
impl ApiConfig {
    /// Murni: menerima pasangan kunci/nilai agar bisa diuji tanpa lingkungan nyata.
    pub fn parse(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError>;
}
```

- `bind` bawaan `127.0.0.1:8080`. Bila bukan loopback dan `API_ALLOW_PUBLIC_BIND != "1"` → `ConfigError::PublicBindRefused` (pesan merujuk ADR-012).
- `db::connect(&ApiConfig)`: `PgPoolOptions` (`max_connections(10)`, `acquire_timeout(3 s)`, `after_connect` menjalankan `SET statement_timeout = '5s'`), lalu `SELECT 1`. Pesan error menyamarkan kata sandi pada URL.
- `main.rs`: bila argumen pertama `openapi` → cetak dokumen lalu keluar tanpa konfigurasi atau database. Selain itu: urutan config → log → pool → penangan sinyal → `serve`. Kode keluar bukan nol untuk setiap kegagalan startup.
- Pool ini sengaja tidak dibagi dengan worker (bulkhead). Kode pembuatan pool mirip `app-worker/db.rs`; duplikasi kecil diterima sampai ada alasan membuat crate bersama.

### C2. Error: `errors/` (Req 2)

```rust
pub struct ApiError { status: StatusCode, code: &'static str, message: &'static str,
                      fields: Vec<FieldError>, retry_after: Option<u32> }

#[derive(Serialize, ToSchema)] pub struct ErrorBody { pub code: String, pub message: String, pub details: Option<ErrorDetails> }
#[derive(Serialize, ToSchema)] pub struct ErrorDetails { pub fields: Vec<FieldErrorBody> }
#[derive(Serialize, ToSchema)] pub struct FieldErrorBody { pub field: String, pub code: String }

impl<E: DomainError> From<E> for ApiError { /* status dari kind(), message dari katalog */ }
impl From<ValidationError> for ApiError { /* 422 + fields */ }
impl IntoResponse for ApiError { /* JSON + Retry-After bila ada */ }
pub fn status_for(kind: ErrorKind) -> StatusCode;   // fungsi murni (P3)
```

| `ErrorKind` | Status | Catatan |
|-------------|--------|---------|
| `Validation` | 422 | `details.fields` bila ada |
| `NotFound` | 404 | |
| `Conflict` | 409 | stok habis, transisi tidak sah |
| `Unauthorized` | 401 | |
| `Forbidden` | 403 | |
| `RateLimited` | 429 | `Retry-After` wajib |
| `Internal` | 500 | badan selalu `INTERNAL_ERROR`, tanpa detail |

Kode umum di luar `DomainError` (dihasilkan Api sendiri): `VALIDATION_FAILED` 422, `INVALID_JSON` 400, `NOT_FOUND` 404, `METHOD_NOT_ALLOWED` 405, `PAYLOAD_TOO_LARGE` 413, `UNSUPPORTED_MEDIA_TYPE` 415, `REQUEST_TIMEOUT` 504, `SERVICE_OVERLOADED` 503, `NOT_READY` 503, `INTERNAL_ERROR` 500.

**Katalog pesan** (`catalog.rs`): `fn message(code: &str, kind: ErrorKind) -> &'static str` memakai tabel `kode → kalimat Indonesia`; bila kode tidak ada, pesan umum per jenis (mis. `Conflict` → "Permintaan bertentangan dengan keadaan saat ini."). Setiap spec konteks menambah barisnya saat memperkenalkan kode baru; uji memastikan semua entri tidak kosong, berakhir titik, dan tanpa tanda kurung kurawal (placeholder tidak dipakai di v1.0). Pesan tidak memuat data pengguna.

**Penormal error** (`normalize.rs`): middleware `from_fn` yang, bila status ≥ 400 dan `Content-Type` bukan `application/json`, mengganti badan dengan Api_Error yang diturunkan dari status (404 → `NOT_FOUND`, 405 → `METHOD_NOT_ALLOWED`, 413 → `PAYLOAD_TOO_LARGE`, 415 → `UNSUPPORTED_MEDIA_TYPE`, 504 → `REQUEST_TIMEOUT`, 503 → `SERVICE_OVERLOADED` atau `NOT_READY` menurut penanda internal pada respons, 4xx lain → `VALIDATION_FAILED`, 5xx lain → `INTERNAL_ERROR`), mempertahankan header `Retry-After`. Handler yang sudah mengembalikan Api_Error tidak disentuh.

### C3. Ekstraktor: `extract.rs` (Req 2.7, 2.8)

```rust
pub trait Validate { fn validate(&self) -> Result<(), ValidationError> { Ok(()) } }

pub struct ApiJson<T>(pub T);   // T: DeserializeOwned + Validate; kolom tak dikenal ditolak (serde deny_unknown_fields di tipe masukan)
pub struct ApiQuery<T>(pub T);
pub struct ApiPath<T>(pub T);
```

Pemetaan penolakan: sintaks JSON rusak → 400 `INVALID_JSON`; tipe/kolom salah atau `validate` gagal → 422 `VALIDATION_FAILED` dengan `fields` (nama kolom dari `serde_path_to_error`, tanpa nilai); `Content-Type` bukan JSON → 415; `LengthLimitError` dari `Limited` → 413; parameter jalur/kueri tak valid → 422. Nama kolom yang dilaporkan dipetakan dari nama JSON, tidak pernah memuat nilai masukan.

### C4. Request_Id dan log: `middleware/request_id.rs`, `access_log.rs` (Req 4)

```rust
pub fn accept_request_id(incoming: Option<&str>) -> RequestId;   // murni: cocok ^[A-Za-z0-9_-]{8,64}$ → dipakai; selain itu UUID v7 baru
```

- Request_Id disimpan sebagai extension permintaan dan ditulis ke header respons `X-Request-Id` di jalur sukses maupun gagal (termasuk respons panic).
- `access_log`: `tracing::info_span!("request", request_id = %id)` membungkus sisa tumpukan. Satu baris akhir `info` (`method`, `route`, `status`, `duration_ms`). `route` dari `MatchedPath` (templat), atau `unmatched`. Kueri, parameter jalur, header `Cookie`/`Set-Cookie`/`Authorization`, dan badan **tidak pernah** diteruskan ke `tracing`; header sensitif juga ditandai dengan `SetSensitiveHeadersLayer` agar pustaka lain tidak mencatatnya.
- Pembatalan oleh klien (future dijatuhkan) ditandai di log `debug`, bukan `error` (Req 3.6).

### C5. Header: `middleware/headers.rs` (Req 5)

Menambahkan `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, `Content-Security-Policy: default-src 'none'; frame-ancestors 'none'`, dan `Cache-Control: no-store` hanya bila belum ada (`if_not_present`). Tidak menambah `Server`/`X-Powered-By`, dan tidak ada lapisan CORS. HSTS dan CSP halaman diurus Caddy dan Next.js (`../../sad.md` 8.4).

### C6. Isolasi per permintaan: `middleware/panic.rs`, `limits.rs` (Req 3)

```rust
pub struct Limits { pub timeout: Duration, pub max_body: usize }
pub const DEFAULT_LIMITS: Limits = Limits { timeout: 10 s, max_body: 1 MiB };
pub const UPLOAD_LIMITS:  Limits = Limits { timeout: 60 s, max_body: 6 MiB };
pub const UPLOAD_ROUTES: &[&str] = &[];                       // spec unggahan menambah templatnya
pub const MAX_IN_FLIGHT: usize = 256;
pub fn limits_for(route_template: &str) -> Limits;           // murni (P5)
```

- **Panic**: `CatchPanicLayer::custom(fn)`; fungsi mengubah panic menjadi Api_Error 500 `INTERNAL_ERROR`, menaikkan `stats.panics`, dan menulis `error!` dengan pesan panic dipotong 200 karakter di dalam span permintaan (jadi memuat `request_id`).
- **Shed + beban**: `Semaphore` 256 izin dengan `try_acquire`; gagal → 503 `SERVICE_OVERLOADED` + `Retry-After: 1`, `stats.shed += 1`, handler tidak dipanggil. Izin dilepas saat respons selesai dibuat (guard `Drop`), termasuk saat panic atau pembatalan.
- **Timeout**: `tokio::time::timeout(limit, next.run(req))` memakai `limits_for(route)`; terlampaui → handler dibatalkan (future dijatuhkan) dan respons 504 `REQUEST_TIMEOUT`, `stats.timeouts += 1`. Batas ini melengkapi `statement_timeout` 5 detik di pool.
- **Badan**: bila `Content-Length` > `max_body` → 413 langsung; selain itu badan dibungkus `http_body_util::Limited` sehingga badan chunked ikut terpotong dan memunculkan 413 lewat ekstraktor.

Angka ini adalah konstanta kode, ditinjau lagi setelah uji beban k6 (SPEC-013).

### C7. `health`, `ready`, dan statistik: `routes/`, `stats.rs`, `lifecycle.rs` (Req 6, 7)

| Rute | Terdokumentasi | Perilaku |
|------|----------------|----------|
| `GET /api/v1/health` | Ya (`getHealth`, `x-permission: public`) | 200 `{"status":"ok"}`; tidak menyentuh database |
| `GET /api/v1/ready` | Tidak | 200 `{"status":"ready"}` bila `lifecycle` tidak sedang berhenti dan `SELECT 1` selesai ≤ 1 detik; selain itu 503 `NOT_READY` |
| `GET /internal/stats` | Tidak | JSON `StatsSnapshot` |

```rust
pub struct StatsSnapshot {
    pub requests: ClassCounts /* c2xx, c3xx, c4xx, c5xx */, pub in_flight: u64,
    pub panics: u64, pub timeouts: u64, pub shed: u64,
    pub duration_ms_buckets: [u64; 9] /* ≤5, ≤10, ≤20, ≤50, ≤100, ≤250, ≤500, ≤1000, >1000 */,
    pub pool: PoolStats /* size, idle */, pub outbox: OutboxStats /* waiting, oldest_waiting_age_s, dead, leased */,
}
```

Penghitung berupa `AtomicU64` dengan `Ordering::Relaxed`. Rute `/internal/stats` dan `/api/v1/ready` **harus diblokir Caddy** dari internet; ini ditambahkan sebagai persyaratan SPEC-040 (Caddyfile) dan juga dilindungi bind loopback. Karena `ready` membuka status database, ia tidak boleh membocorkan detail koneksi dalam pesan error.

Shutdown (`lifecycle.rs`): `Lifecycle { shutting_down: AtomicBool }`. `serve` memakai `axum::serve(listener, app).with_graceful_shutdown(signal)`; sinyal (SIGTERM/SIGINT; di Windows Ctrl+C) lebih dulu membalik flag sehingga `ready` langsung 503, lalu axum berhenti menerima koneksi dan menunggu yang berjalan. Seluruh `serve` dibungkus `tokio::time::timeout(20 s)` untuk grace; kode keluar 0 bila selesai tepat waktu. Penangan sinyal dipasang sebelum `listener` menyatakan siap (pola `StopSignals::install` di `app-worker`).

### C8. OpenAPI: `openapi.rs`, `routes/mod.rs`, CI (Req 8, 9)

```rust
#[derive(OpenApi)]
#[openapi(info(title = "Toko Online API", version = env!("CARGO_PKG_VERSION")),
          servers((url = "/api/v1")), components(schemas(ErrorBody, ErrorDetails, FieldErrorBody /*, PageRequest, Page… */)),
          modifiers(&StandardErrors, &PermissionExtension))]
struct ApiDoc;

pub fn api_router() -> OpenApiRouter<AppState>;   // OpenApiRouter::with_openapi(ApiDoc::openapi()).routes(routes!(health))
pub fn openapi_json() -> String;                  // to_pretty_json, kunci terurut
```

- Semua rute bisnis **hanya** didaftarkan lewat `OpenApiRouter::routes(routes!(…))`. Uji arsitektur menambah aturan: `.route(` mentah di `crates/app-api/src` hanya boleh muncul di `routes/internal.rs` (daftar izin), sehingga rute tak terdokumentasi tidak bisa lolos.
- `StandardErrors` (`utoipa::Modify`) menambahkan respons `400`, `422`, `429`, `500`, `503` berisi `ErrorBody` ke setiap operasi; endpoint menambah `401`, `403`, `404`, `409` sesuai kebutuhan.
- `x-permission`: nilai `public`, `customer`, `order-token`, atau nama `Permission` admin. Diisi dengan atribut `extensions` pada `#[utoipa::path]` bila tersedia di versi `utoipa` yang terpasang; bila tidak, dengan `Modify` yang membaca tabel `operationId → izin` yang juga dipakai Doc_Lint. Dikonfirmasi saat implementasi (tugas 8.2).
- **Doc_Lint** (uji di `app-api`): untuk setiap operasi di dokumen: `operationId` unik dan `lowerCamelCase`; `tags` tidak kosong; `summary` tidak kosong; ada respons 2xx dengan `example`/`examples`; respons error standar ada; `x-permission` ada, dan bila bukan `public` ada respons 401 dan 403 (kecuali `order-token`: 404).
- **Determinisme**: dokumen dibentuk dari `BTreeMap` (urutan kunci tetap); `app-api openapi` mencetak JSON berindentasi dua spasi dan baris baru di akhir.
- **CI** — job `gate-openapi` diaktifkan: `cargo run -p app-api -- openapi > /tmp/openapi.json`, `diff` dengan `backend/openapi.json` (gagal bila berbeda, dengan petunjuk perintah regenerasi), menjalankan Doc_Lint (`cargo nextest run -p app-api doc_lint`), dan memvalidasi dokumen terhadap skema OpenAPI 3.1 dengan alat pemvalidasi di Node (`@redocly/cli lint`, versi dikunci lewat pnpm di `tools/`). Pemeriksaan sisi frontend (tipe TypeScript hasil generate sama dengan dokumen) ditambahkan di SPEC-007.

## Data Models

Tidak ada tabel dan tidak ada migrasi. `GET /ready` memakai `SELECT 1`; `Stats_Endpoint` membaca `outbox_events` hanya lewat `outbox::queue_stats`.

## Correctness Properties

- **P1 — Isolasi permintaan (Req 3.1, 3.2):** Untuk setiap kumpulan N permintaan bersamaan dengan himpunan bagian acak yang panic, melewati batas waktu, atau mengembalikan error, setiap permintaan di luar himpunan itu menerima status dan badan yang sama seperti bila dijalankan sendirian.
- **P2 — Format error seragam (Req 2.1, 2.6):** Untuk setiap respons dengan status ≥ 400 dari rute mana pun (handler, ekstraktor, middleware, rute tidak ada, metode salah, panic), badan adalah JSON `{code, message, details}` dengan `code` `SCREAMING_SNAKE_CASE`, `message` tidak kosong, dan untuk status ≥ 500 tidak memuat teks panic, SQL, atau jejak tumpukan.
- **P3 — Pemetaan status (Req 2.2):** `status_for` adalah fungsi total atas `ErrorKind` dan menghasilkan tepat tabel di C2; untuk `RateLimited` respons selalu memuat `Retry-After`.
- **P4 — Request_Id (Req 4.1, 4.2):** Untuk setiap nilai header `X-Request-Id` (termasuk kosong, Unicode, panjang 10.000, dan berisi baris baru), respons memuat tepat satu `X-Request-Id`; nilainya sama dengan masukan bila dan hanya bila masukan cocok `^[A-Za-z0-9_-]{8,64}$`, selain itu berupa UUID v7 valid.
- **P5 — Batas badan (Req 3.5):** Untuk setiap panjang badan L dan templat rute, handler dipanggil hanya bila `L ≤ limits_for(rute).max_body`; selain itu respons 413 dan handler tidak berjalan.
- **P6 — Batas beban (Req 3.4):** Untuk setiap pola kedatangan permintaan lambat, jumlah handler yang berjalan bersamaan tidak pernah melebihi 256, dan setiap permintaan di atas batas menerima 503 `SERVICE_OVERLOADED` tanpa memanggil handler.
- **P7 — Kesiapan saat shutdown (Req 6.4, 7.1):** Setelah shutdown dimulai, setiap `ready` mengembalikan 503, `health` tetap 200, dan permintaan yang sudah berjalan sebelum shutdown selesai dengan hasil normalnya selama dalam grace.
- **P8 — Kelengkapan dokumentasi (Req 8.1, 8.4):** Untuk setiap path di OpenAPI_Doc, setiap operasi lulus Doc_Lint; dan setiap rute yang terdaftar di Router adalah rute di OpenAPI_Doc atau salah satu dari daftar izin internal (`/api/v1/ready`, `/internal/stats`).
- **P9 — Kebersihan log (Req 4.4, 4.5):** Untuk setiap permintaan yang jalur, kueri, `Cookie`, `Authorization`, dan badannya memuat string sentinel acak, tidak ada baris log (semua level) yang memuat sentinel itu, dan baris akhir memuat templat rute, bukan jalur sebenarnya.
- **P10 — Determinisme dokumen (Req 8.2):** Menghasilkan OpenAPI_Doc dua kali, dalam proses berbeda, menghasilkan byte yang identik, dan `backend/openapi.json` sama dengan hasilnya.
- **P11 — Validasi konfigurasi (Req 1.2–1.4):** Untuk setiap peta lingkungan acak, `ApiConfig::parse` tidak pernah panic; bila berhasil maka `bind` loopback atau `API_ALLOW_PUBLIC_BIND=1`; pesan error tidak pernah memuat nilai `DATABASE_URL`.

P3, P4, P5, P11 diuji murni dengan `proptest`; P1, P2, P6, P7, P9 dengan `Router` dan `oneshot` (waktu virtual); P8, P10 sebagai uji CI.

## Error Handling

| Situasi | Perilaku | Kode / status |
|---------|----------|---------------|
| Handler panic | `CatchPanicLayer` → Api_Error, log `error` dengan `request_id`, hitung panic | 500 `INTERNAL_ERROR` |
| Handler melewati batas waktu | Handler dibatalkan | 504 `REQUEST_TIMEOUT` |
| Beban penuh (256) | Ditolak sebelum handler | 503 `SERVICE_OVERLOADED` + `Retry-After: 1` |
| Badan terlalu besar | Ditolak sebelum/selama pembacaan | 413 `PAYLOAD_TOO_LARGE` |
| JSON rusak / kolom salah / tipe konten salah | Ekstraktor | 400 `INVALID_JSON` / 422 `VALIDATION_FAILED` / 415 |
| Rute atau metode tidak ada | Penormal error | 404 `NOT_FOUND` / 405 `METHOD_NOT_ALLOWED` |
| `DomainError` dari use case | `From` ke Api_Error sesuai `ErrorKind` | sesuai tabel C2 |
| Database mati saat `ready` | Pemeriksaan ≤ 1 detik | 503 `NOT_READY` |
| Database mati saat handler | Error `sqlx` dipetakan oleh crate domain ke `Internal` | 500 `INTERNAL_ERROR` (tanpa detail) |
| Konfigurasi salah saat startup | Keluar kode ≠ 0, pesan tanpa rahasia | — |
| Klien memutus koneksi | Handler dibatalkan, log `debug` | — |

Setiap respons error membawa `X-Request-Id`. Detail penyebab hanya ada di log dengan `request_id` yang sama.

## Testing Strategy

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-029 | (dari `05-rencana-uji.md`) Panic di satu handler uji sambil 100 permintaan lain berjalan; P1 | Integrasi (ketahanan) | Req 3.1, 3.2, 9.2 |
| TC-068 | P2, P3: pemetaan `ErrorKind` → status, bentuk badan, 500 tanpa detail, katalog pesan, `Retry-After` pada 429 | Unit (PBT) + integrasi | Req 2.1–2.6 |
| TC-069 | Ekstraktor: JSON rusak (400), tipe salah dan kolom tak dikenal (422), tipe konten (415), badan > batas (413, handler tak dipanggil), rute tak ada (404), metode salah (405); semuanya Api_Error | Integrasi | Req 2.7, 2.8, 3.5, 5.4 |
| TC-070 | P4, P9: `X-Request-Id` valid dipakai ulang, tidak valid diganti; `request_id` di semua log; sentinel di jalur, kueri, Cookie, Authorization, dan badan tidak muncul di log; templat rute di log | Integrasi (tangkap keluaran `tracing`) | Req 4 |
| TC-071 | P5, P6: timeout dengan waktu virtual (504, handler dibatalkan), 300 permintaan lambat bersamaan (maks 256 berjalan, sisanya 503), batas badan per rute, statistik `timeouts`/`shed` benar | Integrasi (waktu virtual) | Req 3.3–3.6 |
| TC-072 | `health` dan `ready` normal; database dimatikan → 503 ≤ 1 s; setelah sinyal shutdown `ready` 503 tetapi permintaan yang berjalan selesai; kode keluar 0 | Integrasi (PostgreSQL + proses) | Req 6.1–6.4, 7 |
| TC-073 | Header keamanan ada di respons sukses dan error; `Cache-Control` bawaan tidak menimpa yang diset handler; tidak ada `Server`, `X-Powered-By`, atau header CORS; jalur di luar `/api/v1` → 404 | Integrasi | Req 5 |
| TC-074 | `gate-openapi`: Doc_Lint (P8), determinisme (P10), `backend/openapi.json` mutakhir, validasi skema OpenAPI 3.1; `/internal/*` dan `ready` tidak ada di dokumen; tak ada `.route(` mentah di luar daftar izin | CI | Req 6.6, 8, 9.1 |
| TC-075 | Startup: tanpa `DATABASE_URL`, URL salah, database mati, bind publik tanpa izin → kode ≠ 0 dan pesan tanpa kata sandi; P11 | Unit (PBT) + integrasi (proses) | Req 1 |
| TC-076 | Statistik: hitungan kelas status, `in_flight`, panic, histogram, pool, dan antrean outbox benar setelah lalu lintas uji; `/internal/stats` tanpa data pribadi | Integrasi | Req 6.5, 6.7 |
| TC-077 | Cakupan ≥ 90 % dan skor mutasi ≥ 80 % pada `errors`, `request_id`, `limits`; semua item publik berdokumen | CI | Req 9.4, 9.5 |

Uji integrasi memakai `Router` dan `tower::ServiceExt::oneshot` dengan rute uji tambahan yang digabung **di dalam uji** (`with_middleware(api_router.merge(test_routes))`), jadi tidak ada rute atau fitur uji di binary produksi. Uji yang butuh database memakai `#[sqlx::test]`; waktu virtual lewat `tokio::time::pause`.

## Keputusan terbuka

Harus dijawab sebelum status **Disetujui**:

1. **ADR-012 dan ADR-013** masih berstatus Diusulkan di `../../sad.md` 9. ADR-012: Next.js memanggil API lewat localhost, tidak lewat internet (dasar bind loopback dan jalur `/internal`). ADR-013: OpenAPI dihasilkan dari kode Rust dan klien TypeScript dihasilkan otomatis (dasar Requirement 8). Usulan: **setujui keduanya** dan catat resminya di `../../../04-arsitektur.md` bagian 5, seperti ADR-009 dan ADR-010.
2. **Validasi masukan.** `../../sad.md` 8.5 menyebut crate `validator`. Usulan: **tidak memakainya**; setiap tipe masukan mengimplementasikan trait `Validate` kecil yang mengembalikan `ValidationError` dari `shared-kernel`, sama dengan validasi domain, sehingga kode kolom dan format error satu sumber dan tidak ada dependensi tambahan. SAD diperbarui saat spec ini disetujui.
3. **Format statistik internal.** Usulan: **JSON sederhana** di `/internal/stats` (dibaca skrip pemantauan di VPS dan SPEC-040). Format Prometheus ditunda sampai ada kebutuhan pemantauan terpusat; menambahnya nanti tidak mengubah penghitungnya.
4. **Angka batas.** Timeout 10 detik (60 detik unggahan), badan 1 MiB (6 MiB unggahan), 256 permintaan bersamaan, pool 10 koneksi, `statement_timeout` 5 detik, grace 20 detik. Usulan: **pakai angka itu sebagai konstanta kode**, lalu tinjau setelah uji beban k6 (SPEC-013, Q-02 dan Q-07). Mengubahnya cukup lewat satu PR kecil dan spec ini diperbarui.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
