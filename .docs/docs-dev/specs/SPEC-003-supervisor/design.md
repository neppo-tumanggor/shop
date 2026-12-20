# Design Document — SPEC-003 Supervisor dan isolasi kegagalan

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | 2026-12-20 | Neppo | Ditinjau |

## Overview

Crate `supervisor` (±200–300 baris logika) menerapkan strategi **one_for_one** dari OTP di atas `tokio::task::JoinSet` dan `tokio_util::sync::CancellationToken`, tanpa library actor (ADR-014). Setiap Job punya satu *loop pengawas* sendiri yang menjalankan Attempt sebagai task terpisah, menunggu hasilnya, memutuskan restart lewat **mesin keputusan murni** (`RestartTracker`, tanpa I/O dan tanpa waktu nyata sehingga bisa diuji dengan `proptest`), lalu tidur sampai Backoff selesai. Status ditulis ke `HealthRegistry` yang dibaca oleh `app-api` (SPEC-005) untuk `/ready` dan metrik.

`app-worker` mendapat kerangka: bootstrap runtime, `scheduler::periodic`, penanganan sinyal, dan satu fungsi `jobs::register_all` tempat job berikutnya didaftarkan.

Memenuhi Requirement 1–8.

## Architecture

```
backend/crates/supervisor/
├── Cargo.toml          # tokio (rt, time, sync, macros), tokio-util, tracing, thiserror, shared-kernel
└── src/
    ├── lib.rs          # re-export publik: Supervisor, SupervisorHandle, spawn_supervised, RestartPolicy, ...
    ├── policy.rs       # RestartPolicy, RestartMode, RestartTracker, Decision   (murni, Req 3)
    ├── health.rs       # JobStatus, JobHealth, HealthRegistry, HealthSummary   (Req 4)
    ├── job.rs          # JobContext, JobError, JobResult, JobHandle            (Req 2)
    ├── runner.rs       # loop pengawas per Job: Attempt → hasil → keputusan → tidur (Req 2, 3, 7)
    └── shutdown.rs     # Supervisor::shutdown, ShutdownReport                  (Req 5)

backend/crates/app-worker/src/
├── main.rs             # bootstrap, sinyal, exit code
├── scheduler.rs        # periodic(...)
└── jobs/mod.rs         # register_all(&SupervisorHandle) — kosong + satu job contoh `heartbeat`
```

```
                 ┌───────────────────── Supervisor (JoinSet, CancellationToken) ─────────────────────┐
 spawn_supervised│                                                                                    │
 ───────────────►│  runner[job A] ──► Attempt task ──► Ok / Err / panic ─┐                            │
                 │       ▲                                                ▼                            │
                 │       └── tidur Backoff ◄── RestartTracker.on_exit() ─┴─► Restart(delay) | Broken │
                 │  runner[job B] ...   (tidak saling melihat; satu_untuk_satu)                       │
                 └──────────────────────────────┬─────────────────────────────────────────────────────┘
                                                ▼ tulis status
                                        HealthRegistry ──► snapshot() ──► app-api /ready, metrik (SPEC-005)
```

Posisi: lapis 2 pada tabel `../../sad.md` 8.13; graf dependensi `app-worker → supervisor → shared-kernel` sudah diizinkan di `../../context-map.md` 5.1.

## Components and Interfaces

### Dependensi (Req 1.1, 1.4)

| Crate | Fitur | Alasan |
|-------|-------|--------|
| `shared-kernel` | — | `Clock`, `Timestamp` untuk waktu di status |
| `tokio` | `rt`, `time`, `sync`, `macros` (+ `test-util` di dev) | Task, tidur, kanal; waktu virtual untuk uji |
| `tokio-util` | — | `CancellationToken` |
| `tracing` | — | Log terstruktur |
| `thiserror` | — | Error bertipe |
| `proptest` | dev | Uji properti |

