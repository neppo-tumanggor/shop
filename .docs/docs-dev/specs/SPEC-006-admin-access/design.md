# Design Document — SPEC-006 Akses admin

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-21 | Neppo | Disetujui |

## Overview

`domain-admin-access` menyimpan semua aturan identitas admin, dipisah dua: **domain murni** (peran, izin, kebijakan kata sandi, TOTP, aturan sesi dan penguncian, invarian "minimal satu Pemilik") dan **infrastruktur** (SQLx, Argon2, AES-GCM). `app-api` hanya menjembatani HTTP: membaca cookie dan header, memanggil use case, menulis cookie. Dua keputusan desain menjaga keamanan tanpa bergantung pada kedisiplinan:

1. **Satu pintu untuk rute admin.** Rute admin hanya dibuat lewat `admin_route(permission, …)` yang sekaligus memasang lapisan autentikasi dan izin serta menulis `x-permission` di OpenAPI. Izin yang diperiksa dan izin yang didokumentasikan adalah satu nilai yang sama, jadi tidak ada rute admin yang bisa lupa dijaga (RISK-005).
2. **Semua rahasia dalam bentuk yang tidak bisa dibaca ulang.** Kata sandi di-hash Argon2id; token sesi, challenge, dan CSRF hanya hash-nya (SHA-256) yang disimpan; rahasia TOTP terenkripsi AES-256-GCM. Pencurian salinan database tidak memberi sesi aktif.

Memenuhi Requirement 1–13.

## Architecture

```
backend/crates/domain-admin-access/src/
├── lib.rs                  # hanya re-export: Permission, Role, Principal, AdminAccess, error, use case
├── domain/                 # murni, tanpa sqlx/axum/tokio I/O
│   ├── role.rs             # Role, Permission, permissions_of(role)                     (Req 2)
│   ├── password.rs         # PasswordPolicy::check, daftar kata sandi umum, NFKC        (Req 3.2, 3.3)
│   ├── totp.rs             # hotp/totp RFC 4226/6238, TotpVerifier (±1, anti-ulang)      (Req 4.6)
│   ├── session.rs          # aturan kedaluwarsa & pembaruan aktif                        (Req 5.3, 5.4)
│   ├── throttle.rs         # ThrottlePolicy: kegagalan → kunci; jendela IP                (Req 7)
│   ├── admin_user.rs       # AdminUser, invarian Pemilik terakhir, perubahan peran        (Req 9)
│   └── events.rs           # payload event dan penyamaran email                           (Req 11)
├── application/            # use case; menerima trait repositori dan Clock
│   ├── login.rs            # Login, EnrollTotp, VerifyTotp, Logout                        (Req 4, 5)
│   ├── session.rs          # Authenticate (cookie → Principal)                            (Req 5, 6, 8)
│   ├── users.rs            # List/Create/Update/Deactivate/ResetTotp                      (Req 9)
│   ├── profile.rs          # ChangePassword, Me                                           (Req 10)
│   └── maintenance.rs      # purge_expired                                                (Req 12.2)
└── infrastructure/
    ├── repo.rs             # repositori SQLx (query! terperiksa)                          (Req 12.1)
    ├── password_hasher.rs  # Argon2id + spawn_blocking + semafor 2                        (Req 3)
    └── secret_box.rs       # AES-256-GCM (lihat Keputusan terbuka 3)                      (Req 4.10)

backend/crates/app-api/src/
├── auth/
│   ├── layer.rs            # AuthLayer: cookie → Principal, CSRF, Origin, must_change_password   (Req 5–6, 10.2)
│   ├── permission.rs       # RequirePermission(Permission)                                         (Req 8)
│   ├── cookie.rs           # bangun & baca cookie sesi                                             (Req 5.2)
│   └── client_ip.rs        # IP klien dari peer dan X-Real-IP                                      (Req 7.5)
├── routes/admin_auth.rs    # login, totp, totp/enroll, logout
├── routes/admin_users.rs   # /admin/users, /admin/roles, /admin/me, /admin/me/password
└── routes/admin_route.rs   # admin_route(permission, …)                                            (Req 8.1)

backend/crates/app-cli/src/create_owner.rs     # create-owner                                       (Req 12.4)
backend/crates/app-worker/src/jobs/admin_cleanup.rs   # cleanup_admin_sessions                      (Req 12.2)
backend/migrations/<stempel>_admin_create_tables.sql
```

Alur login penuh:

```
 POST /admin/auth/login {email, password}
   ├─ IP throttle (20/10 menit)? ──► 429
   ├─ key throttle terkunci? ──► 429                         (tanpa memeriksa kata sandi)
   ├─ verifikasi hash (atau hash dummy)                      ──► gagal: catat kegagalan + event AdminGagalMasuk → 401 seragam
   └─ buat Challenge ──► {mfa_token, totp_enrolled, must_change_password}
 [belum 2FA]  POST /admin/auth/totp/enroll {mfa_token} ──► {secret, otpauth_uri}    (rahasia status "menunggu")
 POST /admin/auth/totp {mfa_token, code}
   ├─ Challenge sah & percobaan < 5? kode cocok (±1) & langkah > langkah terakhir?
   ├─ gagal ──► tambah percobaan + Throttle ──► 401 AUTH_INVALID_CODE
   └─ sukses: Session baru + CSRF; aktifkan 2FA (jika menunggu); event AdminMasuk; Set-Cookie; ──► {principal, csrf_token}
 Permintaan berikutnya: Cookie → AuthLayer → Principal → RequirePermission → handler
```

