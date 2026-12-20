# Design Document — SPEC-004 Transactional outbox dan amplop event

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | 2026-12-20 | Neppo | Ditinjau |

## Overview

Crate `outbox` punya dua sisi yang sengaja dipisah:

- **Sisi tulis (`writer`)**: fungsi `write_event(&mut PgConnection, NewEvent)` yang dipanggil crate domain di dalam transaksinya sendiri. Event dan perubahan data di-commit atau di-rollback bersama (ADR-009).
- **Sisi antar (`dispatcher`)**: dijalankan `app-worker`. Ia *meminjam* (lease) Event yang jatuh tempo, memanggil Consumer **di luar** transaksi, lalu menyimpan hasilnya. Pengiriman bersifat **minimal sekali** (*at-least-once*); efeknya menjadi sekali karena Consumer idempoten berdasarkan `event.id`.

Pemisahan ini menjaga aturan graf dependensi: semua konteks boleh menulis ke `outbox`, sedangkan `notification` dan `domain-audit` hanya mengimplementasikan trait `EventConsumer`, dan `app-worker` yang merangkai semuanya (`../../context-map.md` 5.1).

Memenuhi Requirement 1–10.

## Architecture

```
backend/crates/outbox/
├── Cargo.toml          # shared-kernel, sqlx (+json), serde, serde_json, tokio (rt, time, sync), tokio-util, thiserror, tracing
└── src/
    ├── lib.rs          # re-export publik
    ├── event.rs        # Event, NewEvent, Actor, ActorKind, validasi amplop        (Req 2)
    ├── error.rs        # OutboxError, ConsumerError, kode stabil
    ├── writer.rs       # write_event                                               (Req 3)
    ├── consumer.rs     # EventConsumer, Subscription                               (Req 4)
    ├── retry.rs        # retry_delay, keputusan gagal/mati (fungsi murni)          (Req 5)
    ├── dispatcher.rs   # Dispatcher::run_once, run_until_cancelled, LISTEN         (Req 5, 6)
    ├── maintenance.rs  # purge_processed, queue_stats                              (Req 7)
    └── migrations di backend/migrations/<stamp>_outbox_create_events.sql          (Req 8)

backend/crates/app-worker/src/
├── db.rs               # pool worker + startup check                               (Req 9.1, 9.2)
└── jobs/{mod.rs, outbox.rs}   # outbox_dispatch, outbox_cleanup, daftar Consumer  (Req 9.3–9.5)
```

Alur sebuah event:

```
 crate domain (use case)                      app-worker: outbox_dispatch (di bawah Supervisor)
 ───────────────────────                      ──────────────────────────────────────────────
 BEGIN                                         tunggu: NOTIFY | 1 detik | pembatalan
   ubah agregat                                 ① claim: SELECT … FOR UPDATE SKIP LOCKED
   write_event(tx, event) ──► INSERT              UPDATE locked_until = now+60s   (tx singkat)
                              pg_notify(…)      ② untuk tiap Consumer berlangganan yang belum berhasil:
 COMMIT ──► sinyal NOTIFY terkirim                 handle(event)                   (tanpa tx)
                                                ③ simpan hasil (tx singkat, hanya bila lease masih milik kita):
                                                   sukses semua → processed_at
                                                   retryable    → attempts+1, next_attempt_at, lepas lease
                                                   permanent / usia ≥ 72 jam → dead_at + log error
```

Posisi dalam peta: `../../context-map.md` R12 dan R14 (PL, asinkron), `../../sad.md` 6.5. Satu job `outbox_dispatch` per Worker; `FOR UPDATE SKIP LOCKED` dan Lease membuat menjalankan lebih dari satu aman.

## Components and Interfaces

### Dependensi (Req 1)

