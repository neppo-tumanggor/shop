# Requirements Document — SPEC-005 Fondasi API

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Disetujui |

## Introduction

Spec ini membangun fondasi `app-api`: server HTTP Axum yang dipakai semua endpoint berikutnya. Isinya adalah hal-hal yang harus sama untuk setiap endpoint: format error seragam, pengaman permintaan (panic, batas waktu, batas beban, batas ukuran), `request_id`, log yang bersih dari data pribadi, endpoint `health` dan `ready`, statistik internal, shutdown yang rapi, dan dokumen OpenAPI yang dihasilkan dari kode. Spec ini adalah lapis 1 isolasi kegagalan (ADR-014): satu permintaan yang gagal tidak menjatuhkan permintaan lain.

Rujukan: ADR-012 dan ADR-013 (diusulkan), ADR-014 · `../../sad.md` 8.3, 8.4, 8.6, 8.10, 8.13 · `../../module-map.md` 2.2 (`app-api`), 2.3 · `../../engineering-standards.md` 2.4, 2.4a, 4 · `../../context-map.md` 5.1 · Q-02, Q-07, Q-11, Q-16, Q-18, Q-20, Q-25 · RISK-001, RISK-005.

**Bergantung pada:** SPEC-002 (`ErrorKind`, `DomainError`, `ValidationError`, `Clock`, `Page`), SPEC-003 (pola `app-worker`, grace shutdown), SPEC-004 (`outbox::queue_stats`).

**Di luar ruang lingkup:** autentikasi, sesi, CSRF, dan izin (SPEC-006 untuk admin, SPEC-030 untuk pelanggan); batas laju per akun dan per IP (Caddy di SPEC-040 dan SPEC-006); header `Idempotency-Key` (SPEC-022); endpoint bisnis apa pun; klien TypeScript hasil generate (SPEC-007, memakai `backend/openapi.json` dari spec ini); `Caddyfile` yang menyaring jalur (SPEC-040); pemantauan eksternal.

## Glossary

- **Api**: crate `app-api` (pustaka dan binary).
- **Router**: kumpulan rute yang dibungkus tumpukan middleware.
- **Api_Error**: bentuk error JSON `{ "code", "message", "details" }`.
- **Request_Id**: pengenal satu permintaan yang muncul di header respons dan semua log permintaan itu.
- **Middleware_Stack**: urutan lapisan yang membungkus setiap rute.
- **Health_Endpoint**: `GET /api/v1/health`, tanda proses hidup.
- **Ready_Endpoint**: `GET /api/v1/ready`, tanda proses siap menerima lalu lintas.
- **Stats_Endpoint**: `GET /internal/stats`, statistik internal untuk operator.
- **OpenAPI_Doc**: dokumen OpenAPI 3.1 dari kode, disimpan di `backend/openapi.json`.
- **Doc_Lint**: uji otomatis yang memastikan setiap operasi OpenAPI lengkap.

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci (WHEN, IF … THEN, WHILE, WHERE, THE … SHALL) dalam bahasa Inggris, isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Struktur crate dan startup

**User Story:** Sebagai operator, saya ingin API gagal cepat dengan pesan jelas bila konfigurasinya salah, dan tidak pernah terbuka ke internet tanpa disengaja.

#### Acceptance Criteria
1. THE Api SHALL terdiri dari pustaka (`lib.rs`, berisi pembentuk Router yang bisa diuji tanpa jaringan) dan binary tipis (`main.rs`) yang hanya membaca konfigurasi, menyalakan log, menyambung database, dan menjalankan server.
2. THE Api SHALL membaca `DATABASE_URL` dan `API_BIND` dari variabel lingkungan; `API_BIND` bernilai bawaan `127.0.0.1:8080`.
3. IF `DATABASE_URL` tidak ada, tidak valid, atau database tidak dapat dihubungi saat startup, THEN THE Api SHALL keluar dengan kode bukan nol dan pesan jelas tanpa mencetak kata sandi.
4. IF `API_BIND` bukan alamat loopback dan `API_ALLOW_PUBLIC_BIND=1` tidak diset, THEN THE Api SHALL menolak start dengan pesan yang merujuk ADR-012.
5. THE Api SHALL membuat pool koneksi PostgreSQL sendiri (maksimum 10 koneksi, batas waktu mengambil koneksi 3 detik, `statement_timeout` 5 detik), terpisah dari pool worker (pola bulkhead, `../../sad.md` 8.13).
6. THE Api SHALL tidak memanggil `tokio::spawn` atau `std::thread::spawn` langsung.
7. THE Api SHALL menyalakan log terstruktur JSON dengan level dari `RUST_LOG` (bawaan `info`).