`app-worker` menambah `tokio` dengan fitur `rt-multi-thread`, `signal`, `macros` dan `tracing-subscriber` (JSON). Uji arsitektur SPEC-001 sudah memastikan `supervisor` hanya bergantung pada `shared-kernel`.

### C1. Kebijakan restart: `policy.rs` (Req 3) — murni

```rust
pub enum RestartMode { Always, OnFailure }

#[derive(Clone, Debug)]
pub struct RestartPolicy {
    pub mode: RestartMode,            // bawaan: Always (job periodik berumur panjang)
    pub initial_delay: Duration,      // 100 ms
    pub max_delay: Duration,          // 30 s
    pub factor: u32,                  // 2
    pub max_failures: u32,            // 5  → kegagalan ke-6 dalam jendela = Broken
    pub window: Duration,             // 60 s
    pub stable_after: Duration,       // 60 s
}
impl RestartPolicy { pub fn validate(&self) -> Result<(), SupervisorError>; }   // RESTART_POLICY_INVALID
impl Default for RestartPolicy { /* nilai di atas */ }

pub enum ExitKind { Finished, Failed, Panicked }
pub enum Decision { Restart { after: Duration }, Broken { failures_in_window: u32 }, Stop }

/// Mesin keputusan: tidak membaca jam, tidak tidur, tidak melakukan I/O.
pub struct RestartTracker { /* consecutive: u32, recent: VecDeque<Duration> */ }
impl RestartTracker {
    pub fn new(policy: RestartPolicy) -> Self;
    /// `now` = jam monoton sejak runner mulai; `ran_for` = lama Attempt berjalan.
    pub fn on_exit(&mut self, kind: ExitKind, now: Duration, ran_for: Duration) -> Decision;
}
```

Aturan `on_exit`:
1. `Finished` + `OnFailure` → `Stop`. `Finished` + `Always` → dihitung seperti kegagalan tanpa label error (mencegah loop sibuk), tetapi tidak menaikkan hitungan panic/error di health.
2. Bila `ran_for ≥ stable_after`, `consecutive = 0` dan `recent` dikosongkan sebelum kegagalan ini dicatat.
3. Catat `now` ke `recent`, buang entri lebih tua dari `window`. Bila `recent.len() > max_failures` → `Broken`.
4. Selain itu `consecutive += 1` dan `after = min(initial_delay × factor^(consecutive−1), max_delay)` (aritmetika jenuh) → `Restart`.

Nilai bawaan "Always" cocok untuk job periodik yang bila berhenti sendiri tanpa dibatalkan berarti ada yang salah. Job sekali jalan memakai `OnFailure`.

### C2. Job: `job.rs` (Req 2)

```rust
pub struct JobContext { pub name: &'static str, pub attempt: u32, pub cancel: CancellationToken }
impl JobContext { pub fn cancelled(&self) -> impl Future<Output = ()>; pub fn is_cancelled(&self) -> bool; }

#[derive(Debug, thiserror::Error)]
#[error("{code}")]
pub struct JobError { pub code: &'static str, #[source] pub source: Option<Box<dyn Error + Send + Sync>> }
pub type JobResult = Result<(), JobError>;

pub struct JobHandle { /* nama, pembaca status */ }
impl JobHandle { pub fn name(&self) -> &'static str; pub fn status(&self) -> JobStatus; }
```

Kontrak Job (didokumentasikan di `///` dan `engineering-standards.md` 2.4a): **idempoten**, memakai `ctx.cancelled()` di titik tunggu agar bisa berhenti rapi, dan tidak memegang kunci melintasi `.await`.

### C3. Supervisor dan spawn: `lib.rs`, `runner.rs` (Req 1, 2, 3, 7)