Posisi dalam peta: R15 (`authenticate`, `authorize`), `../../module-map.md` 2.2 baris `domain-admin-access`, dan rute admin 2.3. **Perubahan pada dokumen lain** (dikerjakan saat spec ini disetujui): `module-map.md` tidak lagi menyebut tabel `admin_roles` (peran tetap di kode) dan menambah `admin_challenges`, `admin_login_throttle`; `context-map.md` 5.1 menambah `app-worker → domain-admin-access` (job pembersihan sudah ada di `module-map.md` 2.4) dan katalog event (Data Models).

## Components and Interfaces

### Dependensi (Req 1)

| Crate | Fitur | Dipakai di | Alasan |
|-------|-------|------------|--------|
| `shared-kernel`, `outbox` | — | semua | ID, `Clock`, error, `write_event` |
| `argon2` | `std` | infrastruktur | Argon2id (RustCrypto) |
| `hmac`, `sha1`, `sha2` | — | domain | HMAC-SHA1 untuk TOTP (RFC 6238), SHA-256 untuk hash token |
| `subtle` | — | domain | Perbandingan waktu-konstan |
| `getrandom` | — | infrastruktur | Acak dari OS untuk token, salt, rahasia |
| `aes-gcm` | — | infrastruktur | Enkripsi rahasia TOTP |
| `data-encoding` | — | domain | Base32 (rahasia TOTP) dan base64url (token) |
| `unicode-normalization` | — | domain | NFKC untuk kata sandi |
| `sqlx`, `tokio`, `tracing`, `thiserror`, `serde` | seperti crate lain | infrastruktur/aplikasi | Akses DB, `spawn_blocking`, log |

TOTP ditulis sendiri (±40 baris di atas `hmac` dan `sha1`) dan dibuktikan dengan vektor RFC 6238; tidak memakai crate TOTP lengkap yang menarik dependensi tambahan (Keputusan terbuka 4). Versi dikonfirmasi saat implementasi. Uji arsitektur SPEC-001/002 diperbarui: daftar izin dependensi `domain-admin-access` di atas, dan `app-worker → domain-admin-access`.

### C1. Peran dan izin: `domain/role.rs` (Req 2)

```rust
pub enum Role { Owner, Admin, Staff }

#[non_exhaustive]
pub enum Permission {
    OrdersRead, OrdersProcess, OrdersConfirmPayment, OrdersCancel,
    ProductsRead, ProductsWrite, CustomersRead,
    CouponsRead, CouponsWrite, DashboardRead, ReportsRead,
    SettingsShipping, SettingsStore, SettingsTheme, SettingsPayment, SettingsSmtp,
    UsersManage, AuditRead,
}
impl Permission { pub fn name(self) -> &'static str; pub fn parse(&str) -> Option<Self>; pub const ALL: &'static [Permission]; }

pub fn permissions_of(role: Role) -> &'static [Permission];      // total atas Role
pub struct Principal { pub id: AdminUserId, pub name: String, pub email: String, pub role: Role, pub must_change_password: bool }
pub fn authorize(principal: &Principal, permission: Permission) -> Result<(), AccessError>;   // FORBIDDEN
```

**Matriks izin awal** (✓ = diberikan):

| Permission | Pemilik | Admin | Staf | Dipakai oleh |
|------------|:-------:|:-----:|:----:|--------------|
| `OrdersRead` | ✓ | ✓ | ✓ | lihat pesanan |
| `OrdersProcess` (isi ongkir, kirim, selesai) | ✓ | ✓ | ✓ | proses pesanan |
| `OrdersConfirmPayment` (konfirmasi dan tolak bukti bayar) | ✓ | ✓ | — | BR-005 |
| `OrdersCancel` | ✓ | ✓ | — | batalkan pesanan |
| `ProductsRead` | ✓ | ✓ | ✓ | lihat produk |
| `ProductsWrite` (tambah, ubah, hapus, stok) | ✓ | ✓ | — | kelola produk |
| `CustomersRead` | ✓ | ✓ | ✓ | daftar pelanggan |
| `CouponsRead`, `CouponsWrite` | ✓ | ✓ | — | kupon |
| `DashboardRead` | ✓ | ✓ | ✓ | dasbor |
| `ReportsRead` | ✓ | ✓ | — | laporan |
| `SettingsShipping` | ✓ | ✓ | — | tarif ongkir |
| `SettingsStore`, `SettingsTheme`, `SettingsPayment`, `SettingsSmtp` | ✓ | — | — | pengaturan toko (Pemilik) |
| `UsersManage` | ✓ | — | — | pengguna admin |
| `AuditRead` | ✓ | — | — | log audit |

`#[non_exhaustive]` dan uji kelengkapan: setiap Permission harus muncul pada `Owner`, dan matriks diuji terhadap tabel di atas (P1). Penambahan Permission baru oleh spec berikutnya mewajibkan perubahan matriks di crate ini, sehingga selalu ditinjau.

### C2. Kata sandi: `domain/password.rs`, `infrastructure/password_hasher.rs` (Req 3)