| Crate | Fitur | Alasan |
|-------|-------|--------|
| `shared-kernel` | — | `EventId`, `Clock`, `Timestamp`, `AdminUserId`, `CustomerId`, `DomainError` |
| `sqlx` | `postgres`, `runtime-tokio`, `uuid`, `time`, `json`, `macros`, `migrate` | Akses PostgreSQL, `PgListener` untuk `LISTEN`; fitur `json` ditambahkan di `[workspace.dependencies]` |
| `serde`, `serde_json` | `derive` | Payload dan serialisasi |
| `tokio` | `rt`, `time`, `sync`, `macros` (+ `test-util` di dev) | Tidur, `select!`, waktu virtual |
| `tokio-util` | — | `CancellationToken` (dipakai agar tidak bergantung pada `supervisor`) |
| `thiserror`, `tracing` | — | Error dan log |
| `proptest` | dev | Uji properti |

`app-worker` menambah `sqlx` (pool) dan bergantung pada `outbox`; graf `app-worker → outbox` sudah diizinkan.

### C1. Amplop dan validasi: `event.rs` (Req 2)

```rust
pub enum ActorKind { Admin, Customer, System }
pub struct Actor { kind: ActorKind, id: Option<Uuid> }
impl Actor {
    pub fn admin(id: AdminUserId) -> Self;  pub fn customer(id: CustomerId) -> Self;  pub fn system() -> Self;
}

/// Event yang belum ditulis. Hanya bisa dibuat lewat `new`, yang memvalidasi semuanya.
pub struct NewEvent { /* id, event_type, version, occurred_at, actor, payload */ }
impl NewEvent {
    pub fn new(clock: &dyn Clock, event_type: &str, version: u16, actor: Actor, payload: serde_json::Value)
        -> Result<Self, OutboxError>;                 // EVENT_TYPE_INVALID, EVENT_PAYLOAD_*, EVENT_ACTOR_INVALID
    pub fn id(&self) -> EventId;
}

/// Event yang dibaca dari database dan diberikan kepada Consumer.
pub struct Event { pub id: EventId, pub event_type: String, pub version: u16,
                   pub occurred_at: Timestamp, pub actor: Actor, pub payload: serde_json::Value }
```

Aturan validasi (`NewEvent::new`):

| Aturan | Nilai | Kode |
|--------|-------|------|
| `event_type` | `^[A-Z][A-Za-z0-9]{2,63}$` | `EVENT_TYPE_INVALID` |
| `version` | ≥ 1 | `EVENT_VERSION_INVALID` |
| `payload` | objek JSON | `EVENT_PAYLOAD_INVALID` |
| Ukuran `payload` | ≤ 65.536 byte setelah serialisasi | `EVENT_PAYLOAD_TOO_LARGE` |
| Kolom terlarang | tidak ada kunci (tanpa membedakan huruf besar/kecil) berisi `password`, `kata_sandi`, `secret`, `token`, `otp`, `totp`, `api_key` di kedalaman mana pun | `EVENT_PAYLOAD_FORBIDDEN_FIELD` |
| `actor` | `system` tanpa id; `admin`/`customer` dengan id | `EVENT_ACTOR_INVALID` |

Pemindaian kolom terlarang berjalan iteratif dengan batas kedalaman 32 (tanpa rekursi tak terbatas) dan melaporkan hanya nama kunci. Ini pagar pengaman (RISK-015), bukan pengganti tinjauan: aturan "payload tidak berisi data pribadi selain yang dibutuhkan konsumen" tetap berlaku (`../../context-map.md` 4).

### C2. Penulis: `writer.rs` (Req 3)

```rust
/// Menyisipkan Event di transaksi milik pemanggil dan mengirim NOTIFY (terkirim saat COMMIT).
pub async fn write_event(conn: &mut sqlx::PgConnection, event: NewEvent) -> Result<EventId, OutboxError>;
```

- Menerima `&mut PgConnection` (transaksi pemanggil melalui `&mut *tx`), jadi tidak mungkin membuka transaksi sendiri.
- `INSERT INTO outbox_events (id, event_type, event_version, occurred_at, actor_kind, actor_id, payload, next_attempt_at, created_at, updated_at) VALUES (…)` dengan `next_attempt_at = created_at = updated_at = occurred_at`, lalu `SELECT pg_notify('outbox_events', '')`.
- Pelanggaran kunci utama dipetakan ke `EVENT_ID_DUPLICATE` (kode SQLSTATE `23505`); kegagalan lain menjadi `OUTBOX_DB` (kind `Internal`, tanpa detail SQL ke pengguna).
- Dipakai di lapisan `application/` setiap konteks sebagai bagian use case (`../../module-map.md` 2.1).

