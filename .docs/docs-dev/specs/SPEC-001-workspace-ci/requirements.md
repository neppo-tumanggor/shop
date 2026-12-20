# Requirements Document — SPEC-001 Workspace, CI, dan gerbang kualitas

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.3 | 2026-12-20 | Neppo | Disetujui |

## Introduction

Spec ini menyiapkan kerangka repositori `shop` dan pipeline CI sehingga setiap pull request sejak hari pertama diperiksa otomatis terhadap `../../engineering-standards.md`. Tidak ada fitur bisnis di sini; spec ini membuat jalur yang dipakai semua spec berikutnya.

Rujukan: `../../engineering-standards.md` bagian 1a, 2, 3, 7, 8 · `../../module-map.md` bagian 1–3 · `../../context-map.md` bagian 5 · Q-21, Q-22, Q-23 · RISK-009, RISK-010, RISK-017 · ADR-007, ADR-014.

**Di luar ruang lingkup:** logika bisnis (SPEC-002 dst.), pipeline rilis bertanda tangan (SPEC-041), deploy ke staging (SPEC-040).

## Glossary

- **Repository**: repositori Git `shop` di GitHub.
- **Workspace**: workspace Cargo di `backend/`.
- **CI**: workflow GitHub Actions `.github/workflows/ci.yml`.
- **Gate**: satu pemeriksaan otomatis yang dapat menggagalkan PR.
- **ci-ok**: status agregat yang wajib lulus sebelum merge.
- **Architecture_Test**: uji otomatis yang memeriksa arah dependensi crate dan awalan tabel SQL.
- **Main**: branch `main`.

> Kriteria penerimaan memakai notasi **EARS** (Easy Approach to Requirements Syntax). Kata kunci EARS ditulis dalam bahasa Inggris (WHEN, IF, WHILE, WHERE, THE … SHALL), isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Struktur repositori

**User Story:** Sebagai pengembang (manusia atau AI agent), saya ingin struktur repositori yang tetap dan sesuai module map, agar setiap kode punya tempat yang jelas.

#### Acceptance Criteria
1. THE Repository SHALL memiliki folder tingkat atas `backend/`, `frontend/`, `deploy/`, `tools/`, `.github/`, `.docs/`, dan `.docs-master/`.
2. THE Workspace SHALL memuat setiap crate yang terdaftar di `module-map.md` bagian 2.2 di bawah `backend/crates/`.
3. WHEN seorang pengembang mengklon Repository tanpa cache, THE Repository SHALL dapat dibangun dengan `cargo build --workspace` dan `pnpm build` tanpa error dan tanpa peringatan.
4. THE Repository SHALL menyediakan `README.md` root yang menjelaskan prasyarat (Rust 1.100, Node 26, pnpm, PostgreSQL 18), cara menjalankan pemeriksaan lokal, dan alur spec-driven.

### Requirement 2 — Toolchain dan workspace Rust

**User Story:** Sebagai pemilik platform, saya ingin versi toolchain dan dependensi dikunci di satu tempat, agar build dapat diulang dan pembaruan terkendali.

#### Acceptance Criteria
1. THE Workspace SHALL mengunci toolchain ke Rust 1.100.0 melalui `rust-toolchain.toml`.
2. THE Workspace SHALL menetapkan `edition = "2024"` dan `rust-version = "1.100"` di `[workspace.package]`.
3. THE Workspace SHALL mendeklarasikan versi semua dependensi pihak ketiga di `[workspace.dependencies]`.
4. IF sebuah crate mendeklarasikan versi dependensi sendiri di luar `[workspace.dependencies]`, THEN THE CI SHALL menggagalkan PR.
5. THE Workspace SHALL memakai `panic = "unwind"` pada profil rilis (ADR-014).

### Requirement 3 — Format dan lint Rust

**User Story:** Sebagai peninjau, saya ingin gaya dan kualitas kode Rust diperiksa mesin, agar tinjauan fokus pada logika.

#### Acceptance Criteria
1. THE Workspace SHALL mendefinisikan semua lint di satu tabel `[workspace.lints]`, dan setiap crate SHALL memakai `[lints] workspace = true`.
2. WHEN sebuah PR berisi kode yang tidak sesuai `rustfmt`, THE CI SHALL menggagalkan gate format.
3. WHEN sebuah PR menghasilkan satu atau lebih peringatan clippy (termasuk grup `pedantic`), THE CI SHALL menggagalkan gate lint.
4. WHEN kode produksi memakai `unwrap`, `expect`, `panic!`, `todo!`, `dbg!`, atau `unsafe`, THE CI SHALL menggagalkan gate lint.
5. WHEN kode di luar crate `supervisor` memanggil `tokio::spawn` atau `std::thread::spawn`, THE CI SHALL menggagalkan gate lint dengan pesan yang merujuk ADR-014.

### Requirement 4 — Keamanan rantai pasok

**User Story:** Sebagai pemilik platform, saya ingin dependensi dan workflow terlindungi dari paket berbahaya, agar toko klien tidak tertular celah dari luar.

