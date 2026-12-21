# Requirements Document — SPEC-006 Akses admin

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-21 | Neppo | Disetujui |

## Introduction

Spec ini membangun pintu masuk panel admin: akun admin dengan tiga peran (Pemilik, Admin, Staf), login dua langkah (kata sandi lalu kode TOTP, wajib), sesi cookie yang aman, perlindungan CSRF, pembatasan percobaan masuk, dan penegakan izin per rute. Ini adalah kontrol keamanan terpenting platform (RISK-001, RISK-005, RISK-016), sehingga ketentuannya sengaja rinci dan semuanya diuji mesin. Spec ini hanya API dan logika; halaman login dan layar pengguna dibuat SPEC-007 dan SPEC-037.

Rujukan: FR-035, FR-038, BR-005 · US-26 · `../../sad.md` 6.6, 8.4 · `../../context-map.md` R15, 4 (katalog event) · `../../domain-map.md` agregat `PenggunaAdmin` · `../../module-map.md` 2.2 (`domain-admin-access`), 2.3 (rute admin) · `../../engineering-standards.md` 2.3–2.6, 4 · `../../../06-risiko-keamanan.md` RISK-001, RISK-004, RISK-005, RISK-016 · Q-18, Q-19 (ASVS L2), Q-20 · TC-013, TC-014, TC-016.

**Bergantung pada:** SPEC-002 (`AdminUserId`, `Clock`, `ValidationError`, `Page`), SPEC-004 (`write_event`), SPEC-005 (`ApiError`, `ApiJson`, middleware, OpenAPI, Doc_Lint).

**Di luar ruang lingkup:** halaman login dan layar pengguna (SPEC-007, SPEC-037); penyimpanan dan tampilan log audit (SPEC-035, hanya event yang dihasilkan di sini); autentikasi pembeli (SPEC-030); pemulihan akses Pemilik yang kehilangan 2FA (`app-cli reset-2fa`, SPEC-040); batas laju di Caddy (SPEC-040); izin untuk rute bisnis selain daftar `Permission` (spec rute itu menambah rutenya, bukan izin baru, kecuali lewat perubahan spec ini).

## Glossary

- **Admin_User**: akun pengguna panel admin.
- **Role**: salah satu dari `Owner` (Pemilik), `Admin`, `Staff` (Staf).
- **Permission**: izin granular yang dibutuhkan sebuah rute, mis. `OrdersConfirmPayment`.
- **Permission_Matrix**: tabel tetap di kode yang memetakan setiap Role ke himpunan Permission.
- **Principal**: Admin_User yang sudah terautentikasi pada sebuah permintaan.
- **Challenge**: bukti sementara bahwa kata sandi benar, dipakai untuk langkah kode TOTP atau pendaftaran 2FA.
- **Session**: sesi login penuh setelah dua langkah selesai.
- **Throttle**: pencatat kegagalan masuk per kunci (akun atau IP) beserta masa kunci.
- **Auth_Layer**: lapisan middleware yang mengubah cookie sesi menjadi Principal.
- **Require_Permission**: lapisan per rute yang memeriksa Principal terhadap Permission.
- **CSRF_Token**: token acak per Session yang wajib dikirim di header untuk aksi yang mengubah data.

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci (WHEN, IF … THEN, WHILE, WHERE, THE … SHALL) dalam bahasa Inggris, isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Batas crate dan dependensi

**User Story:** Sebagai pengembang, saya ingin logika akses admin berdiri sendiri dan tidak bergantung pada HTTP, agar bisa diuji murni dan dipakai ulang oleh `app-cli`.

#### Acceptance Criteria
1. THE `domain-admin-access` SHALL bergantung hanya pada `shared-kernel` dan `outbox` di antara crate workspace, dan SHALL memiliki hanya tabel berawalan `admin_`.
2. THE `domain/` SHALL tidak bergantung pada `sqlx`, `axum`, atau `tokio` I/O; operasi database SHALL berada di `infrastructure/` dan use case di `application/` sesuai `../../module-map.md` 2.1.
3. THE crate SHALL menerbitkan API publik `authenticate`, `authorize`, enum `Permission`, dan use case yang dibutuhkan `app-api` dan `app-cli`, sesuai R15.
4. THE crate SHALL tidak memuat kata sandi, token, kode TOTP, atau rahasia di `Debug`, `Display`, error, log, atau payload event.