```rust
pub struct PasswordPolicy;
impl PasswordPolicy { pub fn check(candidate: &str, email: &str, name: &str) -> Result<(), PasswordError>; }  // PASSWORD_WEAK + aturan
pub struct PasswordHash(String);                         // format PHC; Debug disamarkan

pub trait PasswordHasher: Send + Sync {
    async fn hash(&self, password: &str) -> Result<PasswordHash, AccessError>;
    async fn verify(&self, password: &str, hash: &PasswordHash) -> Result<Verification, AccessError>;   // Ok | OkNeedsRehash | Mismatch
    async fn dummy_verify(&self, password: &str);        // untuk email tak dikenal
}
```

- Argon2id `m = 19.456 KiB (19 MiB)`, `t = 2`, `p = 1` (nilai minimum rekomendasi OWASP; dinaikkan bila uji beban VPS menunjukkan ruang); parameter disimpan dalam hash PHC sehingga rehash bisa mendeteksi yang lama.
- Pekerjaan berjalan di `spawn_blocking` dengan `Semaphore(2)` lewat `try_acquire`: tidak ada antrean tanpa batas; penuh → `SERVICE_OVERLOADED` (503). Memori puncak ±40 MiB, dalam anggaran `app-api` (`../../sad.md` 7.2, ruang dari 30–80 MB perlu diukur, Risiko 1).
- NFKC dilakukan sebelum hash dan verifikasi. Panjang dihitung dalam titik kode setelah NFKC.
- Daftar kata sandi umum: 1.000 entri di berkas yang dikompilasi (`include_str!`), dibandingkan setelah huruf kecil dan NFKC.
- `dummy_verify` memverifikasi terhadap hash tetap dengan parameter yang sama (dibuat sekali saat startup).

### C3. TOTP: `domain/totp.rs` (Req 4.6)

```rust
pub const STEP: u64 = 30;  pub const DIGITS: u32 = 6;
pub fn totp_at(secret: &[u8], unix_time: u64) -> u32;                // HMAC-SHA1, truncation RFC 4226
pub struct Accepted { pub step: u64 }
pub fn verify(secret: &[u8], code: &str, now: u64, last_step: Option<u64>) -> Option<Accepted>;
// periksa langkah now/30 − 1 ..= +1; kode harus 6 digit angka; langkah harus > last_step; perbandingan waktu-konstan
pub fn otpauth_uri(issuer: &str, account: &str, secret_b32: &str) -> String;
pub fn generate_secret() -> [u8; 20];                                // 160-bit dari getrandom
```

`last_step` disimpan per akun (`totp_last_step`) dan diperbarui dengan `UPDATE … WHERE totp_last_step < $step` (satu pernyataan atomik), sehingga dua permintaan serentak dengan kode sama tidak keduanya lolos.

### C4. Sesi, Challenge, dan cookie (Req 4, 5, 6)

```rust
pub struct SessionConfig { idle: Duration /*8 jam*/, absolute: Duration /*24 jam*/, touch_every: Duration /*60 s*/, max_per_user: usize /*5*/ }
pub fn is_expired(created_at: Timestamp, last_seen_at: Timestamp, now: Timestamp, cfg: &SessionConfig) -> bool;
pub fn should_touch(last_seen_at: Timestamp, now: Timestamp, cfg: &SessionConfig) -> bool;

pub struct IssuedToken { pub raw: SecretToken /* base64url 43 karakter, Debug disamarkan */, pub hash: [u8; 32] }
pub fn issue_token() -> IssuedToken;                               // 256-bit dari getrandom, hash SHA-256
```

- **Cookie**: `__Host-admin_session=<token>; Path=/; Secure; HttpOnly; SameSite=Strict` (tanpa `Max-Age`, jadi cookie sesi browser; kedaluwarsa dijaga server). Logout mengirim `Max-Age=0`. Awalan `__Host-` memaksa `Secure`, `Path=/`, dan tanpa `Domain`.
- **CSRF**: CSRF_Token dibuat bersama Session, disimpan di kolom `csrf_token_hash`, dan dikembalikan sekali di badan respons akhir login dan di `GET /admin/me` (Principal sah dapat meminta lagi; yang disimpan adalah hash, jadi `GET /admin/me` memutar token: membuat token baru, mengganti hash, dan mengembalikannya; Keputusan terbuka 5 untuk alternatifnya). Klien mengirim `X-CSRF-Token`; server membandingkan hash dengan waktu-konstan. Bersama `SameSite=Strict` dan pemeriksaan `Origin`, ini pertahanan berlapis untuk RISK-004.
- **Batas sesi per akun**: saat membuat Session ke-6, hapus yang `last_seen_at` terlama (satu pernyataan SQL dalam transaksi yang sama).

### C5. Pembatasan percobaan: `domain/throttle.rs` (Req 7)

```rust
pub struct ThrottlePolicy { max_failures: u32 /*10*/, lock_for: Duration /*15 menit*/, ip_max: u32 /*20*/, ip_window: Duration /*10 menit*/ }
pub enum ThrottleState { Open, Locked { until: Timestamp } }
pub fn after_failure(state: &Row, now: Timestamp, p: &ThrottlePolicy) -> Row;     // murni
pub fn check(state: &Row, now: Timestamp) -> ThrottleState;
pub fn account_key(email: &str) -> [u8; 32];                                       // SHA-256(huruf kecil, NFKC, dipangkas)
```