#### Acceptance Criteria
1. WHEN sebuah dependensi Rust memiliki advisori RustSec, lisensi di luar daftar izin, atau sumber selain crates.io, THE CI SHALL menggagalkan gate keamanan.
2. WHEN `pnpm audit` melaporkan temuan tingkat sedang atau lebih tinggi, THE CI SHALL menggagalkan gate keamanan.
3. WHEN diff sebuah PR berisi rahasia yang terdeteksi gitleaks, THE CI SHALL menggagalkan gate rahasia.
4. THE CI SHALL mengunci setiap GitHub Action ke SHA commit, bukan tag.
5. THE Workspace SHALL menetapkan `global-min-publish-age = "3 days"`, dan frontend SHALL menetapkan `minimumReleaseAge` 3 hari.
6. THE CI SHALL berjalan dengan izin token `contents: read`.

### Requirement 5 — Kerangka frontend

**User Story:** Sebagai pengembang frontend, saya ingin kerangka Next.js yang ketat sejak awal, agar kesalahan tipe dan aksesibilitas tertangkap dini.

#### Acceptance Criteria
1. THE Repository SHALL memuat aplikasi Next.js 16 (App Router) di `frontend/`, dengan Node.js 26 dikunci di `.nvmrc` dan `engines`.
2. THE frontend SHALL memakai TypeScript dengan `strict`, `noUncheckedIndexedAccess`, dan `exactOptionalPropertyTypes`.
3. WHEN sebuah PR menghasilkan peringatan ESLint, error `tsc`, atau perbedaan Prettier, THE CI SHALL menggagalkan gate frontend.
4. WHEN sebuah fitur di `src/features/` mengimpor fitur lain, THE CI SHALL menggagalkan gate lint.
5. THE frontend SHALL memuat satu halaman placeholder dan satu uji Vitest agar pipeline berjalan.

### Requirement 6 — Uji arsitektur

**User Story:** Sebagai pemilik platform, saya ingin batas antar-konteks dijaga otomatis, agar arsitektur tidak rusak perlahan oleh kode yang ditulis cepat.

#### Acceptance Criteria
1. WHEN sebuah crate bergantung pada crate lain di luar graf yang diizinkan di `context-map.md` bagian 5.1, THE Architecture_Test SHALL gagal dengan pesan `crate A tidak boleh bergantung pada crate B (context-map 5.2)`.
2. WHEN sebuah crate `domain-*` bergantung pada `axum`, `tower`, atau `hyper`, THE Architecture_Test SHALL gagal.
3. WHEN kode SQL di sebuah crate atau migrasi menyebut tabel tanpa awalan konteks pemiliknya, THE Architecture_Test SHALL gagal.
4. THE Architecture_Test SHALL memiliki uji negatif dengan graf dan SQL palsu yang membuktikan kriteria 1 sampai 3.

### Requirement 7 — Pipeline CI dan status wajib

**User Story:** Sebagai pemilik produk, saya ingin satu status yang menyatakan PR aman digabung, agar keputusan merge sederhana.

#### Acceptance Criteria
1. WHEN sebuah PR dibuka atau diperbarui ke Main, THE CI SHALL menjalankan semua gate aktif secara paralel.
2. THE CI SHALL menerbitkan status `ci-ok` yang lulus hanya jika semua gate aktif lulus.
3. WHEN commit baru didorong ke branch yang sama, THE CI SHALL membatalkan run sebelumnya pada branch itu.
4. THE CI SHALL menyelesaikan seluruh gate pada PR biasa dalam waktu kurang dari 10 menit (Q-23).
5. WHILE belum ada kode yang dapat diuji untuk sebuah gate (OpenAPI, E2E, Lighthouse, k6, ukuran bundel, migrasi, ketahanan), THE CI SHALL memuat job gate tersebut dalam keadaan dilewati, siap diaktifkan oleh spec yang disebut di `design.md`.

### Requirement 8 — Perlindungan branch dan alur PR

**User Story:** Sebagai pemilik produk, saya ingin tidak ada perubahan yang masuk ke Main tanpa pemeriksaan dan persetujuan saya.

#### Acceptance Criteria
1. IF seseorang mendorong langsung ke Main, THEN THE Repository SHALL menolak push tersebut.
2. THE Repository SHALL mewajibkan status `ci-ok` dan satu persetujuan sebelum merge ke Main.
3. THE Repository SHALL hanya mengizinkan squash merge dan riwayat linear pada Main.
4. WHEN sebuah PR dibuat, THE Repository SHALL menampilkan templat PR dengan bagian wajib dari `engineering-standards.md` bagian 7.3.
5. THE Repository SHALL mengonfigurasi pembaruan dependensi otomatis mingguan untuk Cargo, npm, dan GitHub Actions.

### Requirement 9 — Pemeriksaan lokal

**User Story:** Sebagai pengembang dan AI agent, saya ingin menjalankan pemeriksaan yang sama dengan CI di mesin sendiri, agar kegagalan tertangkap sebelum push.

#### Acceptance Criteria
1. THE Repository SHALL menyediakan satu perintah lokal yang menjalankan format, lint, uji, uji arsitektur, dan audit untuk backend dan frontend.
2. WHERE hook lokal dipasang, WHEN pengembang membuat commit, THE hook SHALL memeriksa format file yang di-stage, rahasia, dan format pesan Conventional Commits.
3. THE AI agent SHALL memasang dan menjalankan hook lokal sebelum setiap commit.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat sebagai satu dokumen `SPEC-001-workspace-ci.md` | Neppo, Claude |
| 0.2 | 2026-12-20 | Dipecah ke gaya Kiro: requirements dengan user story dan kriteria EARS | Neppo, Claude |
| 0.3 | 2026-12-20 | Disetujui Neppo | Neppo |
