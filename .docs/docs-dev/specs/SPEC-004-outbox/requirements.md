# Requirements Document — SPEC-004 Transactional outbox dan amplop event

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Disetujui |

## Introduction

Spec ini membangun crate `outbox`: cara semua konteks mengumumkan "sesuatu sudah terjadi" (pesanan dibuat, pembayaran dikonfirmasi, dan seterusnya) tanpa kehilangan kabar dan tanpa mengirim kabar untuk transaksi yang gagal. Event ditulis ke tabel `outbox_events` **dalam transaksi yang sama** dengan perubahan datanya (pola *transactional outbox*, ADR-009), lalu `app-worker` mengantarkannya ke konsumen (Notifikasi, Audit, Toko) dengan coba ulang yang aman. Spec ini juga membuat migrasi database pertama dan mengaktifkan gate CI `gate-migrations`.

Rujukan: ADR-009 (diusulkan) · `../../context-map.md` bagian 4 (amplop dan katalog event), 5.1 dan 5.2, R12, R14 · `../../sad.md` 6.5, 8.2 · `../../module-map.md` 2.2 (`outbox`), 2.4 (`outbox_dispatch`) · `../../engineering-standards.md` 2.4a, 2.5 · FR-039, FR-041, FR-042 · QS-3, QS-8 · Q-02, Q-15, Q-16 · RISK-015 (UU PDP).

**Bergantung pada:** SPEC-002 (`EventId`, `Clock`, `Timestamp`, `AdminUserId`, `CustomerId`), SPEC-003 (supervisor dan kerangka `app-worker`).

**Di luar ruang lingkup:** isi dan pengiriman email (SPEC-034), tabel dan penulisan log audit (SPEC-035), payload bertipe untuk setiap event (dibuat bersama spec produsennya, SPEC-020 dan seterusnya), perintah operator untuk memutar ulang event mati (`app-cli`, SPEC-040), endpoint metrik yang menampilkan statistik antrean (SPEC-005).

## Glossary

- **Outbox**: crate `outbox` dan tabel `outbox_events`.
- **Event**: fakta bisnis yang sudah terjadi, berupa amplop (id, type, version, occurred_at, actor, payload).
- **Writer**: fungsi `write_event` yang menulis Event di dalam transaksi pemanggil.
- **Dispatcher**: komponen yang mengambil Event yang belum diproses dan mengantarkannya ke Consumer.
- **Consumer**: pendengar Event yang mengimplementasikan `EventConsumer` (mis. Notifikasi, Audit).
- **Subscription**: pernyataan Consumer tentang tipe Event dan versi tertinggi yang ia dukung.
- **Lease**: penguncian sementara sebuah Event oleh satu Dispatcher selama diproses.
- **Dead_Event**: Event yang tidak akan dicoba lagi karena gagal permanen atau melewati batas usia coba ulang.
- **Retry_Delay**: jeda sebelum Event yang gagal dicoba lagi.
- **Forbidden_Field**: nama kolom payload yang dilarang (kata sandi, token, rahasia, kode 2FA).

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci (WHEN, IF … THEN, WHILE, WHERE, THE … SHALL) dalam bahasa Inggris, isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Batas crate

**User Story:** Sebagai pengembang, saya ingin semua konteks bisa menulis event tanpa mengenal siapa pendengarnya, agar Penjualan tidak bergantung pada Notifikasi atau Audit.

#### Acceptance Criteria
1. THE Outbox SHALL bergantung hanya pada `shared-kernel` di antara crate workspace, dan SHALL tidak bergantung pada `supervisor`, `notification`, `domain-audit`, atau crate domain.
2. THE Outbox SHALL memiliki dan hanya menyentuh tabel berawalan `outbox_`.
3. THE Outbox SHALL tidak melakukan I/O selain ke PostgreSQL, dan tidak memanggil `tokio::spawn` atau `std::thread::spawn`.
4. THE Dispatcher SHALL dapat dijalankan sebagai Job di bawah Supervisor tanpa Outbox mengenal Supervisor, dengan menerima token pembatalan dari pemanggil.

### Requirement 2 — Amplop dan validasi event

**User Story:** Sebagai pengembang, saya ingin satu bentuk event yang sama untuk semua konteks dan ditolak bila salah, agar konsumen tidak menerima data sembarangan.