### Requirement 2 — Peran dan izin

**User Story:** Sebagai pemilik toko, saya ingin staf hanya melihat dan mengerjakan yang perlu, agar pengaturan penting aman (US-26, BR-005).

#### Acceptance Criteria
1. THE Role SHALL berupa tepat tiga nilai tetap: `Owner`, `Admin`, dan `Staff`.
2. THE Permission_Matrix SHALL didefinisikan sekali sebagai fungsi `permissions_of(role)` yang total atas Role, dan SHALL sesuai tabel di design.
3. THE Role `Owner` SHALL memiliki semua Permission.
4. THE Role `Staff` SHALL tidak memiliki `OrdersConfirmPayment`, `OrdersCancel`, `UsersManage`, `AuditRead`, maupun Permission `Settings*` apa pun.
5. THE Role `Admin` SHALL tidak memiliki `UsersManage`, `AuditRead`, `SettingsStore`, `SettingsTheme`, `SettingsPayment`, maupun `SettingsSmtp`.
6. THE `authorize(principal, permission)` SHALL berhasil bila dan hanya bila Role Principal memiliki Permission itu, dan SHALL mengembalikan error `FORBIDDEN` (kind `Forbidden`) selain itu.
7. IF Admin_User dinonaktifkan atau Role-nya diubah, THEN THE Session yang ada milik Admin_User itu SHALL dicabut, sehingga perubahan izin berlaku pada permintaan berikutnya.

### Requirement 3 — Kata sandi

**User Story:** Sebagai pemilik platform, saya ingin kata sandi admin disimpan dengan aman dan tidak mudah ditebak (Q-20).

#### Acceptance Criteria
1. THE kata sandi SHALL disimpan hanya sebagai hash Argon2id dalam format PHC dengan parameter memori ≥ 19 MiB, iterasi ≥ 2, paralelisme 1, dan salt acak 16 byte per kata sandi.
2. THE kata sandi baru SHALL memiliki panjang 12 sampai 128 karakter, tidak boleh sama dengan email atau nama pemiliknya, dan tidak boleh ada dalam daftar kata sandi umum bawaan; IF salah satunya dilanggar, THEN THE sistem SHALL menolaknya dengan error `PASSWORD_WEAK` yang menyebut aturan yang dilanggar.
3. THE sistem SHALL tidak menerapkan aturan komposisi (huruf besar, angka, simbol wajib) dan SHALL menerima semua karakter Unicode, dinormalkan ke NFKC sebelum di-hash.
4. WHEN hash tersimpan memakai parameter yang lebih lemah daripada parameter saat ini dan verifikasi berhasil, THE sistem SHALL menghitung ulang hash dengan parameter saat ini (rehash).
5. THE pemeriksaan dan pembuatan hash SHALL berjalan di luar thread async utama (`spawn_blocking`) dengan batas paling banyak 2 hash berjalan bersamaan; IF antrean penuh, THEN THE permintaan SHALL ditolak dengan 503 `SERVICE_OVERLOADED`, bukan menumpuk tanpa batas.
6. THE verifikasi SHALL berlaku konstan terhadap keberadaan akun: WHEN email tidak terdaftar, THE sistem SHALL tetap menjalankan satu verifikasi hash dummy dengan parameter yang sama.

### Requirement 4 — Login dua langkah dan pendaftaran 2FA

**User Story:** Sebagai pemilik toko, saya ingin akun admin tidak bisa diambil alih hanya dengan kata sandi bocor (FR-038, RISK-001).