- Penghitung akun disimpan di `admin_login_throttle` (kunci hash, jadi akun tak dikenal sama dengan yang dikenal; tidak ada kolom email). `failures` direset saat sukses dan saat `locked_until` berlalu.
- Batas per IP memakai tabel yang sama dengan kunci `ip:` + SHA-256 IP dan jendela tetap 10 menit (`window_start`, `failures`); cukup untuk pagar dasar. Caddy menambah batas kasar di depan (SPEC-040).
- Pembaruan memakai satu pernyataan `INSERT … ON CONFLICT DO UPDATE` sehingga serentak tetap benar.
- IP klien (`client_ip.rs`): bila peer koneksi adalah loopback dan ada `X-Real-IP` berformat IP valid, pakai itu; selain itu pakai peer. `app-api` perlu `into_make_service_with_connect_info::<SocketAddr>()` pada `serve` (perubahan kecil di `lifecycle.rs`).

### C6. Autentikasi dan izin per rute: `app-api/src/auth/`, `routes/admin_route.rs` (Req 5, 6, 8, 10.2)

```rust
// Satu-satunya cara membuat rute admin.
pub fn admin_route<H, T>(router: OpenApiRouter<AppState>, permission: Permission, route: UtoipaRoute<H, T>) -> OpenApiRouter<AppState>;
//   - mendaftarkan operasi di OpenAPI dengan extensions x-permission = permission.name()
//   - membungkus rute dengan route_layer(AuthLayer) lalu route_layer(RequirePermission(permission))

pub struct AuthLayer;          // cookie → Principal (Extension<Principal>); CSRF; Origin; must_change_password
pub struct RequirePermission(pub Permission);
```

Urutan lapisan admin (di antara lapisan 4 dan 5 pada tumpukan `SPEC-005`): `AuthLayer` memeriksa (1) cookie sesi sah dan belum kedaluwarsa → 401 `AUTH_REQUIRED`; (2) untuk metode pengubah: `Origin` cocok `PUBLIC_ORIGIN` bila ada dan `X-CSRF-Token` cocok → 403 `CSRF_INVALID`; (3) `must_change_password` → hanya tiga rute (Req 10.2) selain itu 403 `PASSWORD_CHANGE_REQUIRED`; (4) pembaruan `last_seen_at` bila `should_touch`. Lalu `RequirePermission` → 403 `FORBIDDEN` + log `warn`. Handler baru berjalan sesudahnya.

Rute `login`, `totp`, `totp/enroll`, dan `logout` ada di `admin_auth.rs` memakai pembentuk biasa (bukan `admin_route`), dan dikecualikan lewat daftar izin eksplisit di uji arsitektur (Req 8.2). Uji arsitektur SPEC-005 (`.route(` mentah hanya di `routes/internal.rs`) diperluas: pemanggilan `routes!` untuk jalur `/admin/` hanya di `routes/admin_*.rs`, dan semuanya lewat `admin_route` kecuali empat jalur tadi.

**Doc_Lint** (SPEC-005) ditambah: untuk jalur `/admin/` kecuali empat jalur tadi, wajib ada `x-permission` ∈ `Permission::ALL`, dan respons 401, 403 (`FORBIDDEN`), dan 403 (`CSRF_INVALID` untuk metode pengubah).

### C7. Rute (Req 4, 8.6, 9, 10)

| Metode dan jalur | Izin | Isi |
|------------------|------|-----|
| `POST /admin/auth/login` | publik (throttle) | `{email, password}` → `{mfa_token, totp_enrolled, must_change_password}` |
| `POST /admin/auth/totp/enroll` | publik (butuh `mfa_token`) | `{mfa_token}` → `{secret, otpauth_uri}` |
| `POST /admin/auth/totp` | publik (butuh `mfa_token`) | `{mfa_token, code}` → `{principal, csrf_token}` + `Set-Cookie` |
| `POST /admin/auth/logout` | sesi sah (tanpa Permission) | hapus Session, kedaluwarsakan cookie |
| `GET /admin/me` | sesi sah | `{id, name, email, role, permissions[], must_change_password, csrf_token}` |
| `POST /admin/me/password` | sesi sah | `{current_password, new_password}` |
| `GET /admin/users` | `UsersManage` | daftar berpaginasi kursor |
| `POST /admin/users` | `UsersManage` | `{email, name, role, password}` |
| `PATCH /admin/users/{id}` | `UsersManage` | `{name?, role?, active?}` |
| `DELETE /admin/users/{id}` | `UsersManage` | nonaktifkan |
| `POST /admin/users/{id}/totp/reset` | `UsersManage` | reset 2FA |
| `GET /admin/roles` | `UsersManage` | peran dan Permission-nya (dari `permissions_of`) |

`/admin/me`, `/admin/me/password`, dan `/admin/auth/logout` memakai `AuthLayer` tanpa `RequirePermission` (diberi `x-permission: authenticated` di OpenAPI; nilai ini diterima Doc_Lint khusus untuk tiga jalur ini). Badan masukan memakai `ApiJson` (kolom tak dikenal ditolak). Semua keluaran 4xx memakai Api_Error SPEC-005 dengan kode: `AUTH_REQUIRED` 401, `AUTH_INVALID_CREDENTIALS` 401, `AUTH_INVALID_CODE` 401, `AUTH_TOO_MANY_ATTEMPTS` 429, `FORBIDDEN` 403, `CSRF_INVALID` 403, `PASSWORD_CHANGE_REQUIRED` 403, `PASSWORD_WEAK` 422, `ADMIN_EMAIL_TAKEN` 409, `LAST_OWNER` 409, `SELF_CHANGE_FORBIDDEN` 409; pesan Indonesia ditambah ke katalog `errors/catalog.rs`.