### Requirement 2 — Format error seragam

**User Story:** Sebagai pengembang frontend, saya ingin setiap kegagalan dari API berbentuk sama, agar satu penangan error di klien cukup untuk semuanya.

#### Acceptance Criteria
1. THE Api SHALL mengembalikan semua respons dengan status 4xx dan 5xx berbentuk `{ "code": string, "message": string, "details": object|null }` dengan `Content-Type: application/json`, termasuk yang berasal dari middleware, ekstraktor, rute tidak dikenal, dan metode tidak diizinkan.
2. THE Api SHALL memetakan `ErrorKind` ke status HTTP: `Validation` 422, `NotFound` 404, `Conflict` 409, `Unauthorized` 401, `Forbidden` 403, `RateLimited` 429 (dengan header `Retry-After`), dan `Internal` 500.
3. THE `code` SHALL berupa kode stabil `SCREAMING_SNAKE_CASE` dari `DomainError`, atau salah satu kode umum: `VALIDATION_FAILED`, `INVALID_JSON`, `NOT_FOUND`, `METHOD_NOT_ALLOWED`, `PAYLOAD_TOO_LARGE`, `UNSUPPORTED_MEDIA_TYPE`, `REQUEST_TIMEOUT`, `SERVICE_OVERLOADED`, `NOT_READY`, `INTERNAL_ERROR`.
4. THE `message` SHALL berupa kalimat bahasa Indonesia yang dapat ditampilkan ke pengguna, diambil dari katalog pesan di Api; IF kode tidak ada di katalog, THEN THE Api SHALL memakai pesan umum menurut `ErrorKind`.
5. WHEN error bertipe `Validation` memuat kesalahan per kolom, THE Api SHALL menyertakan `details.fields` berisi daftar `{ "field", "code" }` tanpa nilai masukan.
6. WHEN status respons adalah 500 atau lebih, THE Api SHALL tidak menyertakan teks panic, pesan database, jejak tumpukan, atau detail internal lain di badan respons, dan SHALL menulis detailnya ke log dengan `request_id`.
7. THE Api SHALL menyediakan ekstraktor `ApiJson`, `ApiQuery`, dan `ApiPath` yang mengubah kegagalan parsing menjadi Api_Error: JSON rusak menjadi 400 `INVALID_JSON`, tipe atau kolom salah menjadi 422 `VALIDATION_FAILED`, dan tipe konten salah menjadi 415 `UNSUPPORTED_MEDIA_TYPE`.
8. THE ekstraktor `ApiJson` SHALL menolak kolom yang tidak dikenal dan memanggil metode `validate` milik masukan bila ada, sehingga validasi di batas API memakai tipe `ValidationError` dari `shared-kernel`.

### Requirement 3 — Isolasi kegagalan per permintaan

**User Story:** Sebagai pembeli, saya ingin halaman yang saya buka tetap jalan walau ada bug di permintaan orang lain (QS-8).

#### Acceptance Criteria
1. IF sebuah handler panic, THEN THE Middleware_Stack SHALL menangkap panic itu, mengembalikan 500 `INTERNAL_ERROR` dalam format Api_Error, menulis log tingkat `error` dengan `request_id` dan rute (tanpa data permintaan), dan menambah hitungan panic di statistik.
2. WHEN sebuah permintaan panic, THE Api SHALL tetap melayani semua permintaan lain, baik yang sedang berjalan maupun yang baru, tanpa perubahan hasil.
3. THE Middleware_Stack SHALL membatasi waktu setiap permintaan sampai 10 detik (60 detik untuk rute unggahan yang mendeklarasikannya), dan IF terlampaui THEN THE Api SHALL membatalkan handler dan mengembalikan 504 `REQUEST_TIMEOUT`.
4. THE Middleware_Stack SHALL membatasi jumlah permintaan yang diproses bersamaan sampai 256, dan IF terlampaui THEN THE Api SHALL langsung menolak permintaan tambahan dengan 503 `SERVICE_OVERLOADED` dan header `Retry-After: 1` tanpa memanggil handler.
5. THE Middleware_Stack SHALL membatasi ukuran badan permintaan sampai 1 MiB (6 MiB untuk rute unggahan yang mendeklarasikannya), dan IF terlampaui THEN THE Api SHALL menolaknya dengan 413 `PAYLOAD_TOO_LARGE` sebelum handler berjalan.
6. WHEN sebuah permintaan dibatalkan oleh klien (koneksi putus), THE Api SHALL menghentikan handler-nya dan tidak menulis log tingkat `error`.