#### Acceptance Criteria
1. WHEN `POST /admin/auth/login` menerima email dan kata sandi yang benar untuk akun aktif yang tidak terkunci, THE sistem SHALL membuat Challenge baru dan mengembalikan `mfa_token`, `totp_enrolled` (benar/salah), dan `must_change_password`, tanpa membuat Session.
2. IF email tidak terdaftar, kata sandi salah, atau akun dinonaktifkan, THEN THE sistem SHALL mengembalikan respons yang identik (401 `AUTH_INVALID_CREDENTIALS`) dengan badan yang sama dan durasi yang tidak membedakan ketiga kasus.
3. THE Challenge SHALL berupa token acak 256-bit yang hanya disimpan sebagai hash SHA-256, berlaku 5 menit, maksimum 5 percobaan kode, dan hanya bisa dipakai sekali.
4. WHEN `POST /admin/auth/totp` menerima `mfa_token` dan kode 6 digit yang benar untuk akun yang sudah mendaftarkan 2FA, THE sistem SHALL membuat Session, menghabiskan Challenge, dan mengembalikan data Principal beserta CSRF_Token.
5. IF kode TOTP salah, kedaluwarsa, atau sudah dipakai, THEN THE sistem SHALL mengembalikan 401 `AUTH_INVALID_CODE`, menambah hitungan percobaan Challenge dan Throttle, dan tidak membuat Session.
6. THE verifikasi TOTP SHALL mengikuti RFC 6238 (HMAC-SHA1, 6 digit, langkah 30 detik) dengan toleransi ±1 langkah, memakai perbandingan waktu-konstan, dan SHALL menolak kode dari langkah waktu yang sama atau lebih lama daripada langkah terakhir yang sudah diterima untuk akun itu (anti-pakai-ulang).
7. WHEN login berhasil pada langkah pertama untuk akun yang belum mendaftarkan 2FA, THE `POST /admin/auth/totp/enroll` dengan `mfa_token` SHALL membuat rahasia TOTP acak 160-bit, menyimpannya terenkripsi dalam status "menunggu konfirmasi", dan mengembalikan rahasia (base32) beserta URI `otpauth://` sekali saja.
8. WHEN `POST /admin/auth/totp` menerima kode yang benar untuk rahasia yang menunggu konfirmasi, THE sistem SHALL menandai 2FA aktif dan melanjutkan seperti Requirement 4.4.
9. THE login ke panel SHALL tidak dapat menghasilkan Session tanpa kode TOTP yang valid untuk akun mana pun, termasuk Pemilik.
10. THE rahasia TOTP SHALL disimpan terenkripsi AES-256-GCM dengan kunci dari `shop.env` (`APP_SECRET_KEY`), dengan nonce unik per penyimpanan dan nama akun sebagai data tambahan terautentikasi (AAD); IF kunci tidak ada atau salah, THEN THE startup SHALL gagal dengan pesan jelas.

### Requirement 5 — Sesi dan cookie

**User Story:** Sebagai admin, saya ingin sesi saya aman dan berakhir sendiri bila saya lupa keluar.

#### Acceptance Criteria
1. THE Session SHALL berupa token acak 256-bit yang hanya disimpan sebagai hash SHA-256 di `admin_sessions`, bersama waktu dibuat, waktu aktif terakhir, waktu kedaluwarsa mutlak, IP (tanpa oktet terakhir), dan agen pengguna (maks. 200 karakter).
2. THE cookie sesi SHALL bernama `__Host-admin_session` dengan atribut `HttpOnly; Secure; SameSite=Strict; Path=/` tanpa atribut `Domain`, dan SHALL tidak berisi data selain token.
3. THE Session SHALL kedaluwarsa setelah 8 jam tidak aktif atau 24 jam sejak dibuat, mana yang lebih dulu.
4. WHEN permintaan terautentikasi diterima dan waktu aktif terakhir lebih tua dari 60 detik, THE Auth_Layer SHALL memperbarui waktu aktif terakhir; selain itu SHALL tidak menulis ke database.
5. WHEN `POST /admin/auth/logout` diterima, THE sistem SHALL menghapus Session dan mengirim cookie yang kedaluwarsa.
6. WHEN login berhasil, THE sistem SHALL selalu membuat token Session baru (tidak pernah memakai ulang token dari permintaan) dan SHALL mencabut Challenge yang dipakai.
7. IF cookie sesi tidak ada, tidak dikenal, atau kedaluwarsa, THEN THE Auth_Layer SHALL menolak permintaan ke rute yang dilindungi dengan 401 `AUTH_REQUIRED` dalam format Api_Error.
8. THE sistem SHALL membatasi satu akun maksimal 5 Session aktif; WHEN yang keenam dibuat, THE Session paling lama tidak aktif SHALL dicabut.
9. WHEN kata sandi atau 2FA sebuah akun diubah, THE semua Session akun itu kecuali yang sedang dipakai (untuk ubah kata sandi sendiri) SHALL dicabut.