### C3. Konsumen: `consumer.rs` (Req 4)

```rust
pub struct Subscription { pub event_type: &'static str, pub max_version: u16 }

pub trait EventConsumer: Send + Sync + 'static {
    fn name(&self) -> &'static str;                         // unik, ≤ 32 karakter, snake_case
    fn subscriptions(&self) -> &'static [Subscription];
    /// Harus idempoten berdasarkan `event.id`: bisa dipanggil lebih dari sekali untuk Event yang sama.
    fn handle<'a>(&'a self, event: &'a Event) -> Pin<Box<dyn Future<Output = Result<(), ConsumerError>> + Send + 'a>>;
}

pub enum ConsumerError { Retryable { code: &'static str }, Permanent { code: &'static str } }
```

`Pin<Box<dyn Future>>` dipakai (bukan `async fn` dalam trait) agar trait bisa dipakai sebagai `Arc<dyn EventConsumer>`. Kode di `ConsumerError` hanya kode stabil, bukan pesan bebas, supaya aman ditulis ke tabel dan log.

### C4. Coba ulang: `retry.rs` (Req 5.5, 5.6) — fungsi murni

```rust
pub const BASE_DELAY: Duration = Duration::from_secs(2);
pub const MAX_DELAY: Duration = Duration::from_secs(15 * 60);
pub const MAX_AGE: Duration = Duration::from_secs(72 * 3600);

/// failures ≥ 1 = jumlah kegagalan sampai sekarang. Jenuh: tidak pernah overflow.
pub fn retry_delay(failures: u32) -> Duration;                       // min(2 s × 2^(failures−1), 15 min)

pub enum FailureOutcome { Retry { next_attempt_at: Timestamp }, Dead }
pub fn on_failure(kind: FailureKind, failures: u32, occurred_at: Timestamp, now: Timestamp) -> FailureOutcome;
// Permanent → Dead; Retryable dan (now − occurred_at) ≥ MAX_AGE → Dead; selain itu Retry.
```

Dengan batas 15 menit dan 72 jam, sebuah Event dicoba sekitar 290 kali sebelum mati, sehingga SMTP yang mati beberapa jam tidak menghilangkan event (QS-3).

### C5. Pengantar: `dispatcher.rs` (Req 5, 6)

```rust
pub struct DispatcherConfig { pub batch: u32 /*50*/, pub lease: Duration /*60 s*/, pub poll: Duration /*1 s*/ }

pub struct Dispatcher { /* pool, clock, consumers, config */ }
impl Dispatcher {
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, consumers: Vec<Arc<dyn EventConsumer>>, cfg: DispatcherConfig)
        -> Result<Self, OutboxError>;                              // CONSUMER_NAME_DUPLICATE
    /// Satu putaran; mengembalikan statistik (diambil, berhasil, dicoba ulang, mati).
    pub async fn run_once(&self) -> Result<DispatchStats, OutboxError>;
    /// Putaran berulang: LISTEN + polling + pembatalan.
    pub async fn run_until_cancelled(&self, cancel: CancellationToken) -> Result<(), OutboxError>;
}
```

**Klaim** (satu pernyataan SQL, transaksi singkat; semua `$n` waktu berasal dari `Clock`):

```sql
WITH picked AS (
  SELECT id FROM outbox_events
   WHERE processed_at IS NULL AND dead_at IS NULL
     AND next_attempt_at <= $1
     AND (locked_until IS NULL OR locked_until <= $1)
   ORDER BY next_attempt_at, id
   LIMIT $2
   FOR UPDATE SKIP LOCKED)
UPDATE outbox_events e
   SET locked_until = $3, updated_at = $1
  FROM picked WHERE e.id = picked.id
RETURNING e.id, e.event_type, e.event_version, e.occurred_at, e.actor_kind, e.actor_id,
          e.payload, e.delivered_to, e.attempts;
```