#### Acceptance Criteria
1. THE Event SHALL memuat `id` (UUID v7 dari `EventId`), `type`, `version` (≥ 1), `occurred_at` (UTC, dari `Clock`), `actor` (jenis `admin`, `customer`, atau `system`, dengan id bila bukan `system`), dan `payload` (objek JSON), sesuai amplop di `../../context-map.md` bagian 4.
2. IF `type` tidak berbentuk PascalCase 3–64 karakter alfanumerik, THEN THE Writer SHALL menolak Event dengan error `EVENT_TYPE_INVALID`.
3. IF `payload` bukan objek JSON, THEN THE Writer SHALL menolak Event dengan error `EVENT_PAYLOAD_INVALID`.
4. IF `payload` yang diserialisasi melebihi 64 KiB, THEN THE Writer SHALL menolak Event dengan error `EVENT_PAYLOAD_TOO_LARGE`.
5. IF `payload` memuat Forbidden_Field pada kedalaman mana pun, THEN THE Writer SHALL menolak Event dengan error `EVENT_PAYLOAD_FORBIDDEN_FIELD` yang menyebut nama kolomnya tetapi tidak nilainya.
6. IF `actor` bukan `system` dan tidak punya id, atau `actor` `system` punya id, THEN THE Writer SHALL menolak Event dengan error `EVENT_ACTOR_INVALID`.
7. THE Outbox SHALL tidak pernah panic untuk masukan apa pun pada validasi ini.

### Requirement 3 — Penulisan atomik

**User Story:** Sebagai pemilik toko, saya ingin email dan log audit hanya muncul untuk perubahan yang benar-benar tersimpan, dan tidak pernah hilang untuk yang tersimpan.

#### Acceptance Criteria
1. WHEN `write_event` dipanggil dengan transaksi database milik pemanggil, THE Writer SHALL menyisipkan baris Event di transaksi itu dan tidak membuka koneksi atau transaksi sendiri.
2. IF transaksi pemanggil di-rollback, THEN THE Outbox SHALL tidak memuat Event yang ditulis di transaksi itu.
3. WHEN transaksi pemanggil di-commit, THE Outbox SHALL memuat semua Event yang ditulis di transaksi itu, dengan `processed_at` kosong dan `next_attempt_at` sama dengan `occurred_at`.
4. IF `EventId` yang sama ditulis dua kali, THEN THE Writer SHALL menolaknya dengan error `EVENT_ID_DUPLICATE` tanpa mengubah baris yang sudah ada.
5. WHEN `write_event` berhasil, THE Writer SHALL mengirim sinyal `pg_notify` pada kanal `outbox_events` di transaksi yang sama, sehingga sinyal hanya diterima setelah commit.

### Requirement 4 — Konsumen dan langganan

**User Story:** Sebagai pengembang konteks Notifikasi atau Audit, saya ingin mendaftarkan diri sebagai pendengar event tertentu saja, agar saya tidak menerima yang bukan urusan saya.

#### Acceptance Criteria
1. THE Outbox SHALL menyediakan trait `EventConsumer` dengan nama unik, daftar Subscription (tipe dan versi tertinggi yang didukung), dan metode asinkron `handle` yang menerima Event dan mengembalikan sukses atau `ConsumerError`.
2. THE ConsumerError SHALL membedakan `Retryable` (coba lagi nanti) dan `Permanent` (jangan coba lagi), masing-masing dengan kode stabil.
3. IF dua Consumer didaftarkan dengan nama yang sama, THEN THE Dispatcher SHALL menolak pendaftaran dengan error `CONSUMER_NAME_DUPLICATE`.
4. THE Dispatcher SHALL memanggil `handle` hanya untuk Consumer yang memiliki Subscription pada tipe Event itu.
5. IF versi Event lebih tinggi daripada versi tertinggi yang didukung Consumer, THEN THE Dispatcher SHALL memperlakukannya sebagai kegagalan `Permanent` dengan kode `EVENT_VERSION_UNSUPPORTED`.
6. THE trait `EventConsumer` SHALL mendokumentasikan kontrak bahwa `handle` harus idempoten berdasarkan `event.id`, karena pengiriman bersifat minimal sekali (at-least-once).

### Requirement 5 — Pengantaran dan coba ulang

**User Story:** Sebagai pemilik toko, saya ingin email tetap terkirim walau SMTP mati dua jam, tanpa ada yang hilang dan tanpa terkirim dua kali bagi yang sudah berhasil (QS-3).

