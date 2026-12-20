# Requirements Document — SPEC-003 Supervisor dan isolasi kegagalan

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Disetujui |

## Introduction

Spec ini membangun lapis 2 isolasi kegagalan ala Erlang/OTP (ADR-014, `../../sad.md` 8.13): crate `supervisor` yang menjalankan setiap pekerjaan latar sebagai task terpisah, menangkap panic dan kegagalannya, memulai ulang dengan jeda bertambah, menandai pekerjaan yang terus gagal sebagai rusak tanpa mengganggu pekerjaan lain, mengekspos status kesehatannya, dan mematikan semuanya dengan rapi. Spec ini juga membuat kerangka `app-worker` (runtime, penjadwal periodik, penanganan sinyal) sebagai tempat semua job berikutnya didaftarkan.

Rujukan: ADR-014 · `../../sad.md` 8.13, QS-8 · `../../engineering-standards.md` 2.4a · `../../module-map.md` 2.2 (`supervisor`, `app-worker`), 2.4 · `../../context-map.md` 5.1 · Q-15, Q-16 · TC-030.

**Bergantung pada:** SPEC-001 (workspace, lint `disallowed-methods`, gate CI), SPEC-002 (`Clock`, `Timestamp`).

**Di luar ruang lingkup:** lapis 1 permintaan HTTP, yaitu `CatchPanicLayer`, batas waktu, dan batas konkurensi (SPEC-005, termasuk TC-029); lapis 3 proses, yaitu unit systemd, `Restart=always`, `WatchdogSec`, dan uji `kill -9` (SPEC-040, TC-031); isi job nyata seperti outbox dan kedaluwarsa pesanan (SPEC-004, SPEC-023); pemisahan pool koneksi database (dibuat bersama job pertama yang memakai DB di SPEC-004 dan SPEC-005); endpoint `/ready` dan metrik (SPEC-005, memakai snapshot kesehatan dari spec ini).

## Glossary

- **Supervisor**: komponen di crate `supervisor` yang memiliki dan mengawasi semua Job.
- **Job**: pekerjaan latar berumur panjang yang didaftarkan lewat `spawn_supervised`; harus idempoten.
- **Attempt**: satu kali Job dijalankan, dari mulai sampai berhenti, gagal, atau panic.
- **Restart_Policy**: aturan restart sebuah Job: mode, jeda awal, jeda maksimum, faktor, intensitas, dan waktu stabil.
- **Backoff**: jeda sebelum Attempt berikutnya, bertambah setiap kegagalan beruntun.
- **Broken**: status Job yang melewati batas intensitas restart; tidak dimulai ulang lagi sampai proses dimulai ulang.
- **Health_Registry**: pencatat status dan hitungan setiap Job yang dapat dibaca oleh crate lain.
- **Grace_Period**: batas waktu bagi Job untuk berhenti sendiri saat shutdown sebelum dipaksa berhenti.
- **Worker**: proses `app-worker`.

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci (WHEN, IF … THEN, WHILE, WHERE, THE … SHALL) dalam bahasa Inggris, isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Batas crate dan satu-satunya pintu spawn

**User Story:** Sebagai pengembang, saya ingin semua task latar lahir dari satu tempat, agar tidak ada task liar yang kegagalannya tak terpantau.

#### Acceptance Criteria
1. THE Supervisor SHALL berada di crate `supervisor` yang hanya bergantung pada `shared-kernel` di antara crate workspace, sesuai `../../context-map.md` 5.1.
2. THE Supervisor SHALL menjadi satu-satunya crate yang memanggil `tokio::spawn` atau `std::thread::spawn`, melalui pengecualian `#[allow]` setempat.
3. WHEN kode di crate lain memanggil `tokio::spawn` atau `std::thread::spawn`, THE CI SHALL menggagalkan gate lint dengan pesan yang merujuk ADR-014.
4. THE Supervisor SHALL tidak bergantung pada `sqlx`, `axum`, atau crate domain mana pun.

### Requirement 2 — Menjalankan Job dan menangkap kegagalan

**User Story:** Sebagai pemilik toko, saya ingin satu job yang bermasalah tidak menghentikan job lain, agar email, pembatalan pesanan otomatis, dan pekerjaan lain tetap berjalan.

