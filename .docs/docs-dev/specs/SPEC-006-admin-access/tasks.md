# Implementation Plan — SPEC-006 Akses admin

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Disetujui |

> `- [ ]` belum, `- [x]` selesai. `*` setelah kotak = sub-tugas opsional (tidak menahan induk). Tugas dalam satu **wave** tidak saling bergantung dan boleh paralel; wave dikerjakan berurutan. Rujukan `3.2` = Requirement 3, kriteria 2. Jangan mulai sebelum spec **Disetujui**; SPEC-002, SPEC-004, dan SPEC-005 sudah selesai.

## Wave 1 — Kerangka crate, migrasi, dan konfigurasi

- [x] 1. Siapkan crate `domain-admin-access` dan crate `secret-box` (ADR-015)
  - [x] 1.1 Tambahkan dependensi ke `[workspace.dependencies]` (`argon2`, `hmac`, `sha1`, `sha2`, `subtle`, `getrandom`, `aes-gcm`, `data-encoding`, `unicode-normalization`) dengan versi terbaru yang dikonfirmasi saat itu; isi `Cargo.toml` sesuai tabel dependensi di design
    - _Requirements: 1.1, 1.2_
  - [x] 1.2 Buat struktur modul `domain/`, `application/`, `infrastructure/`; `lib.rs` hanya me-re-export
    - _Requirements: 1.1_
  - [x] 1.3 Perbarui uji arsitektur: izin dependensi `domain-admin-access` dan `app-worker → domain-admin-access` (serta `secret-box`); hanya tabel berawalan `admin_`
    - _Requirements: 1.1, 1.2, 1.3_

- [x] 2. Migrasi `<stempel>_admin_create_tables.sql` dengan empat tabel, CHECK, dan indeks sesuai Data Models; lolos `gate-migrations`
  - _Requirements: 12.1_

- [x] 3. Konfigurasi: `APP_SECRET_KEY` (32 byte base64) dan `PUBLIC_ORIGIN` di `ApiConfig`, fail-fast tanpa menampilkan nilai; `into_make_service_with_connect_info` pada `serve`
  - _Requirements: 12.3, 7.5_

## Wave 2 — Domain murni (paralel)

- [x] 4. Peran dan izin: `Role`, `Permission`, `permissions_of`, `authorize`; uji PBT P1 (TC-078)
  - _Requirements: 2.1, 2.2, 2.3, 2.4, 2.5_

- [x] 5. Kata sandi: `PasswordPolicy`, daftar 1.000 kata sandi umum, NFKC; uji PBT P2 (TC-079)
  - _Requirements: 3.2, 3.3_

- [x] 6. TOTP: `totp_at`, `verify`, `otpauth_uri`, `generate_secret`; vektor RFC 6238 dan PBT P4, P5 (TC-080)
  - _Requirements: 4.6, 4.7, 13.3_

- [x] 7. Token, sesi, dan Throttle murni
  - [x] 7.1 `issue_token`, hash SHA-256, `Debug` disamarkan; PBT P6
    - _Requirements: 4.3, 5.1, 1.4_
  - [x] 7.2 `is_expired`, `should_touch`; PBT P7 (TC-082)
    - _Requirements: 5.3, 5.4_
  - [x] 7.3 `ThrottlePolicy`, `after_failure`, `check`, `account_key`; PBT P8 (TC-016)
    - _Requirements: 7.1, 7.2, 7.3, 7.4_

- [x] 8. Pengguna dan payload event: `AdminUser`, `validate_change`, penyamaran email, payload tujuh event; PBT P10 sisi murni
  - _Requirements: 9.5, 9.6, 11.1, 11.2, 11.3_

## Wave 3 — Infrastruktur

- [x] 9. `PasswordHasher` Argon2id: `spawn_blocking`, semafor 2 (`try_acquire`), `OkNeedsRehash`, hash dummy; TC-079 sisi integrasi
  - _Requirements: 3.1, 3.4, 3.5, 3.6_

- [x] 10. `SecretBox` AES-256-GCM dengan format berversi dan AAD akun; PBT P15 (TC-092)
  - _Requirements: 4.10_

- [x] 11. Repositori SQLx (`query!` terperiksa): pengguna, sesi, challenge, throttle (`INSERT … ON CONFLICT`), pembaruan `totp_last_step` atomik
  - _Requirements: 4.6, 5, 7, 12.1_