#### Acceptance Criteria
1. WHEN Dispatcher berjalan, THE Dispatcher SHALL mengambil paling banyak 50 Event yang belum diproses, belum mati, jatuh tempo, dan tidak sedang di-Lease, berurutan menurut jatuh tempo lalu id, memakai `FOR UPDATE SKIP LOCKED`.
2. WHEN sebuah Event diambil, THE Dispatcher SHALL memberinya Lease selama 60 detik dalam transaksi singkat, lalu memanggil Consumer **di luar** transaksi database, sehingga koneksi tidak tertahan selama pengiriman.
3. WHEN sebuah Consumer berhasil, THE Dispatcher SHALL mencatat nama Consumer itu pada Event sehingga Consumer itu tidak dipanggil lagi untuk Event yang sama.
4. WHEN semua Consumer yang berlangganan telah berhasil, atau Event tidak punya pelanggan, THE Dispatcher SHALL mengisi `processed_at` dan melepas Lease.
5. IF sebuah Consumer mengembalikan `Retryable`, THEN THE Dispatcher SHALL menambah jumlah percobaan, mencatat kode kegagalan terakhir, melepas Lease, dan menjadwalkan percobaan berikutnya dengan Retry_Delay `min(2 detik × 2^(percobaan−1), 15 menit)`, tanpa memanggil ulang Consumer yang sudah berhasil.
6. IF sebuah Consumer mengembalikan `Permanent`, atau usia Event sejak `occurred_at` telah mencapai 72 jam saat kegagalan terjadi, THEN THE Dispatcher SHALL menandai Event sebagai Dead_Event, berhenti mencobanya, dan menulis log tingkat `error`.
7. IF Lease sebuah Event habis karena Dispatcher berhenti di tengah pemrosesan, THEN THE Dispatcher berikutnya SHALL dapat mengambil Event itu kembali.
8. WHEN Dispatcher menyimpan hasil sebuah Event, THE Dispatcher SHALL hanya mengubah baris yang Lease-nya masih milik Dispatcher itu, dan SHALL mengabaikan hasil (dengan log `warn`) bila Lease sudah berpindah.
9. WHEN pada satu putaran ada Event bertipe yang tidak punya pelanggan sama sekali, THE Dispatcher SHALL menandainya diproses dan menulis log `warn` sekali per tipe per proses.
10. THE Dispatcher SHALL menetapkan semua waktu (jatuh tempo, Lease, usia) dari `Clock`, bukan dari fungsi waktu database.

### Requirement 6 — Pemicu dan kecepatan

**User Story:** Sebagai pembeli, saya ingin email konfirmasi tiba dalam hitungan detik, bukan menit.

#### Acceptance Criteria
1. WHILE Dispatcher berjalan, THE Dispatcher SHALL mendengarkan kanal `outbox_events` lewat koneksi `LISTEN` tersendiri dan memulai putaran segera setelah sinyal diterima.
2. WHILE sinyal tidak diterima, THE Dispatcher SHALL menjalankan putaran setiap 1 detik sebagai cadangan, termasuk saat koneksi `LISTEN` terputus.
3. WHEN koneksi `LISTEN` terputus, THE Dispatcher SHALL mencoba menyambung ulang tanpa berhenti dan tanpa kehilangan Event.
4. WHILE Worker sehat, THE Outbox SHALL membuat 95 % Event mulai diantarkan dalam waktu 2 detik sejak commit.
5. WHEN token pembatalan diaktifkan, THE Dispatcher SHALL berhenti setelah menyelesaikan atau melepas Event yang sedang diproses, tanpa meninggalkan Lease tergantung lebih lama dari masa Lease.

### Requirement 7 — Retensi dan statistik

**User Story:** Sebagai operator, saya ingin tahu kalau antrean menumpuk, dan saya ingin tabel tidak membengkak serta tidak menyimpan data pribadi selamanya.