### Requirement 6 — Perlindungan CSRF

**User Story:** Sebagai pemilik toko, saya ingin situs lain tidak bisa menyuruh browser admin mengubah data (RISK-004).

#### Acceptance Criteria
1. THE CSRF_Token SHALL berupa token acak 256-bit yang dibuat bersama Session, disimpan di baris Session, dan dikembalikan di badan respons login akhir dan di `GET /admin/me`, tidak pernah di cookie.
2. WHEN permintaan berbasis Session dengan metode selain `GET`, `HEAD`, atau `OPTIONS` diterima, THE Auth_Layer SHALL mewajibkan header `X-CSRF-Token` yang sama dengan CSRF_Token Session (perbandingan waktu-konstan); IF tidak sama atau tidak ada, THEN THE permintaan SHALL ditolak dengan 403 `CSRF_INVALID`.
3. THE metode `GET` pada rute admin SHALL tidak mengubah data apa pun (kecuali pembaruan waktu aktif sesi).
4. WHEN permintaan membawa header `Origin` dan asal itu berbeda dari asal toko yang dikonfigurasi (`PUBLIC_ORIGIN`), THE Auth_Layer SHALL menolak permintaan yang mengubah data dengan 403 `CSRF_INVALID`.

### Requirement 7 — Pembatasan percobaan masuk

**User Story:** Sebagai pemilik toko, saya ingin tebakan kata sandi massal tidak mungkin berhasil (QS-4, TC-016).

#### Acceptance Criteria
1. THE Throttle SHALL mencatat kegagalan (kata sandi salah atau kode TOTP salah) per kunci akun, yaitu SHA-256 dari email huruf kecil yang dinormalkan, sehingga akun yang tidak ada diperlakukan sama dengan yang ada.
2. WHEN sebuah kunci akun mencapai 10 kegagalan beruntun, THE Throttle SHALL mengunci kunci itu selama 15 menit; WHILE terkunci, THE `login` SHALL mengembalikan 429 `AUTH_TOO_MANY_ATTEMPTS` dengan `Retry-After`, bahkan untuk kata sandi yang benar, tanpa memeriksa kata sandi.
3. WHEN login atau kode TOTP berhasil, THE hitungan kegagalan kunci akun itu SHALL kembali ke nol.
4. THE Throttle SHALL membatasi per IP klien paling banyak 20 percobaan login dalam 10 menit; IF terlampaui, THEN THE sistem SHALL mengembalikan 429 `AUTH_TOO_MANY_ATTEMPTS` dengan `Retry-After`.
5. THE pembatasan per IP SHALL memakai IP klien dari header `X-Real-IP` hanya bila peer langsung adalah alamat loopback; selain itu memakai alamat peer.
6. THE respons terkunci SHALL tidak membedakan akun yang ada dari yang tidak ada.
7. THE penguncian SHALL berakhir otomatis; THE Pemilik SHALL tidak dapat dikunci permanen oleh penyerang.

### Requirement 8 — Penegakan izin di rute dan OpenAPI

**User Story:** Sebagai pengembang, saya ingin mustahil menambah rute admin yang lupa dilindungi, agar tidak ada IDOR atau akses tanpa izin (RISK-005).