### C8. Pengguna dan invarian: `domain/admin_user.rs`, `application/users.rs` (Req 9)

```rust
pub struct AdminUser { id, email, name, role, active, must_change_password, totp: TotpState, … }  // field privat
pub enum TotpState { None, Pending, Active }
pub fn validate_change(current_owners_active: usize, target: &AdminUser, change: &Change, actor: AdminUserId) -> Result<(), AccessError>;
// LAST_OWNER bila jumlah Pemilik aktif akan menjadi 0; SELF_CHANGE_FORBIDDEN bila actor == target mengubah role/active
```

Penghitungan Pemilik aktif dan perubahan dilakukan dalam satu transaksi dengan `SELECT … FOR UPDATE` pada baris Pemilik (urut ID, `../../sad.md` 8.2) agar dua perubahan serentak tidak sama-sama lolos. Pencabutan Session (Req 2.7) dilakukan dalam transaksi yang sama.

### C9. Enkripsi rahasia: `infrastructure/secret_box.rs` (Req 4.10)

```rust
pub struct SecretBox { /* aes-gcm key */ }
impl SecretBox { pub fn from_env_value(b64: &str) -> Result<Self, SecretBoxError>; pub fn seal(&self, plaintext: &[u8], aad: &[u8]) -> Vec<u8>; pub fn open(&self, sealed: &[u8], aad: &[u8]) -> Result<Vec<u8>, SecretBoxError>; }
```

Format tersimpan: `versi (1 byte) | nonce (12 byte acak) | ciphertext+tag`; AAD = `admin_user_id`, sehingga ciphertext tidak bisa dipindah ke akun lain. Byte versi memungkinkan rotasi kunci kelak. Tempat modul ini berada diputuskan di Keputusan terbuka 3.

### C10. CLI dan job (Req 12)

- `app-cli create-owner --email … --name …`: kata sandi dibaca dari terminal tanpa gema, atau dari stdin bila bukan TTY; tidak pernah dari argumen (agar tidak muncul di riwayat shell dan daftar proses). Memakai use case yang sama dengan API. Perintah lain `app-cli` tetap di SPEC-040.
- `jobs/admin_cleanup.rs`: `scheduler::periodic(24 jam)` memanggil `purge_expired(pool, clock)` per kelompok 1.000.

## Data Models

Migrasi `backend/migrations/<stempel>_admin_create_tables.sql`:

```sql
CREATE TABLE admin_users (
    id                    uuid        PRIMARY KEY,
    email                 text        NOT NULL CHECK (email = lower(email) AND length(email) BETWEEN 3 AND 254),
    name                  text        NOT NULL CHECK (length(name) BETWEEN 1 AND 100),
    role                  text        NOT NULL CHECK (role IN ('owner', 'admin', 'staff')),
    active                boolean     NOT NULL DEFAULT true,
    password_hash         text        NOT NULL,
    must_change_password  boolean     NOT NULL DEFAULT true,
    totp_secret_sealed    bytea,
    totp_state            text        NOT NULL DEFAULT 'none' CHECK (totp_state IN ('none', 'pending', 'active')),
    totp_last_step        bigint,
    created_at            timestamptz NOT NULL,
    updated_at            timestamptz NOT NULL,
    CHECK ((totp_state = 'none') = (totp_secret_sealed IS NULL))
);
CREATE UNIQUE INDEX admin_users_email_uidx ON admin_users (email);
CREATE INDEX admin_users_owner_idx ON admin_users (role) WHERE role = 'owner' AND active;

CREATE TABLE admin_sessions (
    id               uuid        PRIMARY KEY,
    admin_user_id    uuid        NOT NULL REFERENCES admin_users (id),
    token_hash       bytea       NOT NULL CHECK (length(token_hash) = 32),
    csrf_token_hash  bytea       NOT NULL CHECK (length(csrf_token_hash) = 32),
    ip_masked        text        NOT NULL,
    user_agent       text        NOT NULL CHECK (length(user_agent) <= 200),
    last_seen_at     timestamptz NOT NULL,
    expires_at       timestamptz NOT NULL,       -- batas mutlak (24 jam)
    created_at       timestamptz NOT NULL,
    updated_at       timestamptz NOT NULL
);
CREATE UNIQUE INDEX admin_sessions_token_uidx ON admin_sessions (token_hash);
CREATE INDEX admin_sessions_user_idx ON admin_sessions (admin_user_id, last_seen_at);
CREATE INDEX admin_sessions_expiry_idx ON admin_sessions (expires_at);

CREATE TABLE admin_challenges (
    id               uuid        PRIMARY KEY,
    admin_user_id    uuid        NOT NULL REFERENCES admin_users (id),
    token_hash       bytea       NOT NULL CHECK (length(token_hash) = 32),
    attempts         smallint    NOT NULL DEFAULT 0 CHECK (attempts BETWEEN 0 AND 5),
    expires_at       timestamptz NOT NULL,       -- 5 menit
    created_at       timestamptz NOT NULL,
    updated_at       timestamptz NOT NULL
);
CREATE UNIQUE INDEX admin_challenges_token_uidx ON admin_challenges (token_hash);
CREATE INDEX admin_challenges_expiry_idx ON admin_challenges (expires_at);

CREATE TABLE admin_login_throttle (
    key_hash         bytea       PRIMARY KEY CHECK (length(key_hash) = 33),   -- 1 byte jenis ('a' akun, 'i' IP) + 32 byte hash
    failures         integer     NOT NULL DEFAULT 0 CHECK (failures >= 0),
    window_start     timestamptz NOT NULL,
    locked_until     timestamptz,
    updated_at       timestamptz NOT NULL
);
CREATE INDEX admin_login_throttle_updated_idx ON admin_login_throttle (updated_at);
```