Pernyataan memakai makro `sqlx::query!`/`query_as!` terperiksa saat kompilasi (`engineering-standards.md` 2.5), dengan data offline `.sqlx/`.

**Proses satu Event** (di luar transaksi):
1. `pending = consumers berlangganan(event_type) − delivered_to`. Bila tidak ada pelanggan sama sekali → proses selesai dengan log `warn` (sekali per tipe per proses).
2. Untuk tiap Consumer di `pending` secara berurutan: bila `event.version > max_version` → `Permanent{EVENT_VERSION_UNSUPPORTED}`; selain itu panggil `handle`. Sukses → tambahkan nama ke daftar sukses lokal. Gagal → catat hasilnya dan **tetap lanjut** ke Consumer berikutnya, sehingga satu Consumer yang gagal tidak menunda yang lain. Hasil Event: ada `Permanent` → mati (log menyebut nama Consumer-nya); selain itu ada `Retryable` → coba ulang hanya untuk Consumer yang gagal; selain itu selesai.
3. Simpan hasil dalam satu `UPDATE … WHERE id = $id AND locked_until = $lease` (kepemilikan Lease; `rows_affected = 0` → log `warn`, hasil diabaikan):
   - semua selesai: `processed_at = now, delivered_to = …, locked_until = NULL`
   - retry: `delivered_to = …, attempts = attempts+1, next_attempt_at = …, last_error_code = …, locked_until = NULL`
   - mati: seperti retry tetapi `dead_at = now`, plus log `error` (Req 7.4)

**Pemicu**: `PgListener::connect_with(&pool)` pada kanal `outbox_events` (koneksi tersendiri yang dihitung dalam batas pool Worker). Loop:

```
loop {
  run_once()?  // sampai habis (ulangi bila batch penuh)
  select! {
    _ = cancel.cancelled()          => break,
    r = listener.recv()             => { /* sinyal: lanjut; error: log warn, sambung ulang dengan jeda 1 s */ },
    _ = sleep(poll)                 => {},
  }
}
```

Pembatalan memeriksa token di antara Event, jadi Event yang sedang diproses selesai dulu atau Lease-nya habis sendiri (60 s); Supervisor memberi grace 20 detik, jadi Event lambat bisa di-`abort` dan dikerjakan ulang setelah Lease habis (aman, idempoten).

`run_until_cancelled` menerima `CancellationToken` dari `tokio-util`; adaptor di `app-worker` meneruskan token `JobContext` (tidak ada dependensi `outbox → supervisor`).

### C6. Pemeliharaan: `maintenance.rs` (Req 7)

```rust
pub struct QueueStats { pub waiting: u64, pub oldest_waiting_age: Option<Duration>, pub dead: u64, pub leased: u64 }
pub async fn queue_stats(pool: &PgPool, clock: &dyn Clock) -> Result<QueueStats, OutboxError>;

/// Menghapus Event yang diproses lebih dari `retention` (bawaan 30 hari), per kelompok ≤ 1.000. Mengembalikan jumlah terhapus.
pub async fn purge_processed(pool: &PgPool, clock: &dyn Clock, retention: Duration) -> Result<u64, OutboxError>;
```

`queue_stats` akan dipakai SPEC-005 untuk metrik dan peringatan "outbox menumpuk" (`../../sad.md` bagian 8.6). `purge_processed` menghapus `WHERE processed_at < $1` dengan `LIMIT` lewat subquery pada `id`, diulang sampai tidak ada baris tersisa.

### C7. Pemasangan `app-worker` (Req 9)

```rust
// db.rs
pub async fn connect(url: &str) -> Result<PgPool, StartupError>;   // max 5, acquire 5 s, statement_timeout 15 s; tes `SELECT 1`
// jobs/outbox.rs
pub fn register(handle: &SupervisorHandle, pool: PgPool, clock: Arc<dyn Clock>, consumers: Vec<Arc<dyn EventConsumer>>) -> Result<(), SupervisorError>;
//   outbox_dispatch : RestartPolicy::default(), body = dispatcher.run_until_cancelled(ctx.cancel.clone())
//   outbox_cleanup  : scheduler::periodic(24 jam, purge_processed(30 hari))
```