#### Acceptance Criteria
1. THE Outbox SHALL menyediakan statistik antrean: jumlah Event menunggu, usia Event menunggu tertua, jumlah Dead_Event, dan jumlah yang sedang di-Lease.
2. WHEN job pembersihan berjalan (harian), THE Outbox SHALL menghapus Event yang sudah diproses lebih dari 30 hari, dan SHALL tidak menghapus Event yang belum diproses, Dead_Event, atau Event yang sudah diproses kurang dari 30 hari.
3. THE job pembersihan SHALL menghapus dalam kelompok (paling banyak 1.000 baris per perintah) agar tidak mengunci tabel lama.
4. THE Outbox SHALL menulis log tingkat `error` untuk setiap Dead_Event yang baru dengan `event_id`, `type`, `attempts`, dan kode kegagalan terakhir, tanpa payload.

### Requirement 8 — Migrasi dan skema

**User Story:** Sebagai pemilik platform, saya ingin skema database dikelola lewat migrasi yang aman, bisa diulang, dan diperiksa di CI sejak migrasi pertama.

#### Acceptance Criteria
1. THE migrasi pertama SHALL membuat tabel `outbox_events` beserta indeks dan batasan (`CHECK`) yang diuraikan di design, bernama `YYYYMMDDHHMMSS_outbox_create_events.sql` dan kompatibel mundur (`engineering-standards.md` 2.5).
2. THE tabel `outbox_events` SHALL memiliki kunci utama UUID, `created_at`, dan `updated_at` bertipe `timestamptz`, sesuai `engineering-standards.md` 2.5.
3. THE CI SHALL menjalankan gate `gate-migrations` pada setiap PR: membuat database PostgreSQL 18 kosong, menerapkan semua migrasi dari nol, dan memeriksa bahwa data kueri offline SQLx (`.sqlx/`) mutakhir.
4. IF sebuah PR mengubah kueri atau migrasi tetapi tidak memperbarui `.sqlx/`, THEN THE CI SHALL menggagalkan gate `gate-migrations`.
5. THE uji arsitektur SHALL tetap hijau: semua kueri di crate `outbox` hanya menyebut tabel berawalan `outbox_`.

### Requirement 9 — Pemasangan di `app-worker`

**User Story:** Sebagai operator, saya ingin worker menjalankan pengantaran dan pembersihan outbox sebagai pekerjaan yang terawasi, agar satu kegagalan di outbox tidak mengganggu job lain (QS-8).

#### Acceptance Criteria
1. THE Worker SHALL membuat pool koneksi PostgreSQL sendiri (terpisah dari pool API, maksimum 5 koneksi, batas waktu mengambil koneksi 5 detik, `statement_timeout` 15 detik) dari variabel lingkungan `DATABASE_URL`.
2. IF `DATABASE_URL` tidak ada atau database tidak dapat dihubungi saat startup, THEN THE Worker SHALL keluar dengan kode bukan nol dan pesan yang jelas tanpa mencetak kata sandi.
3. THE Worker SHALL mendaftarkan job `outbox_dispatch` (berjalan terus, di bawah Supervisor) dan `outbox_cleanup` (harian, lewat `scheduler::periodic`) di `jobs::register_all`.
4. WHEN job `outbox_dispatch` panic atau gagal, THE Supervisor SHALL memulainya ulang sesuai `RestartPolicy`, dan Event yang sedang diproses SHALL tetap aman karena Lease dan idempotensi Consumer.
5. THE Worker SHALL menerima daftar Consumer dari fungsi pendaftaran di `jobs/outbox.rs`; sampai SPEC-034 dan SPEC-035 selesai daftar itu kosong dan Worker tetap berjalan.

### Requirement 10 — Kualitas uji

**User Story:** Sebagai pemilik platform, saya ingin jaminan "tidak ada event hilang atau terkirim palsu" dibuktikan mesin dengan database sungguhan.

#### Acceptance Criteria
1. THE Outbox SHALL memiliki uji integrasi dengan PostgreSQL 18 sungguhan (service CI) untuk penulisan atomik, pengantaran, coba ulang, Lease, Dead_Event, dan pembersihan.
2. THE Outbox SHALL memiliki uji berbasis properti untuk setiap Correctness Property murni di design.
3. THE uji coba ulang SHALL memakai `ManualClock` sehingga skenario SMTP mati 2 jam selesai dalam hitungan detik.
4. THE Outbox SHALL memiliki cakupan uji baris ≥ 90 % dan skor mutasi ≥ 80 % (`cargo-mutants`).
5. THE Outbox SHALL memiliki komentar dokumentasi `///` pada setiap item publik, termasuk bagian `# Errors` untuk fungsi yang bisa gagal.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Disetujui Neppo | Neppo |