#### Acceptance Criteria
1. WHEN `spawn_supervised` dipanggil dengan nama unik, Restart_Policy, dan fungsi pembuat Job, THE Supervisor SHALL menjalankan Job sebagai task Tokio terpisah dan mengembalikan JobHandle.
2. IF nama Job sudah terdaftar, THEN THE Supervisor SHALL menolak pendaftaran dengan error `JOB_NAME_DUPLICATE` tanpa memengaruhi Job yang sudah berjalan.
3. IF sebuah Attempt panic, THEN THE Supervisor SHALL menangkap panic itu pada batas task, mencatat nama Job, nomor Attempt, dan pesan panic, lalu memperlakukannya sebagai kegagalan Attempt.
4. IF sebuah Attempt mengembalikan error, THEN THE Supervisor SHALL mencatat nama Job, nomor Attempt, dan kode error, lalu memperlakukannya sebagai kegagalan Attempt.
5. WHEN sebuah Job panic atau gagal, THE Supervisor SHALL tidak mengubah jalannya Job lain maupun task di luar pengawasan Supervisor.
6. THE Supervisor SHALL memberi setiap Attempt sebuah JobContext berisi nama Job, nomor Attempt, dan token pembatalan.

### Requirement 3 — Kebijakan restart

**User Story:** Sebagai pemilik platform, saya ingin job yang gagal dicoba lagi dengan jeda yang masuk akal, dan yang terus gagal dihentikan dengan peringatan, agar tidak ada loop restart yang membebani VPS kecil.

#### Acceptance Criteria
1. THE Restart_Policy SHALL mendukung mode `Always` (restart setelah Attempt berhenti dengan cara apa pun selama belum dibatalkan) dan `OnFailure` (restart hanya setelah error atau panic).
2. WHEN sebuah Attempt gagal, THE Supervisor SHALL menunggu Backoff sebelum Attempt berikutnya, dengan jeda awal 100 ms yang dikali dua setiap kegagalan beruntun sampai maksimum 30 detik.
3. WHEN sebuah Attempt telah berjalan tanpa gagal selama waktu stabil (bawaan 60 detik), THE Supervisor SHALL mengembalikan hitungan kegagalan beruntun ke nol sehingga Backoff berikutnya kembali 100 ms.
4. IF sebuah Job mengalami lebih dari 5 kegagalan dalam jendela 60 detik (kegagalan keenam menyebabkan Broken, jadi paling banyak 5 restart), THEN THE Supervisor SHALL menandai Job sebagai Broken, berhenti memulai ulang Job itu, dan mencatat peringatan tingkat `error`.
5. WHILE sebuah Job berstatus Broken, THE Supervisor SHALL tetap menjalankan semua Job lain tanpa perubahan.
6. WHERE sebuah Job memberi Restart_Policy sendiri, THE Supervisor SHALL memakai nilai itu menggantikan nilai bawaan, dan SHALL menolak nilai yang tidak masuk akal (jeda awal nol, jeda maksimum di bawah jeda awal, intensitas nol) dengan error `RESTART_POLICY_INVALID`.
7. THE Supervisor SHALL menghitung semua jeda dan jendela dengan jam monoton, bukan jam kalender, agar perubahan jam sistem tidak memengaruhi restart.

### Requirement 4 — Kesehatan dan hitungan

**User Story:** Sebagai admin dan operator, saya ingin tahu job mana yang sehat, agar masalah terlihat sebelum pelanggan mengeluh.

#### Acceptance Criteria
1. THE Health_Registry SHALL menyimpan untuk setiap Job: status (`Starting`, `Running`, `Backoff`, `Broken`, `Stopped`), jumlah Attempt, jumlah restart, jumlah panic, jumlah error, waktu mulai Attempt terakhir, dan waktu serta kode kegagalan terakhir.
2. THE Health_Registry SHALL mengambil semua waktu dari `Clock` (SPEC-002), sehingga dapat disimulasikan di uji.
3. THE Health_Registry SHALL menyediakan `snapshot()` yang mengembalikan salinan konsisten semua Job dan tidak dapat dipakai untuk mengubah status.
4. THE Health_Registry SHALL menyediakan penilaian ringkas `Healthy` (semua Job Running atau Starting), `Degraded` (ada Job Backoff atau Broken), dan `Stopped` (shutdown selesai).
5. THE Health_Registry SHALL tidak menyimpan atau mencatat data pribadi; pesan panic dipotong maksimum 200 karakter dan hanya masuk ke log, bukan snapshot.

### Requirement 5 — Shutdown rapi

**User Story:** Sebagai operator, saya ingin worker berhenti tanpa memotong pekerjaan di tengah transaksi, agar pembaruan versi tidak meninggalkan data setengah jadi.