```rust
pub struct Supervisor { /* JoinSet runner, token induk, registry, clock */ }
#[derive(Clone)] pub struct SupervisorHandle { /* Arc ke bagian yang boleh dipakai bersama */ }

impl Supervisor {
    pub fn new(clock: Arc<dyn Clock>) -> Self;
    pub fn handle(&self) -> SupervisorHandle;
    pub fn health(&self) -> HealthRegistry;                       // dapat di-clone, hanya-baca
    pub async fn shutdown(self, grace: Duration) -> ShutdownReport;
}

/// Satu-satunya cara membuat task latar (ADR-014).
pub fn spawn_supervised<F, Fut>(
    sup: &SupervisorHandle, name: &'static str, policy: RestartPolicy, make_job: F,
) -> Result<JobHandle, SupervisorError>
where F: Fn(JobContext) -> Fut + Send + Sync + 'static,
      Fut: Future<Output = JobResult> + Send + 'static;
```

Bentuk fungsi bebas dengan `SupervisorHandle` dipilih agar sesuai `engineering-standards.md` 2.4a (`spawn_supervised(nama, kebijakan, fn)`), dengan tambahan handle eksplisit sebagai ganti state global (lebih mudah diuji).

Loop pengawas per Job (`runner::run`):

```
tracker = RestartTracker::new(policy); attempt = 0
loop {
  if token.is_cancelled() { set(Stopped); break }
  attempt += 1; set(Starting→Running); mulai = Instant::now()
  hasil = spawn(make_job(ctx)).await          // satu-satunya tokio::spawn; JoinError::is_panic() → Panicked
  ran_for = mulai.elapsed()
  kind = Finished | Failed(code) | Panicked(pesan ≤ 200 karakter)
  catat log + health
  match tracker.on_exit(kind, now, ran_for) {
     Stop                 => set(Stopped); break
     Broken{..}           => set(Broken); log error; break      // runner berhenti; Job lain tak terpengaruh
     Restart{after}       => set(Backoff); select! { sleep(after) => {}, token.cancelled() => { set(Stopped); break } }
  }
}
```

- Panic ditangkap dengan **memisahkan Attempt ke task tersendiri** dan membaca `JoinError`, bukan `catch_unwind`; ini juga menangkap panic di task turunan yang di-`await` dan tidak memerlukan `UnwindSafe`. Prasyarat: `panic = "unwind"` (SPEC-001, Req 2.5).
- Jam: `tokio::time::Instant` (monoton, ikut `pause()` di uji). `Clock` hanya untuk cap waktu di `JobHealth` (Req 3.7, 4.2).
- Pembatalan saat Attempt berjalan: token anak diteruskan lewat `JobContext`; Job yang patuh kembali sendiri. Setelah Grace_Period task dihentikan paksa lewat `abort()` (C5).

### C4. Kesehatan: `health.rs` (Req 4)

```rust
pub enum JobStatus { Starting, Running, Backoff { next_attempt_in: Duration }, Broken, Stopped }

pub struct JobHealth {
    pub name: &'static str, pub status: JobStatus,
    pub attempts: u64, pub restarts: u64, pub panics: u64, pub errors: u64,
    pub last_started_at: Option<Timestamp>,
    pub last_failure_at: Option<Timestamp>, pub last_failure_code: Option<&'static str>,
}
pub enum HealthSummary { Healthy, Degraded, Stopped }

#[derive(Clone)] pub struct HealthRegistry { /* Arc<RwLock<..>> */ }   // kunci tidak melintasi .await
impl HealthRegistry { pub fn snapshot(&self) -> Vec<JobHealth>; pub fn summary(&self) -> HealthSummary; }
```

Fitur `serde` opsional (bawaan mati) agar SPEC-005 dapat mengirim `JobHealth` sebagai JSON. `last_failure_code` hanya berisi kode stabil (`PANIC`, `JOB_ERROR` atau kode dari `JobError`), tidak pernah pesan bebas.

### C5. Shutdown: `shutdown.rs` (Req 5)

```rust
pub struct ShutdownReport { pub clean: Vec<&'static str>, pub aborted: Vec<&'static str> }
impl Supervisor { pub async fn shutdown(self, grace: Duration) -> ShutdownReport; }
```