### Requirement 4 — Request_Id dan log bersih

**User Story:** Sebagai operator, saya ingin melacak satu permintaan dari Caddy sampai log API tanpa membocorkan data pribadi (UU PDP).

#### Acceptance Criteria
1. WHEN permintaan membawa header `X-Request-Id` yang cocok `^[A-Za-z0-9_-]{8,64}$`, THE Api SHALL memakai nilai itu sebagai Request_Id; selain itu THE Api SHALL membuat Request_Id baru berupa UUID v7.
2. THE Api SHALL mengembalikan Request_Id di header `X-Request-Id` pada setiap respons, termasuk respons error dan respons dari panic.
3. THE Api SHALL menyertakan `request_id` di setiap baris log yang dihasilkan selama permintaan itu.
4. THE Api SHALL menulis satu log akhir per permintaan berisi `request_id`, metode, templat rute (mis. `/api/v1/orders/{token}`, bukan jalur sebenarnya), status, dan durasi.
5. THE Api SHALL tidak menulis ke log: string kueri, nilai parameter jalur, header `Cookie`, `Set-Cookie`, `Authorization`, badan permintaan, dan badan respons.
6. WHERE rute tidak cocok dengan templat mana pun, THE Api SHALL mencatat templat sebagai `unmatched`.

### Requirement 5 — Header keamanan dan perilaku respons

**User Story:** Sebagai pemilik toko, saya ingin respons API tidak bisa disalahgunakan browser dan tidak membocorkan informasi server (Q-20, ASVS).

#### Acceptance Criteria
1. THE Api SHALL menambahkan ke setiap respons: `X-Content-Type-Options: nosniff`, `Referrer-Policy: no-referrer`, dan `Content-Security-Policy: default-src 'none'; frame-ancestors 'none'`.
2. WHERE handler tidak menetapkan `Cache-Control`, THE Api SHALL menambahkan `Cache-Control: no-store`.
3. THE Api SHALL tidak mengirim header `Server` atau `X-Powered-By`, dan tidak mengirim header CORS (API hanya diakses dari asal yang sama lewat Caddy dan dari Next.js lewat localhost, ADR-012).
4. THE Api SHALL menyajikan semua rute bisnis di bawah awalan `/api/v1`; jalur lain (kecuali `/internal/*`) SHALL menghasilkan 404 `NOT_FOUND`.

### Requirement 6 — `health`, `ready`, dan statistik

**User Story:** Sebagai operator dan sebagai Caddy, saya ingin tahu apakah API hidup dan siap, dan melihat angka dasar tanpa alat tambahan (Q-15, Q-16).

#### Acceptance Criteria
1. WHEN `GET /api/v1/health` diterima, THE Api SHALL membalas 200 dengan `{ "status": "ok" }` tanpa menyentuh database.
2. WHEN `GET /api/v1/ready` diterima, THE Api SHALL memeriksa database dengan `SELECT 1` berbatas waktu 1 detik dan membalas 200 `{ "status": "ready" }` bila berhasil.
3. IF pemeriksaan database gagal atau melewati 1 detik, THEN THE Api SHALL membalas 503 dengan Api_Error `NOT_READY` tanpa detail koneksi.
4. WHEN shutdown dimulai, THE Ready_Endpoint SHALL segera membalas 503 `NOT_READY` untuk semua permintaan berikutnya, sementara Health_Endpoint tetap 200 sampai proses berhenti.
5. WHEN `GET /internal/stats` diterima, THE Api SHALL membalas JSON berisi: jumlah permintaan per kelas status (2xx, 3xx, 4xx, 5xx), permintaan sedang berjalan, jumlah panic, jumlah timeout, jumlah permintaan ditolak karena beban, histogram durasi (batas 5, 10, 20, 50, 100, 250, 500, 1000 ms dan lebih), ukuran dan jumlah menganggur pool database, dan statistik antrean outbox dari `outbox::queue_stats`.
6. THE rute `/internal/*` dan `/api/v1/ready` SHALL tidak masuk OpenAPI_Doc dan didokumentasikan sebagai jalur yang wajib diblokir oleh Caddy dari internet (diteruskan ke SPEC-040).
7. THE Stats_Endpoint SHALL tidak memuat data pribadi, templat rute dengan parameter nyata, atau isi permintaan apa pun.