#### Acceptance Criteria
1. WHEN shutdown diminta, THE Supervisor SHALL membatalkan token semua Job dan berhenti memulai Attempt baru.
2. WHEN token dibatalkan saat Job sedang menunggu Backoff, THE Supervisor SHALL menghentikan penantian segera tanpa menunggu jeda selesai.
3. WHEN semua Job selesai dalam Grace_Period (bawaan 20 detik), THE Supervisor SHALL mengembalikan laporan yang menyatakan semua Job berhenti dengan rapi.
4. IF sebuah Job belum selesai setelah Grace_Period, THEN THE Supervisor SHALL menghentikan paksa Job itu, mencatat namanya pada tingkat `warn`, dan menyertakannya di laporan.
5. WHEN shutdown selesai, THE Supervisor SHALL tidak menyisakan task Job yang berjalan, dan Health_Registry SHALL melaporkan `Stopped`.
6. IF `spawn_supervised` dipanggil setelah shutdown dimulai, THEN THE Supervisor SHALL menolaknya dengan error `SUPERVISOR_STOPPING`.

### Requirement 6 — Kerangka `app-worker`

**User Story:** Sebagai pengembang, saya ingin tempat tetap untuk mendaftarkan job, agar setiap job baru cukup satu fungsi dan satu baris pendaftaran.

#### Acceptance Criteria
1. THE Worker SHALL berjalan di runtime Tokio, menginisialisasi log terstruktur JSON, membuat Supervisor, dan mendaftarkan semua Job melalui satu fungsi pendaftaran di modul `jobs`.
2. THE Worker SHALL menyediakan `scheduler::periodic` yang menjalankan sebuah fungsi setiap interval tetap, melewati tick yang terlewat alih-alih menumpuknya, dan berhenti segera saat token dibatalkan.
3. IF fungsi yang dijadwalkan mengembalikan error atau panic, THEN THE scheduler SHALL meneruskannya ke Supervisor sebagai kegagalan Attempt, sehingga berlaku kebijakan restart.
4. WHEN Worker menerima SIGTERM atau SIGINT, THE Worker SHALL meminta shutdown Supervisor dan keluar dengan kode 0 bila semua Job berhenti rapi.
5. IF startup Worker gagal (mis. inisialisasi log), THEN THE Worker SHALL keluar dengan kode bukan nol dan pesan yang jelas.
6. THE Worker SHALL tidak memanggil `tokio::spawn` atau `std::thread::spawn` langsung.

### Requirement 7 — Pengamatan

**User Story:** Sebagai operator, saya ingin setiap restart dan kegagalan terlihat di log, agar penyebabnya bisa dilacak.

#### Acceptance Criteria
1. WHEN sebuah Attempt dimulai, gagal, atau panic, THE Supervisor SHALL menulis log terstruktur berisi `job`, `attempt`, dan hasilnya, tanpa data pribadi.
2. WHEN sebuah Job menjadi Broken, THE Supervisor SHALL menulis log tingkat `error` berisi `job`, jumlah kegagalan, dan jendela waktunya.
3. THE Supervisor SHALL menulis log restart dan Backoff pada tingkat `warn` dan siklus normal pada tingkat `debug` atau `info`.

### Requirement 8 — Uji ketahanan dan kualitas

**User Story:** Sebagai pemilik platform, saya ingin janji "satu kegagalan tidak menjatuhkan yang lain" dibuktikan mesin di setiap PR, bukan hanya ditulis di dokumen.

#### Acceptance Criteria
1. THE CI SHALL menjalankan gate `gate-resilience` pada setiap PR dan menggagalkan PR bila salah satu ujinya gagal.
2. THE Supervisor SHALL memiliki uji berbasis properti (`proptest`) untuk setiap Correctness Property di design yang bersifat logika murni.
3. THE uji ketahanan SHALL memakai waktu virtual (`tokio::time::pause`) sehingga seluruhnya selesai dalam hitungan detik tanpa `sleep` nyata.
4. THE Supervisor SHALL memiliki cakupan uji baris ≥ 90 % dan skor mutasi ≥ 80 % (`cargo-mutants`), karena menjadi dasar ketahanan semua job.
5. THE Supervisor SHALL memiliki komentar dokumentasi `///` pada setiap item publik, termasuk bagian `# Errors` untuk fungsi yang bisa gagal.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Disetujui Neppo | Neppo |