#### Acceptance Criteria
1. THE Api SHALL menyediakan satu fungsi pembentuk rute admin yang menerima Permission dan menghasilkan rute yang dibungkus Auth_Layer dan Require_Permission sekaligus mengisi `x-permission` di OpenAPI dari Permission yang sama.
2. THE rute di bawah `/api/v1/admin/` selain `login`, `totp`, `totp/enroll`, dan `logout` SHALL hanya dapat didaftarkan lewat fungsi itu; IF tidak, THEN THE uji arsitektur SHALL gagal.
3. THE Doc_Lint SHALL gagal bila `x-permission` sebuah operasi admin bukan nama Permission yang valid, atau bila operasi di `/admin/` tidak memiliki respons 401, 403, dan 403 `CSRF_INVALID` terdokumentasi.
4. WHEN permintaan ke rute admin diterima tanpa Session sah, THE sistem SHALL membalas 401 sebelum handler berjalan dan SHALL tidak membocorkan apakah rute atau objek ada.
5. WHEN Principal tidak memiliki Permission rute, THE sistem SHALL membalas 403 `FORBIDDEN` sebelum handler berjalan, dan SHALL menulis log tingkat `warn` berisi `request_id`, id admin, dan Permission yang ditolak.
6. THE `GET /admin/me` SHALL mengembalikan id, nama, email, Role, daftar Permission, `must_change_password`, dan CSRF_Token milik Principal.

### Requirement 9 — Manajemen pengguna admin

**User Story:** Sebagai pemilik toko, saya ingin menambah dan menonaktifkan akun staf sendiri tanpa bantuan pemilik platform.

#### Acceptance Criteria
1. THE `GET /admin/users`, `POST /admin/users`, `PATCH /admin/users/{id}`, dan `DELETE /admin/users/{id}` serta `GET /admin/roles` SHALL membutuhkan Permission `UsersManage`.
2. WHEN `POST /admin/users` menerima email, nama, Role, dan kata sandi awal yang memenuhi Requirement 3, THE sistem SHALL membuat Admin_User aktif dengan `must_change_password` benar dan 2FA belum terdaftar.
3. THE email SHALL unik tanpa membedakan huruf besar/kecil; IF sudah dipakai, THEN THE sistem SHALL menolak dengan 409 `ADMIN_EMAIL_TAKEN`.
4. THE `PATCH` SHALL dapat mengubah nama, Role, dan status aktif; THE `DELETE` SHALL menonaktifkan akun (tidak menghapus baris), karena event dan log audit merujuk akun itu.
5. THE sistem SHALL menjaga invarian: selalu ada paling sedikit satu Pemilik aktif; IF sebuah perubahan atau penonaktifan akan melanggarnya, THEN THE sistem SHALL menolaknya dengan 409 `LAST_OWNER`.
6. THE Pemilik SHALL tidak dapat mengubah Role atau menonaktifkan akunnya sendiri lewat endpoint ini (409 `SELF_CHANGE_FORBIDDEN`).
7. WHEN Pemilik memanggil `POST /admin/users/{id}/totp/reset`, THE sistem SHALL menghapus rahasia TOTP akun itu, mencabut semua Session-nya, dan mewajibkan pendaftaran 2FA pada login berikutnya.
8. THE daftar pengguna SHALL berpaginasi kursor (`Page`) dan SHALL tidak mengembalikan hash kata sandi atau rahasia TOTP dalam bentuk apa pun.

### Requirement 10 — Profil sendiri

**User Story:** Sebagai admin, saya ingin mengganti kata sandi saya sendiri, dan dipaksa melakukannya saat memakai kata sandi awal.

#### Acceptance Criteria
1. WHEN `POST /admin/me/password` menerima kata sandi lama yang benar dan kata sandi baru yang valid, THE sistem SHALL mengganti hash, mengosongkan `must_change_password`, dan mencabut Session lain milik akun itu.
2. WHILE `must_change_password` benar, THE Auth_Layer SHALL hanya mengizinkan `GET /admin/me`, `POST /admin/me/password`, dan `POST /admin/auth/logout`; permintaan lain SHALL ditolak dengan 403 `PASSWORD_CHANGE_REQUIRED`.
3. IF kata sandi lama salah, THEN THE sistem SHALL menolak dengan 401 `AUTH_INVALID_CREDENTIALS` dan menghitungnya sebagai kegagalan di Throttle.
4. THE kata sandi baru SHALL tidak boleh sama dengan kata sandi lama.

### Requirement 11 — Event audit