- `main.rs` membaca `DATABASE_URL`, menyambung (gagal → `ExitCode` ≠ 0, URL disamarkan di pesan), lalu memanggil `jobs::register_all(&handle, &pool, …)`.
- Daftar Consumer dibentuk di `jobs/outbox.rs::consumers()`; kosong sampai SPEC-034 dan SPEC-035 (Req 9.5). Job `heartbeat` dari SPEC-003 dihapus karena sudah ada job nyata.
- Error dari `run_until_cancelled` (mis. database tak terjangkau) dikembalikan sebagai `JobError` dengan kode `OUTBOX_DB` agar Supervisor melakukan Backoff, bukan melompat ke loop sibuk.

### C8. Gate migrasi di CI (Req 8)

Job `gate-migrations` di `.github/workflows/ci.yml` diaktifkan (tidak lagi `if: false`): service `postgres:18`, `sqlx migrate run` dari database kosong, lalu `cargo sqlx prepare --workspace --check` dengan `sqlx-cli` yang versinya dikunci. "Migrasi dari rilis sebelumnya" baru bermakna setelah ada rilis (SPEC-041) dan tetap ditunda; catatan di nama job diperbarui. Job masuk ke `needs` pada `ci-ok`.

## Data Models

Migrasi `backend/migrations/20261220120000_outbox_create_events.sql` (nama final mengikuti stempel waktu saat dibuat):

```sql
CREATE TABLE outbox_events (
    id               uuid        PRIMARY KEY,                       -- EventId (UUID v7 dari aplikasi); kunci idempotensi konsumen
    event_type       text        NOT NULL CHECK (event_type ~ '^[A-Z][A-Za-z0-9]{2,63}$'),
    event_version    smallint    NOT NULL CHECK (event_version >= 1),
    occurred_at      timestamptz NOT NULL,
    actor_kind       text        NOT NULL CHECK (actor_kind IN ('admin', 'customer', 'system')),
    actor_id         uuid,
    payload          jsonb       NOT NULL CHECK (jsonb_typeof(payload) = 'object'),
    delivered_to     text[]      NOT NULL DEFAULT '{}',             -- Consumer yang sudah berhasil
    attempts         integer     NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_attempt_at  timestamptz NOT NULL,
    locked_until     timestamptz,                                   -- Lease
    last_error_code  text,
    processed_at     timestamptz,
    dead_at          timestamptz,
    created_at       timestamptz NOT NULL,
    updated_at       timestamptz NOT NULL,
    CHECK ((actor_kind = 'system') = (actor_id IS NULL)),
    CHECK (NOT (processed_at IS NOT NULL AND dead_at IS NOT NULL))
);

-- Antrean kerja: hanya baris yang masih menunggu.
CREATE INDEX outbox_events_pending_idx ON outbox_events (next_attempt_at, id)
    WHERE processed_at IS NULL AND dead_at IS NULL;
-- Pembersihan dan statistik.
CREATE INDEX outbox_events_processed_idx ON outbox_events (processed_at) WHERE processed_at IS NOT NULL;
CREATE INDEX outbox_events_dead_idx      ON outbox_events (dead_at)      WHERE dead_at IS NOT NULL;
```

- Tidak ada kolom uang, dan `created_at`/`updated_at` diisi dari `Clock` (tanpa `DEFAULT now()`), sesuai standar waktu.
- Kolom `payload` dapat memuat data pribadi minimum (mis. email pembeli untuk Notifikasi); retensi 30 hari setelah diproses membatasi paparannya (RISK-015). Event mati disimpan sampai ditangani operator.
- Perubahan skema berikutnya wajib kompatibel mundur (expand/contract).
- Dokumen yang diselaraskan saat spec ini disetujui: `../../context-map.md` bagian R12 (definisi tabel diganti rujukan ke spec ini) dan ADR-009 di `../../../04-arsitektur.md`.