Langkah: batalkan token induk → tunggu `JoinSet` sampai habis atau `grace` → sisa runner di-`abort()` dan dicatat `warn` → status semua Job `Stopped`. `spawn_supervised` setelah ini mengembalikan `SUPERVISOR_STOPPING`. Bawaan `grace` = 20 detik, lebih kecil dari `TimeoutStopSec` systemd (SPEC-040) supaya systemd tidak perlu `SIGKILL`.

### C6. `app-worker` (Req 6)

```rust
// scheduler.rs
pub fn periodic<F, Fut>(every: Duration, tick: F) -> impl Fn(JobContext) -> BoxFuture<JobResult>
where F: Fn(&JobContext) -> Fut + Send + Sync + 'static, Fut: Future<Output = JobResult> + Send;
```

- Memakai `tokio::time::interval` dengan `MissedTickBehavior::Skip`; tick pertama langsung dijalankan.
- Loop: `select! { cancelled => return Ok(()), _ = interval.tick() => tick(&ctx).await? }`. Error dari `tick` diteruskan (Req 6.3), panic jatuh ke Supervisor.
- Job periodik didaftarkan dengan `RestartPolicy::default()` (mode `Always`).

```rust
// main.rs (garis besar)
#[tokio::main] async fn main() -> ExitCode {
    init_tracing()?;                                   // JSON, request_id/job di field
    let sup = Supervisor::new(Arc::new(SystemClock));
    jobs::register_all(&sup.handle())?;                // SPEC-004+ menambah job di sini
    wait_for_signal().await;                           // SIGTERM | SIGINT (tokio::signal)
    let report = sup.shutdown(Duration::from_secs(20)).await;
    exit_code(report)                                  // 0 bila aborted kosong
}
```

`jobs::register_all` berisi satu job `heartbeat` (log `debug` tiap 30 detik) sebagai bukti kerja dan contoh pola; dihapus saat job nyata pertama masuk (SPEC-004). Pool DB tidak dibuat di sini (di luar ruang lingkup).

### C7. Lint dan CI (Req 1.2, 1.3, 8.1)

- `clippy.toml` sudah memuat `disallowed-methods` untuk `tokio::spawn` dan `std::thread::spawn` (SPEC-001). Tambahkan `#[allow(clippy::disallowed_methods, reason = "satu-satunya pintu spawn (ADR-014)")]` hanya di `runner.rs`.
- `tokio::task::spawn_blocking` **tidak** dilarang: ia dipakai sesaat di dalam permintaan HTTP (mis. hash Argon2, `engineering-standards.md` 2.3) dan bukan task berumur panjang.
- `.github/workflows/ci.yml`: ganti job `gate-resilience` yang dilewati dengan job nyata yang menjalankan `cargo nextest run -p supervisor -p app-worker --profile resilience` (uji bertanda `resilience_*`), dan masukkan ke `needs` `ci-ok`. Nama job disesuaikan (hapus "dilewati").

## Data Models

Tidak ada tabel dan tidak ada migrasi. State Job hanya di memori dan sengaja boleh hilang saat restart proses, karena kemajuan pekerjaan nyata ada di PostgreSQL (outbox, `FOR UPDATE SKIP LOCKED`; `../../sad.md` 8.2).

## Correctness Properties