**User Story:** Sebagai pemilik toko, saya ingin semua kejadian akses admin tercatat, agar insiden bisa dilacak (FR-039, RISK-016).

#### Acceptance Criteria
1. THE sistem SHALL menulis event ke outbox dalam transaksi yang sama dengan perubahan datanya: `AdminMasuk`, `AdminGagalMasuk`, `AdminKeluar`, `AdminDibuat`, `AdminDiubah`, `AdminKataSandiDiubah`, dan `AdminTotpDiubah`, dengan aktor dan payload sesuai design.
2. THE payload `AdminGagalMasuk` SHALL memuat email yang disamarkan (mis. `n***@contoh.com`), IP, agen pengguna (maks. 200 karakter), dan alasan berupa kode (`bad_password`, `bad_code`, `locked`, `unknown_account`, `inactive`), dan SHALL tidak memuat kata sandi atau kode yang dimasukkan.
3. THE payload semua event SHALL tidak memuat kata sandi, hash, token, rahasia TOTP, atau kode TOTP, dan SHALL lolos pemeriksaan kolom terlarang `outbox`.
4. IF penulisan event gagal, THEN THE perubahan datanya SHALL ikut dibatalkan (login tidak boleh berhasil tanpa catatan).
5. THE event untuk kegagalan SHALL tetap ditulis walau akunnya tidak ada, dibatasi oleh Throttle IP (Requirement 7.4) sehingga tabel tidak bisa dibanjiri.

### Requirement 12 — Migrasi, pembersihan, dan konfigurasi

**User Story:** Sebagai operator, saya ingin skema rapi, tidak menimbun data lama, dan gagal cepat bila konfigurasi rahasia salah.

#### Acceptance Criteria
1. THE migrasi SHALL membuat tabel `admin_users`, `admin_sessions`, `admin_challenges`, dan `admin_login_throttle` dengan indeks dan batasan (`CHECK`) yang diuraikan di design, kompatibel mundur, dan lolos `gate-migrations`.
2. THE job harian `cleanup_admin_sessions` di `app-worker` SHALL menghapus Session, Challenge, dan baris Throttle yang sudah kedaluwarsa, per kelompok paling banyak 1.000 baris.
3. THE `app-api` SHALL membaca `APP_SECRET_KEY` (32 byte, base64) dan `PUBLIC_ORIGIN` dari lingkungan; IF salah satunya tidak ada atau tidak valid, THEN THE startup SHALL gagal dengan pesan jelas tanpa mencetak nilai kuncinya.
4. THE `app-cli` SHALL menyediakan subperintah `create-owner` (email, nama, kata sandi dari masukan interaktif atau stdin, tidak dari argumen) yang membuat Pemilik pertama dengan `must_change_password` benar; THE subperintah SHALL menolak berjalan bila sudah ada Pemilik aktif kecuali dengan `--force`.

### Requirement 13 — Kualitas uji

**User Story:** Sebagai pemilik platform, saya ingin kontrol keamanan terpenting ini dibuktikan mesin dengan ketat.

#### Acceptance Criteria
1. THE `domain-admin-access` SHALL memiliki uji berbasis properti untuk setiap Correctness Property murni di design, dan uji integrasi dengan PostgreSQL 18 untuk semua alur database.
2. THE uji SHALL memakai `ManualClock` sehingga kedaluwarsa, penguncian, dan langkah TOTP dapat diuji tanpa menunggu.
3. THE TOTP SHALL lulus semua vektor uji resmi RFC 6238 untuk SHA-1.
4. THE `domain-admin-access` SHALL memiliki cakupan uji baris ≥ 95 % dan skor mutasi ≥ 80 % (`cargo-mutants`), karena memuat kontrol keamanan.
5. THE uji otorisasi otomatis SHALL memeriksa setiap rute admin terhadap setiap Role dan membuktikan bahwa hasilnya sesuai Permission_Matrix (TC-013, TC-015 untuk sisi admin).
6. THE setiap item publik SHALL memiliki komentar dokumentasi `///`, termasuk bagian `# Errors`.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-21 | Disetujui Neppo (semua usulan Keputusan terbuka 1–6 diterima); ADR-015 diterima | Neppo |