## Correctness Properties

- **P1 — Atomik (Req 3.2, 3.3):** Untuk setiap rangkaian transaksi yang masing-masing menulis k ≥ 0 Event lalu commit atau rollback, himpunan baris di `outbox_events` sama persis dengan gabungan Event dari transaksi yang di-commit, tanpa duplikat.
- **P2 — Sekali berhasil per Consumer (Req 5.3, 5.5):** Untuk setiap Event dan setiap jadwal kegagalan acak pada Consumer (tanpa crash Dispatcher), setiap Consumer berlangganan mengembalikan sukses tepat satu kali, dan tidak dipanggil lagi setelahnya; bila terjadi crash antara sukses dan penyimpanan, Consumer dipanggil paling banyak satu kali lagi (at-least-once) dan idempotensi berdasarkan `event.id` menjaga efek tetap sekali.
- **P3 — Jeda coba ulang (Req 5.5):** Untuk setiap `failures ≥ 1`, `retry_delay(failures) = min(2 s × 2^(failures−1), 15 menit)`; deret ini tidak menurun, tidak pernah nol, dan tidak overflow untuk `failures` sebesar `u32::MAX`.
- **P4 — Akhir hidup Event (Req 5.4, 5.6):** Untuk setiap Event dan jadwal kegagalan, Event berakhir `processed` (semua pelanggan sukses), atau `dead` (kegagalan permanen, atau kegagalan retryable pada usia ≥ 72 jam), dan tidak pernah keduanya; Event `processed` atau `dead` tidak pernah diambil lagi.
- **P5 — Saling eksklusif (Req 5.1, 5.2, 5.8):** Untuk dua atau lebih Dispatcher yang berjalan bersamaan dengan interleaving apa pun, tidak ada dua Dispatcher yang memegang Lease sah atas Event yang sama pada saat yang sama, dan tidak ada hasil dari pemegang Lease yang sudah berpindah yang tersimpan.
- **P6 — Lease habis (Req 5.7):** Untuk setiap Event yang Lease-nya habis tanpa hasil tersimpan, Event itu diambil lagi oleh putaran berikutnya setelah `locked_until`, dan tidak sebelumnya.
- **P7 — Validasi amplop (Req 2):** Untuk setiap string `type`, versi, aktor, dan nilai JSON acak (termasuk bersarang dalam, kunci Unicode, dan string raksasa), `NewEvent::new` tidak pernah panic; bila diterima maka `type` cocok pola, payload objek ≤ 64 KiB tanpa kunci terlarang di kedalaman mana pun, dan aturan aktor terpenuhi; bila ditolak maka kodenya salah satu kode di tabel validasi.
- **P8 — Penulisan ganda (Req 3.4):** Untuk setiap `EventId`, penulisan kedua gagal dengan `EVENT_ID_DUPLICATE` dan baris pertama tidak berubah.
- **P9 — Pembersihan aman (Req 7.2):** Untuk setiap himpunan Event dengan status dan umur acak, `purge_processed` hanya menghapus Event berstatus `processed` dengan `processed_at` lebih lama dari retensi, dan sisanya tidak berubah.
- **P10 — Urutan terbaik-usaha (Req 5.1):** Untuk satu Dispatcher dan Event yang tidak pernah gagal, urutan pengantaran ke setiap Consumer sama dengan urutan `(next_attempt_at, id)`, yaitu urutan `occurred_at` lalu id. Tidak ada jaminan urutan antar-Event bila ada yang gagal dan dicoba ulang; Consumer tidak boleh bergantung pada urutan (payload harus cukup untuk bertindak, atau Consumer membaca keadaan terbaru dari database).

P3, P7 diuji murni dengan `proptest`; P1, P2, P4, P5, P6, P8, P9 diuji terhadap PostgreSQL 18 dengan `ManualClock`; P10 sebagai uji contoh deterministik.

## Error Handling