- **P1 — Isolasi (Req 2.5, 3.5):** Untuk setiap himpunan Job dan setiap pola kegagalan (panic, error, Broken) pada himpunan bagian, setiap Job di luar himpunan bagian itu menyelesaikan jumlah iterasi yang sama seperti bila tidak ada Job lain yang gagal.
- **P2 — Backoff (Req 3.2):** Untuk setiap rangkaian kegagalan beruntun ke-n, `after(n) = min(initial × factor^(n−1), max)`; deret ini tidak menurun, tidak pernah nol, dan tidak pernah melebihi `max_delay`, termasuk saat `n` sangat besar (tanpa overflow).
- **P3 — Intensitas (Req 3.4):** Untuk setiap deretan waktu kegagalan, hasil Broken terjadi tepat ketika ada lebih dari `max_failures` kegagalan dalam sebuah jendela `window`; deretan yang jarak antar-kegagalannya > `window` tidak pernah menghasilkan Broken.
- **P4 — Reset stabil (Req 3.3):** Untuk setiap Job yang berjalan ≥ `stable_after` sebelum gagal, jeda berikutnya sama dengan `initial_delay` dan hitungan jendela dimulai dari satu.
- **P5 — Mode (Req 3.1):** Untuk setiap deret kejadian, `OnFailure` tidak pernah menghasilkan Restart setelah `Finished`, dan `Always` selalu menghasilkan Restart atau Broken (tidak pernah Stop) selama belum dibatalkan.
- **P6 — Absorbing (Req 3.4, 4.1):** Untuk setiap rangkaian kejadian, begitu Job berstatus Broken atau Stopped, status itu tidak berubah lagi oleh kejadian apa pun selain shutdown (Broken→Stopped).
- **P7 — Shutdown tuntas (Req 5.1–5.5):** Untuk setiap himpunan Job (patuh, lambat, panic, sedang Backoff), setelah `shutdown` kembali tidak ada task Job yang hidup; Job yang patuh dilaporkan `clean`, yang melampaui grace dilaporkan `aborted`.
- **P8 — Pembatalan responsif (Req 5.2):** Untuk setiap Job yang sedang Backoff dengan jeda `d`, pembatalan membuat runner berhenti tanpa memajukan waktu virtual sebesar `d`.
- **P9 — Hitungan konsisten (Req 4.1):** Untuk setiap rangkaian Attempt, `attempts = restarts + 1` (atau `restarts` bila berhenti setelah gagal), dan `panics + errors ≤ attempts`.

P2–P5 diuji dengan `proptest` langsung pada `RestartTracker` (murni, ≥ 1.000 kasus). P1 dan P6–P9 diuji pada runtime dengan waktu virtual.

## Error Handling

| Situasi | Perilaku | Kode |
|---------|----------|------|
| Job panic | Ditangkap di batas task; Attempt dihitung gagal; restart sesuai kebijakan | `PANIC` (hanya di health/log) |
| Job mengembalikan `Err` | Dicatat dengan kode; restart sesuai kebijakan | kode dari `JobError` |
| Terlalu sering gagal | Job → Broken, `error` log, tidak dimulai lagi; Job lain jalan | — |
| Nama Job ganda | `spawn_supervised` gagal, Job lama tidak terganggu | `JOB_NAME_DUPLICATE` |
| Kebijakan tidak masuk akal | `spawn_supervised` gagal sebelum menjalankan apa pun | `RESTART_POLICY_INVALID` |
| Daftar setelah shutdown | Ditolak | `SUPERVISOR_STOPPING` |
| Job tak patuh saat shutdown | `abort()` setelah grace, dilaporkan | — |
| Lock `RwLock` health teracuni | Tidak mungkin menyebar: penulisan hanya mengubah struct sederhana tanpa panic; bila tetap terjadi, `snapshot` memakai data terakhir (`into_inner`) | — |

Prinsip: pengawas tidak boleh ikut mati karena Job. Kode runner tidak memakai `unwrap`/`expect`/`panic!` (Req lint SPEC-001); semua jalur `JoinError` ditangani, termasuk `is_cancelled()` akibat `abort()`.

Kegagalan di luar jangkauan spec ini (kehabisan memori, stack overflow, `abort`) menjatuhkan seluruh proses dan ditangani lapis 3 (systemd, SPEC-040) sebagaimana batasan di `../../sad.md` 8.13.