- Kunci utama UUID v7 dibuat aplikasi (`AdminUserId::new()`), waktu dari `Clock`, tanpa `DEFAULT now()`.
- Tidak ada `DELETE` baris `admin_users`: penonaktifan saja, karena event dan audit merujuk id-nya. Karena itu juga tidak ada kunci asing dari tabel lain ke `admin_users` kecuali sesi dan challenge.
- `ip_masked` menyimpan IP tanpa oktet terakhir (IPv4) atau 80 bit terakhir dinolkan (IPv6) untuk meminimalkan data pribadi.

**Event baru di katalog** (`../../context-map.md` bagian 4, ditambah saat spec disetujui); semua `version = 1`, produsen "Akses admin", konsumen "Audit":

| Event | Aktor | Payload |
|-------|-------|---------|
| `AdminMasuk` | admin | `admin_id`, `ip_masked`, `user_agent` |
| `AdminGagalMasuk` | system | `email_masked`, `ip_masked`, `user_agent`, `reason` |
| `AdminKeluar` | admin | `admin_id` |
| `AdminDibuat` | admin (pelaku) | `admin_id`, `email_masked`, `role` |
| `AdminDiubah` | admin (pelaku) | `admin_id`, `changes` (role, aktif; tanpa rahasia) |
| `AdminKataSandiDiubah` | admin | `admin_id`, `by` (`self`/`owner_reset`) |
| `AdminTotpDiubah` | admin atau system | `admin_id`, `action` (`enrolled`/`reset`) |

Ini menggantikan baris `AdminMasuk / AdminGagalMasuk` di katalog yang memuat `email` utuh; email di payload selalu disamarkan.

## Correctness Properties

- **P1 — Matriks izin (Req 2):** `permissions_of` total atas Role dan sama dengan tabel C1; `Owner` memiliki semua `Permission::ALL`; himpunan `Staff ⊂ Admin ⊂ Owner`; `authorize` berhasil tepat ketika izin ada.
- **P2 — Kebijakan kata sandi (Req 3.2, 3.3):** Untuk setiap string (termasuk Unicode, spasi, emoji, 100.000 karakter), `PasswordPolicy::check` tidak pernah panic; diterima bila dan hanya bila panjangnya (setelah NFKC) 12–128, bukan email atau nama, dan tidak ada di daftar umum.
- **P3 — Hash kata sandi (Req 3.1, 3.4):** Untuk setiap kata sandi, `verify(hash(p), p) = Match`, `verify(hash(p), q) = Mismatch` untuk `q ≠ p`, hash berbeda untuk dua pemanggilan (salt acak), dan hash dengan parameter lebih lemah menghasilkan `OkNeedsRehash`.
- **P4 — TOTP (Req 4.6):** Untuk setiap rahasia dan waktu `t`, `verify(totp_at(s, t'), …)` diterima untuk setiap `t'` dalam ±1 langkah `t`, ditolak di luar itu; kode dari langkah ≤ `last_step` selalu ditolak; kode yang bukan 6 digit angka tidak pernah diterima dan tidak pernah membuat panic.
- **P5 — Vektor RFC 6238 (Req 13.3):** `totp_at` menghasilkan nilai resmi untuk semua vektor SHA-1 pada tabel RFC (waktu 59, 1111111109, 1111111111, 1234567890, 2000000000, 20000000000).
- **P6 — Token (Req 4.3, 5.1):** Untuk setiap token yang dibuat, hash SHA-256-nya cocok, dua token tidak pernah sama, dan `Debug`/`Display` tidak pernah memuat nilai mentah.
- **P7 — Kedaluwarsa sesi (Req 5.3, 5.4):** Untuk setiap `created_at`, `last_seen_at`, dan `now`, `is_expired` benar tepat ketika `now − last_seen_at ≥ 8 jam` atau `now − created_at ≥ 24 jam`; `should_touch` benar tepat ketika `now − last_seen_at ≥ 60 s`.
- **P8 — Throttle (Req 7):** Untuk setiap deret kegagalan dan keberhasilan acak pada satu kunci, kunci terkunci tepat ketika ada 10 kegagalan beruntun tanpa keberhasilan di antaranya dan `now < locked_until`; keberhasilan mereset hitungan; kunci berakhir setelah 15 menit tepat; hasil tidak bergantung pada ada-tidaknya akun.
- **P9 — Pemetaan seragam (Req 4.2, 7.6):** Untuk email tidak ada, kata sandi salah, dan akun nonaktif, badan respons dan status 401 identik byte demi byte (selain `X-Request-Id`).
- **P10 — Pemilik terakhir (Req 9.5, 9.6):** Untuk setiap urutan operasi pembuatan, perubahan peran, dan penonaktifan oleh aktor acak (juga serentak), jumlah Pemilik aktif tidak pernah turun ke nol, dan tidak ada operasi diri sendiri pada peran atau status yang lolos.
- **P11 — Izin dan dokumen (Req 8):** Untuk setiap rute di router yang berjalan di bawah `/admin/` selain empat jalur autentikasi, `x-permission` di OpenAPI sama dengan Permission yang ditegakkan lapisan; dan untuk setiap pasangan (Role, rute) hasil permintaan (200-an atau 403) sama dengan `permissions_of(role)` yang memuat Permission rute.
- **P12 — Pencabutan (Req 2.7, 5.9):** Setelah penonaktifan, perubahan peran, atau reset 2FA, setiap Session lama milik akun itu menghasilkan 401 pada permintaan berikutnya.
- **P13 — CSRF (Req 6):** Untuk setiap metode pengubah, permintaan tanpa header `X-CSRF-Token`, dengan token salah, atau dengan `Origin` asing ditolak 403 dan handler tidak dipanggil; permintaan `GET` tidak butuh token.
- **P14 — Tanpa kebocoran (Req 1.4, 11.3):** Untuk setiap alur (berhasil dan gagal) dengan sentinel acak di kata sandi, kode TOTP, token, dan rahasia, tidak ada baris log, payload event, badan respons error, atau keluaran `Debug` yang memuat sentinel.
- **P15 — Enkripsi (Req 4.10):** Untuk setiap plaintext dan AAD, `open(seal(p, a), a) = p`; `open` dengan AAD lain, kunci lain, atau byte yang diubah selalu gagal; dua `seal` dari plaintext sama menghasilkan keluaran berbeda.