### Requirement 7 — Shutdown rapi

**User Story:** Sebagai operator, saya ingin pembaruan versi tidak memutus permintaan yang sedang berjalan (Q-25, henti < 10 detik).

#### Acceptance Criteria
1. WHEN API menerima SIGTERM atau SIGINT, THE Api SHALL berhenti menerima koneksi baru, membalas `ready` dengan 503, dan menunggu permintaan yang sedang berjalan selesai.
2. IF permintaan yang sedang berjalan belum selesai setelah 20 detik, THEN THE Api SHALL menutup server dan keluar.
3. WHEN semua permintaan selesai dalam batas itu, THE Api SHALL keluar dengan kode 0.
4. WHEN menunggu sinyal, THE Api SHALL memasang penangan sinyal sebelum menyatakan siap menerima lalu lintas.

### Requirement 8 — OpenAPI dari kode

**User Story:** Sebagai pengembang, saya ingin kontrak API selalu sama dengan kode, agar frontend dan backend tidak pernah berselisih (ADR-013, Q-11).

#### Acceptance Criteria
1. THE Api SHALL menghasilkan OpenAPI_Doc versi 3.1 dari anotasi kode (`utoipa`), dengan rute didaftarkan lewat satu pembentuk yang menghimpun rute dan dokumennya sekaligus sehingga rute tidak dapat ada tanpa dokumentasi.
2. THE Api SHALL menyediakan perintah `app-api openapi` yang mencetak OpenAPI_Doc ke keluaran standar dengan urutan kunci tetap (hasil identik byte demi byte pada setiap jalan), dan berkas `backend/openapi.json` SHALL berisi hasilnya.
3. THE OpenAPI_Doc SHALL memuat komponen bersama: `ApiError`, `FieldError`, dan skema paginasi kursor (`PageRequest` dan bentuk `Page`) sesuai `shared-kernel`.
4. THE Doc_Lint SHALL gagal bila ada operasi tanpa: `operationId` unik, `tags`, `summary`, respons sukses, respons error `ApiError` untuk status yang relevan, ekstensi `x-permission` (`public`, `customer`, `order-token`, atau nama izin admin), dan contoh respons sukses.
5. IF `backend/openapi.json` berbeda dari hasil generate terbaru, THEN THE CI SHALL menggagalkan gate `gate-openapi`.
6. THE Api SHALL tidak menyajikan antarmuka dokumentasi (Swagger UI) di binary produksi; OpenAPI_Doc hanya tersedia sebagai berkas dan lewat perintah `app-api openapi`.
7. THE OpenAPI_Doc SHALL mendeklarasikan server `/api/v1` dan, pada spec ini, memuat satu operasi: `getHealth` (Requirement 6.1).

### Requirement 9 — Pemasangan di CI dan kualitas uji

**User Story:** Sebagai pemilik platform, saya ingin jaminan fondasi ini dibuktikan mesin dan tidak bisa mundur diam-diam.

#### Acceptance Criteria
1. THE CI SHALL menjalankan gate `gate-openapi` pada setiap PR: membangun `app-api`, menjalankan Doc_Lint, memeriksa `backend/openapi.json` mutakhir, dan memvalidasi dokumen terhadap skema OpenAPI 3.1.
2. THE uji TC-029 (panic di satu handler sambil 100 permintaan lain berjalan) SHALL dijalankan oleh gate `gate-resilience` yang sudah ada.
3. THE Api SHALL memiliki uji berbasis properti untuk setiap Correctness Property murni di design.
4. THE Api SHALL memiliki cakupan uji baris ≥ 90 % dan skor mutasi ≥ 80 % (`cargo-mutants`) pada modul `errors`, `request_id`, dan `limits`.
5. THE Api SHALL memiliki komentar dokumentasi `///` pada setiap item publik, termasuk bagian `# Errors` untuk fungsi yang bisa gagal.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Disetujui Neppo | Neppo |