## Testing Strategy

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-045 | P2–P5: `RestartTracker` dengan deretan waktu dan hasil acak | Unit (PBT) | Req 3.1–3.4, 8.2 |
| TC-046 | P1: lima Job, dua panic berulang; tiga lainnya tetap berjalan dan hitungan iterasinya tak berubah | Integrasi (ketahanan, waktu virtual) | Req 2.3, 2.5, 3.5 |
| TC-030 | (dari `05-rencana-uji.md`) Job bergaya outbox panic berulang: restart dengan jeda bertambah, setelah batas ditandai Broken, Job lain tetap jalan | Integrasi (ketahanan) | Req 3.2, 3.4, 3.5 |
| TC-047 | Panic dan `Err` dicatat dengan nama Job dan nomor Attempt; jeda nyata 100 ms, 200 ms, 400 ms, … tercapai di waktu virtual; log tidak memuat data acak yang disisipkan di pesan > 200 karakter | Integrasi | Req 2.3, 2.4, 3.2, 4.5, 7.1 |
| TC-048 | Enam kegagalan dalam < 60 s → Broken, log `error`, tidak restart lagi; kegagalan berjarak > 60 s tidak pernah Broken | Integrasi | Req 3.4, 7.2 |
| TC-049 | Job berjalan stabil ≥ 60 s lalu gagal → jeda kembali 100 ms | Integrasi | Req 3.3 |
| TC-050 | Shutdown: Job patuh berhenti rapi; Job tak patuh di-abort setelah grace; pembatalan saat Backoff segera; daftar setelah shutdown ditolak | Integrasi | Req 5, 8.3 |
| TC-051 | `app-worker` sebagai proses: kirim SIGTERM → keluar kode 0 dalam < 5 s; startup gagal → kode ≠ 0 | Integrasi (proses) | Req 6.4, 6.5 |
| TC-052 | `scheduler::periodic`: interval tepat, tick terlewat dilewati, `Err`/panic diteruskan, berhenti saat dibatalkan | Integrasi (waktu virtual) | Req 6.2, 6.3 |
| TC-053 | `snapshot()` konsisten (P9), ringkasan Healthy/Degraded/Stopped, `Clock` simulasi menentukan cap waktu | Unit + integrasi | Req 4 |
| TC-054 | Cakupan ≥ 90 %, skor mutasi ≥ 80 % pada `supervisor`; semua item publik berdokumen | CI | Req 8.4, 8.5 |

TC-029 (panic di handler HTTP) dan TC-031 (`kill -9` proses di staging) tetap berlaku sebagai bukti ADR-014 tetapi membutuhkan `app-api` dan systemd; keduanya dipindahkan ke SPEC-005 dan SPEC-040 (Keputusan terbuka 1).

## Keputusan terbuka

Harus dijawab sebelum status **Disetujui**:

1. **Pembagian TC-029 dan TC-031.** Indeks lama menaruh TC-029 sampai TC-031 di SPEC-003, padahal TC-029 butuh `CatchPanicLayer` di `app-api` dan TC-031 butuh unit systemd dan staging. Usulan: **TC-029 pindah ke SPEC-005** (fondasi API), **TC-031 pindah ke SPEC-040** (deploy ke staging); SPEC-003 memegang TC-030 dan TC-045 sampai TC-054. Gate `gate-resilience` diaktifkan SPEC-003 dengan TC-030 dan TC-046–TC-053, lalu SPEC-005 menambah TC-029.
2. **Watchdog systemd (`WatchdogSec`).** Mengirim `sd_notify(WATCHDOG=1)` butuh crate `sd-notify` dan unit systemd yang belum ada. Usulan: **ditunda ke SPEC-040**; SPEC-003 hanya menyediakan `HealthRegistry::summary()` yang nanti dibaca loop watchdog (watchdog berhenti mengirim detak bila Worker `Degraded` karena Broken lebih dari batas waktu tertentu, bila itu diputuskan).
3. **Jenis restart.** OTP punya tiga: permanent, transient, temporary. Usulan: **hanya dua** (`Always`, `OnFailure`) karena `temporary` (jangan pernah restart) tidak punya pemakai nyata; bisa ditambah tanpa mengubah API lama.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