| Situasi | Perilaku | Kode |
|---------|----------|------|
| `type`, versi, payload, aktor tidak valid | Ditolak di `NewEvent::new` sebelum menyentuh DB; transaksi pemanggil dapat dibatalkan oleh use case | `EVENT_TYPE_INVALID`, `EVENT_VERSION_INVALID`, `EVENT_PAYLOAD_INVALID`, `EVENT_PAYLOAD_TOO_LARGE`, `EVENT_PAYLOAD_FORBIDDEN_FIELD`, `EVENT_ACTOR_INVALID` |
| `EventId` ganda | `write_event` gagal, baris lama utuh | `EVENT_ID_DUPLICATE` |
| Kesalahan database saat menulis | `write_event` mengembalikan error; use case membatalkan transaksi (kind `Internal`, 500) | `OUTBOX_DB` |
| Nama Consumer ganda | `Dispatcher::new` gagal saat startup | `CONSUMER_NAME_DUPLICATE` |
| Consumer `Retryable` | Coba ulang dengan Retry_Delay; Consumer yang sudah berhasil tidak dipanggil lagi | kode Consumer |
| Consumer `Permanent`, versi tak didukung, atau usia ≥ 72 jam | Event mati, log `error`, tidak dicoba lagi | kode Consumer / `EVENT_VERSION_UNSUPPORTED` |
| Consumer panic | Panic di dalam `handle` menjatuhkan Attempt job `outbox_dispatch`; Supervisor memulai ulang dengan Backoff; Event kembali tersedia setelah Lease habis (≤ 60 s) | — |
| Lease berpindah | Hasil diabaikan, log `warn` | — |
| `LISTEN` terputus | Polling 1 detik tetap menjalankan putaran; sambung ulang di latar | — |
| Database tidak terjangkau saat dispatch | `run_until_cancelled` mengembalikan error `OUTBOX_DB`; Supervisor Backoff 100 ms → 30 s | `OUTBOX_DB` |

Panic di Consumer yang konsisten pada Event yang sama akan membuat job `outbox_dispatch` Broken (Supervisor, SPEC-003) dan menghentikan semua pengantaran. Itu diterima untuk v1.0 karena panic berarti bug yang harus diperbaiki, dan peringatan Broken muncul. Menangkap panic per Consumer (agar satu Event bermasalah tidak menghentikan antrean) ditinjau lagi bila terjadi di produksi (lihat Keputusan terbuka 5).

## Testing Strategy

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-055 | P3: `retry_delay` dan `on_failure` untuk masukan acak | Unit (PBT) | Req 5.5, 5.6, 10.2 |
| TC-056 | P7: validasi amplop dengan masukan acak dan kasus tetap (kunci terlarang bersarang, 64 KiB tepat dan lebih satu byte, aktor salah) | Unit (PBT) | Req 2, 10.2 |
| TC-057 | P1, P8: `write_event` di transaksi yang di-commit, di-rollback, dan ID ganda | Integrasi (PostgreSQL 18) | Req 3, 10.1 |
| TC-058 | Pengantaran normal: Event ke dua Consumer berlangganan, ke Consumer tak berlangganan tidak dipanggil, tanpa pelanggan → diproses + log `warn` | Integrasi | Req 4.4, 5.1–5.4, 5.9 |
| TC-059 | P2: satu Consumer gagal retryable sementara yang lain sukses; yang sukses tidak dipanggil ulang; jeda 2, 4, 8 detik tercapai di waktu virtual | Integrasi | Req 5.3, 5.5, 10.3 |
| TC-060 | P5, P6: dua Dispatcher paralel tidak memproses Event yang sama bersamaan; Lease habis → diambil lagi; hasil dari Lease lama diabaikan | Integrasi | Req 5.2, 5.7, 5.8 |
| TC-061 | P4: kegagalan permanen, versi tak didukung, dan usia 72 jam → mati + log `error`; tidak diambil lagi; `queue_stats` benar | Integrasi | Req 4.5, 5.6, 7.1, 7.4 |
| TC-062 | QS-3: Consumer gagal 2 jam virtual lalu pulih → semua Event terkirim, 0 hilang, tidak ada yang terkirim dua kali dengan sukses | Integrasi (ketahanan) | Req 5, 10.3 |
| TC-063 | `LISTEN/NOTIFY`: Event diantar < 2 s setelah commit (p95 dari 200 Event); koneksi `LISTEN` diputus → polling tetap mengantar | Integrasi | Req 6 |
| TC-064 | P9: `purge_processed` per kelompok, memeriksa yang dihapus dan yang tetap | Integrasi | Req 7.2, 7.3 |
| TC-065 | `gate-migrations`: migrasi dari nol di PostgreSQL 18, `.sqlx/` mutakhir, uji arsitektur awalan `outbox_` | CI | Req 8 |
| TC-030 | (dari `05-rencana-uji.md`) Consumer yang panic berulang pada job `outbox_dispatch` sungguhan: restart dengan Backoff, setelah batas ditandai Broken, job lain tetap jalan | Integrasi (ketahanan) | Req 9.4 |
| TC-066 | `app-worker`: startup tanpa `DATABASE_URL` atau database mati → kode keluar ≠ 0 dan pesan tanpa kata sandi; dengan database, job `outbox_dispatch` dan `outbox_cleanup` berstatus Running di `HealthRegistry` | Integrasi (proses) | Req 9.1–9.3, 9.5 |
| TC-067 | Cakupan ≥ 90 % dan skor mutasi ≥ 80 % pada `outbox`; semua item publik berdokumen | CI | Req 10.4, 10.5 |