## Wave 4 — Use case

- [x] 12. Login dua langkah: `Login`, `EnrollTotp`, `VerifyTotp`, `Logout`, batas 5 sesi, event dalam transaksi yang sama (TC-014, TC-081, TC-083, TC-089)
  - _Requirements: 4, 5.5, 5.6, 5.7, 7, 11_

- [x] 13. `Authenticate`, pencabutan sesi, `ChangePassword`, `Me` (TC-087, TC-088)
  - _Requirements: 2.7, 5.8, 5.9, 8.6, 10_

- [x] 14. Manajemen pengguna: daftar, buat, ubah, nonaktifkan, reset 2FA dengan `SELECT … FOR UPDATE` (TC-086)
  - _Requirements: 9_

- [x] 15. `purge_expired` per kelompok 1.000 (TC-090)
  - _Requirements: 12.2_

## Wave 5 — HTTP, CLI, dan job

- [x] 16. Lapisan `app-api`
  - [x] 16.1 `client_ip.rs`, `cookie.rs`
    - _Requirements: 5.2, 7.5_
  - [x] 16.2 `AuthLayer` (cookie, CSRF, Origin, `must_change_password`, sentuh sesi) dan `RequirePermission`; sisip di tumpukan middleware (TC-084)
    - _Requirements: 5, 6, 8.3, 8.4, 10.2_
  - [x] 16.3 `admin_route(permission, …)` yang menulis `x-permission` OpenAPI; perluas Doc_Lint dan uji arsitektur "rute admin mentah gagal"
    - _Requirements: 8.1, 8.2_

- [x] 17. Rute dan kode error (katalog Indonesia): `admin_auth.rs`, `admin_users.rs`; `gate-openapi` hijau setelah regenerasi `openapi.json` dan klien TS
  - _Requirements: 4, 8.6, 9, 10_

- [x] 18. `app-cli create-owner` (TTY tanpa gema atau stdin; tolak bila Pemilik aktif ada kecuali `--force`) (TC-091)
  - _Requirements: 12.4_

- [x] 19. Job `cleanup_admin_sessions` harian di `app-worker`
  - _Requirements: 12.2_

## Wave 6 — Pengujian terpadu

- [x] 20. Uji integrasi dengan PostgreSQL 18, `ManualClock`, dan `Router` + `oneshot`
  - [x] 20.1 Alur login penuh dan TC-014 (tanpa/salah kode tidak pernah menghasilkan sesi)
    - _Requirements: 4, 5_
  - [x] 20.2 TC-013 dan TC-085: sapuan otorisasi setiap rute admin × setiap peran, dan `x-permission` = izin tegak
    - _Requirements: 8, 13.5_
  - [x] 20.3 TC-083 (respons seragam dan timing), TC-084 (CSRF), TC-016 (kunci dan batas IP)
    - _Requirements: 4.2, 6, 7_
  - [x] 20.4 TC-089, TC-092: event bersih dan tanpa kebocoran sentinel di log, event, respons, `Debug`
    - _Requirements: 1.4, 11_

## Wave 7 — Penutupan

- [x] 21. Dokumentasi `///` lengkap termasuk `# Errors` dan `# Panics`; contoh membuat rute admin baru di komentar modul `admin_route`
  - _Requirements: 13.6_

- [x] 22. Ukur kualitas: cakupan ≥ 95 %, skor mutasi ≥ 80 % pada `domain-admin-access` (TC-093). Terukur 2026-12-21: cakupan baris 98,3 %; mutasi 92,8 % (324 tertangkap + 4 timeout, 21 lolos, 77 tak terkompilasi dari 426 mutan; `cargo mutants -p domain-admin-access`)
  - _Requirements: 13.4_
  - [x]* 22.1 Jalankan `cargo-mutants` lokal sebelum PR

- [x] 23. Selaraskan dokumen: ADR yang diterima di `../../../04-arsitektur.md` dan `../../sad.md`; `../../module-map.md` (tanpa `admin_roles`, tambah `admin_challenges`, `admin_login_throttle`, `secret-box`); `../../context-map.md` 5.1 dan katalog event; buktikan semua kriteria penerimaan, perbarui status spec, penuhi Definition of Done (`../../engineering-standards.md` 12)
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Disetujui Neppo | Neppo |