P2–P8, P10, P15 diuji murni dengan `proptest`; P9, P11–P14 dan alur DB dengan PostgreSQL 18 (`#[sqlx::test]`) dan `Router` + `oneshot` memakai `ManualClock`.

## Error Handling

| Situasi | Perilaku | Kode / status |
|---------|----------|---------------|
| Tidak ada Session / kedaluwarsa | Ditolak sebelum handler | 401 `AUTH_REQUIRED` |
| Email tak dikenal / kata sandi salah / akun nonaktif | Respons seragam, catat kegagalan, event `AdminGagalMasuk` | 401 `AUTH_INVALID_CREDENTIALS` |
| Kode TOTP salah/dipakai ulang, Challenge habis/kedaluwarsa | Tambah percobaan; tidak ada Session | 401 `AUTH_INVALID_CODE` |
| Terkunci atau batas IP | Tanpa memeriksa kata sandi | 429 `AUTH_TOO_MANY_ATTEMPTS` + `Retry-After` |
| Tanpa izin | Handler tidak berjalan; log `warn` | 403 `FORBIDDEN` |
| CSRF atau `Origin` salah | Handler tidak berjalan | 403 `CSRF_INVALID` |
| Wajib ganti kata sandi | Hanya tiga rute diizinkan | 403 `PASSWORD_CHANGE_REQUIRED` |
| Kata sandi lemah | Aturan yang dilanggar disebut tanpa nilai | 422 `PASSWORD_WEAK` |
| Email dipakai / Pemilik terakhir / ubah diri | Transaksi dibatalkan | 409 `ADMIN_EMAIL_TAKEN` / `LAST_OWNER` / `SELF_CHANGE_FORBIDDEN` |
| Antrean hash penuh | Ditolak, tanpa menumpuk | 503 `SERVICE_OVERLOADED` |
| Kesalahan database | Transaksi dibatalkan (termasuk event) | 500 `INTERNAL_ERROR` |
| Kunci `APP_SECRET_KEY` salah atau hilang | Startup gagal, pesan tanpa nilai | kode keluar ≠ 0 |
| Penulisan event gagal | Seluruh transaksi dibatalkan | 500 |

Prinsip: gagal tertutup. Setiap ketidakpastian (token tak terbaca, waktu tak masuk akal, kolom hilang) menjadi penolakan, tidak pernah izin. Tidak ada jalur yang membuat Session tanpa kode TOTP sah (Req 4.9).