Uji integrasi memakai `#[sqlx::test]` (database sementara per uji dari service CI `postgres:18`) dan `ManualClock` dari `shared-kernel`.

## Keputusan terbuka

Harus dijawab sebelum status **Disetujui**:

1. **ADR-009 (Transactional outbox)** masih berstatus Diusulkan di `../../sad.md` 9, padahal spec ini bergantung padanya. Usulan: **setujui ADR-009** dan catat resminya di `../../../04-arsitektur.md` bagian 5, sama seperti ADR-010 saat SPEC-002.
2. **Pelacakan pengiriman per Consumer.** Pilihan A: kolom `delivered_to text[]` pada satu baris (usulan); pilihan B: satu status `processed_at` per Event sehingga semua Consumer dipanggil ulang setiap kali ada yang gagal (lebih sederhana, tetapi Audit dipanggil berulang saat SMTP mati). Usulan: **A**. Konsumen tetap harus idempoten (pengaman untuk crash), tetapi pada operasi normal Consumer yang sudah berhasil tidak dipanggil lagi. Konsekuensinya Consumer dipanggil berurutan dalam satu putaran per Event, dan bila satu Consumer gagal permanen maka Event ditandai mati walau Consumer lain masih punya giliran retryable di putaran itu; ini diterima karena hanya ada dua sampai tiga Consumer dan Event mati terlihat serta dapat diputar ulang (Keputusan 4).
3. **Angka kebijakan.** Coba ulang sampai usia Event 72 jam, jeda maksimum 15 menit, Lease 60 detik, retensi 30 hari setelah diproses. Usulan: **pakai angka itu** sebagai konstanta kode (bukan konfigurasi), dan ubah lewat spec bila perlu. 72 jam menutup akhir pekan tanpa admin; 30 hari cukup untuk menelusuri masalah dan membatasi data pribadi di payload.
4. **Memutar ulang Event mati.** Event mati hanya ditandai, dicatat, dan terlihat di statistik; perintah operator untuk memutarnya ulang atau menghapusnya (`app-cli outbox retry|discard`) membutuhkan `app-cli`. Usulan: **ditunda ke SPEC-040**; sementara itu operator memakai SQL manual yang didokumentasikan di runbook.
5. **Panic di Consumer.** Panic di `handle` menjatuhkan job `outbox_dispatch` (Error Handling di atas). Usulan: **terima dulu**, karena panic adalah bug dan Supervisor melaporkannya. Alternatif (menangkap panic per Consumer dengan `catch_unwind` atau task per pemanggilan, lalu menghitungnya sebagai `Permanent`) ditambahkan bila terbukti perlu.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