## Testing Strategy

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-078 | P1: matriks izin dan hubungan himpunan peran | Unit (PBT) | Req 2 |
| TC-079 | P2, P3: kebijakan dan hash kata sandi, rehash, hash dummy | Unit (PBT) + integrasi | Req 3 |
| TC-080 | P4, P5: TOTP, vektor RFC 6238, ±1 langkah, anti-pakai-ulang atomik (dua permintaan serentak) | Unit (PBT) + integrasi | Req 4.6, 13.3 |
| TC-014 | (dari `05-rencana-uji.md`) Login tanpa/dengan kode 2FA salah ditolak; tanpa kode tidak ada Session; Pemilik pun tak bisa | Integrasi + E2E | Req 4.4, 4.5, 4.9 |
| TC-081 | Pendaftaran 2FA: enroll → rahasia terenkripsi di DB → konfirmasi kode; AAD mengikat akun (P15) | Integrasi | Req 4.7, 4.8, 4.10 |
| TC-082 | P6, P7: token, Session, cookie (atribut), kedaluwarsa idle dan mutlak, sentuh tiap 60 s, maksimal 5 Session, logout | Unit (PBT) + integrasi | Req 5 |
| TC-016 | (dari `05-rencana-uji.md`) 10 kegagalan beruntun → akun terkunci 15 menit; berakhir otomatis; batas IP 20/10 menit; P8 | Integrasi | Req 7 |
| TC-083 | P9: respons identik untuk akun tak ada, kata sandi salah, nonaktif; timing tidak membedakan secara statistik (selisih median < 20 ms atas 200 percobaan) | Integrasi | Req 4.2, 3.6, 7.6 |
| TC-084 | P13: CSRF dan `Origin` pada semua metode pengubah; `GET` tanpa token | Integrasi | Req 6 |
| TC-013 | (dari `05-rencana-uji.md`) Staf mengubah pengaturan toko → 403 | Integrasi | Req 2.4, 8.5 |
| TC-085 | P11: uji otorisasi otomatis: setiap rute admin × setiap peran sesuai matriks; `x-permission` = izin tegak; rute tanpa `admin_route` gagal di uji arsitektur | Integrasi + CI | Req 8, 13.5 |
| TC-086 | P10: Pemilik terakhir, ubah diri sendiri, perubahan serentak; email ganda | Integrasi (PBT urutan operasi) | Req 9 |
| TC-087 | P12: nonaktifkan, ubah peran, reset 2FA, ubah kata sandi mencabut Session lama (kecuali yang dipakai pada ubah kata sandi) | Integrasi | Req 2.7, 5.9, 9.7, 10.1 |
| TC-088 | `must_change_password`: hanya tiga rute terbuka; ganti kata sandi; kata sandi baru ≠ lama; kata sandi lama salah dihitung Throttle | Integrasi | Req 10 |
| TC-089 | Event: setiap alur menghasilkan event yang benar dalam transaksi yang sama; payload bersih (P14); kegagalan tulis event membatalkan login; banjir kegagalan dibatasi Throttle IP | Integrasi | Req 11 |
| TC-090 | Migrasi dan pembersihan: `gate-migrations` hijau; `purge_expired` per kelompok hanya menghapus yang kedaluwarsa | Integrasi + CI | Req 12.1, 12.2 |
| TC-091 | Startup: `APP_SECRET_KEY` hilang/salah panjang dan `PUBLIC_ORIGIN` salah → kode keluar ≠ 0 tanpa nilai di pesan; `create-owner` (stdin, ditolak bila ada Pemilik, `--force`) | Integrasi (proses) | Req 12.3, 12.4 |
| TC-092 | P14, P15: tidak ada kebocoran sentinel di log, event, respons, `Debug`; enkripsi roundtrip dan penolakan | Unit (PBT) + integrasi | Req 1.4, 11.3 |
| TC-093 | Cakupan ≥ 95 % dan skor mutasi ≥ 80 % pada `domain-admin-access`; semua item publik berdokumen | CI | Req 13.4, 13.6 |

## Keputusan terbuka

Harus dijawab sebelum status **Disetujui**:

1. **Matriks izin.** Tabel di C1: Staf hanya melihat dan memproses pesanan (tanpa konfirmasi pembayaran, pembatalan, atau ubah produk); Admin mengelola semuanya kecuali pengguna, audit, dan pengaturan toko/tema/pembayaran/SMTP yang hanya Pemilik. Usulan: **setujui matriks ini** sebagai awal; mengubahnya nanti cukup lewat PR kecil yang memperbarui tabel dan uji.
2. **Ketahanan akun Pemilik.** Pemilik yang kehilangan ponsel (2FA) tidak bisa masuk. Usulan: **tanpa kode cadangan di v1.0**; pemulihan lewat `app-cli reset-2fa` oleh pemilik platform di VPS (SPEC-040), dan Pemilik lain atau Pemilik platform dapat mereset lewat `POST /admin/users/{id}/totp/reset`. Kode cadangan sekali pakai bisa ditambah di rilis 1.x tanpa mengubah desain ini.
3. **Letak enkripsi rahasia.** AES-GCM dibutuhkan juga oleh SMTP (`domain-store`, SPEC-033), padahal `shared-kernel` hanya boleh memuat dependensi tertentu dan domain lain tidak boleh bergantung pada `domain-admin-access`. Usulan: **crate infrastruktur baru `secret-box`** (hanya bergantung pada `shared-kernel`, memuat `SecretBox` dari C9), diizinkan untuk `domain-admin-access` dan `domain-store`; `module-map.md` 2.2, `context-map.md` 5.1, dan uji arsitektur diperbarui saat spec disetujui. Alternatif: menaruhnya di `shared-kernel` dengan menambah `aes-gcm` ke daftar izin R19 (perubahan besar, lebih berisiko).
4. **TOTP buatan sendiri.** Usulan: **ditulis sendiri** di atas `hmac` dan `sha1` (±40 baris, dibuktikan vektor RFC 6238 dan PBT) dibanding crate TOTP lengkap. Mengurangi dependensi rantai pasok (RISK-009).
5. **Pemutaran CSRF_Token di `GET /admin/me`.** Karena hanya hash yang disimpan, `GET /admin/me` memutar token tiap dipanggil. Usulan: **terima**, klien menyimpan token terbaru; panggilan serentak berisiko saling menimpa, jadi frontend memanggilnya sekali saat dimuat. Alternatif: menyimpan token mentah di baris sesi (pencurian DB membocorkan CSRF_Token, tetapi tanpa cookie sesi tidak berguna) agar `me` tidak memutar. Pilih alternatif bila SPEC-007 menemukan masalah.
6. **Kata sandi awal untuk pengguna baru.** Pemilik memilih kata sandi awal dan menyampaikannya sendiri (tanpa email undangan, karena SMTP baru ada di SPEC-034). Usulan: **terima untuk v1.0**; pengguna dipaksa menggantinya saat login pertama. Undangan lewat email ditambah setelah SPEC-034.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-21 | Disetujui Neppo (semua usulan Keputusan terbuka 1–6 diterima); ADR-015 diterima | Neppo |
