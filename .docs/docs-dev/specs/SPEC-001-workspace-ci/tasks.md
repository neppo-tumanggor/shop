# Implementation Plan — SPEC-001 Workspace, CI, dan gerbang kualitas

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.3 | 2026-12-20 | Neppo | Disetujui |

> Format mengikuti Kiro: setiap tugas adalah kotak centang yang bisa dikerjakan dan diverifikasi sendiri. Sub-tugas bertanda `*` bersifat opsional dan tidak menahan penyelesaian induknya. Tugas dikelompokkan dalam **gelombang (wave)**: tugas dalam satu gelombang boleh dikerjakan paralel, gelombang berikutnya menunggu gelombang sebelumnya selesai. Setiap tugas merujuk kriteria penerimaan di `requirements.md` (mis. `2.1` = Requirement 2, kriteria 1).
>
> Jangan mulai sebelum `requirements.md` dan `design.md` berstatus **Disetujui**.

## Wave 1 — Kerangka

- [x] 1. Buat struktur repositori dan berkas dasar
  - Buat folder `backend/`, `frontend/`, `deploy/`, `tools/`, `.github/` sesuai design "Struktur repositori"
  - Tambahkan `.gitignore`, `README.md` root (prasyarat, pemeriksaan lokal, alur spec-driven), `deploy/README.md`, `tools/README.md`
  - _Requirements: 1.1, 1.4_

- [x] 2. Siapkan workspace Rust
  - [x] 2.1 Tulis `backend/Cargo.toml` dengan `[workspace]`, `[workspace.package]`, `[workspace.dependencies]`, `[profile.release]` sesuai design C1
    - _Requirements: 2.2, 2.3, 2.5_
  - [x] 2.2 Tambahkan `rust-toolchain.toml` (1.100.0), `.cargo/config.toml` (`global-min-publish-age`), `rustfmt.toml`
    - _Requirements: 2.1, 4.5_
  - [x] 2.3 Buat semua crate dari `module-map.md` 2.2 sebagai crate kosong (`lib.rs` atau `main.rs` minimal dengan dokumentasi crate), masing-masing `[lints] workspace = true`
    - _Requirements: 1.2, 3.1_
  - [x] 2.4 Tulis `[workspace.lints]` dan `clippy.toml` (`disallowed-methods`)
    - _Requirements: 3.1, 3.4, 3.5_
  - [x] 2.5 Tulis `deny.toml` dan `sqlx.toml`; buat `migrations/.gitkeep`
    - _Requirements: 4.1_

- [x] 3. Siapkan kerangka frontend
  - [x] 3.1 Inisialisasi Next.js 16 dengan pnpm, Node 26 (`.nvmrc`, `engines`, `packageManager`, `minimumReleaseAge`)
    - _Requirements: 5.1, 4.5_
  - [x] 3.2 Konfigurasi `tsconfig.json` strict, ESLint flat config (termasuk `import/no-restricted-paths`), Prettier
    - _Requirements: 5.2, 5.3, 5.4_
  - [x] 3.3 Pasang Tailwind CSS 4, `@base-ui/react`, `lucide-react`; buat folder `src/{app,features,components/ui,lib,styles}`
    - _Requirements: 5.1_
  - [x] 3.4 Tambahkan halaman placeholder dan satu uji Vitest dengan cakupan V8
    - _Requirements: 5.5_

## Wave 2 — Uji arsitektur dan pemeriksaan lokal

- [x] 4. Implementasikan uji arsitektur `backend/tests/architecture.rs`
  - [x] 4.1 Tulis fungsi murni `check_dependency_graph` dan daftar izin dari `context-map.md` 5.1
    - _Requirements: 6.1, 6.2_
  - [x] 4.2 Tulis fungsi murni `check_sql_prefixes` dan pemetaan awalan → crate
    - _Requirements: 6.3_
  - [x] 4.3 Hubungkan ke data nyata (`cargo metadata`, berkas `.rs` dan `.sql`), kumpulkan semua pelanggaran sebelum gagal
    - _Requirements: 6.1, 6.3_
  - [x] 4.4 Tulis uji negatif dengan fixture graf dan SQL palsu (TC-032, TC-033)
    - _Requirements: 6.4_
  - [x]* 4.5 Tulis uji berbasis properti untuk P1 dan P2 dengan `proptest`
    - _Requirements: 6.1, 6.3_

- [x] 5. Siapkan pemeriksaan lokal
  - [x] 5.1 Tulis `tools/check.sh` sesuai design C7
    - _Requirements: 9.1_
  - [x] 5.2 Tulis `lefthook.yml` (pre-commit dan commit-msg) dan `.gitleaks.toml`
    - _Requirements: 9.2, 9.3, 4.3_

## Wave 3 — CI dan perlindungan repositori

- [x] 6. Tulis workflow `.github/workflows/ci.yml`
  - [x] 6.1 Job `rust-check`, `rust-test` (service PostgreSQL 18), `rust-arch`, `rust-security`, termasuk cek `workspace = true`
    - _Requirements: 2.4, 3.2, 3.3, 3.4, 3.5, 4.1, 6.1_
  - [x] 6.2 Job `frontend-check`, `frontend-test`, `frontend-security`
    - _Requirements: 4.2, 5.3_
  - [x] 6.3 Job `secrets` (gitleaks pada diff PR)
    - _Requirements: 4.3_
  - [x] 6.4 Job `ci-ok` dengan `needs:` semua job aktif; `concurrency`; `permissions: contents: read`; semua action dikunci SHA; cache Rust dan pnpm
    - _Requirements: 4.4, 4.6, 7.1, 7.2, 7.3_
  - [x] 6.5 Tambahkan job gate bertahap dalam keadaan dilewati sesuai design C5
    - _Requirements: 7.5_

- [x] 7. Lindungi repositori
  - [x] 7.1 Tulis `.github/pull_request_template.md` dan `.github/dependabot.yml`
    - _Requirements: 8.4, 8.5_
  - [ ] 7.2 Aktifkan ruleset `main` (wajib PR, `ci-ok`, 1 persetujuan, linear, squash saja, tanpa force push) — dilakukan oleh Neppo di pengaturan GitHub; AI agent menyiapkan langkahnya di PR
    - _Requirements: 8.1, 8.2, 8.3_

## Wave 4 — Verifikasi

- [ ] 8. Buktikan semua gate bekerja
  - [x] 8.1 Buka PR percobaan untuk S2 (`unwrap`), S4 (`tokio::spawn`), S5 (lisensi GPL), S6 (rahasia), S7 (`any`); catat tautan run yang gagal di PR SPEC-001, lalu tutup PR percobaan (TC-034)
    - Hasil (TC-034, PR percobaan #7–#11, semua ditutup): S2 `unwrap` gagal di `rust-check` ([run](https://github.com/neppo-tumanggor/shop/actions/runs/50610597034)); S4 `tokio::spawn` gagal di `rust-check` dengan pesan disallowed method ([run](https://github.com/neppo-tumanggor/shop/actions/runs/50610600895)); S5 lisensi GPL-3.0 (`rustscan`) gagal di `rust-security` ([run](https://github.com/neppo-tumanggor/shop/actions/runs/50610604565)); S6 rahasia palsu gagal di `secrets` ([run](https://github.com/neppo-tumanggor/shop/actions/runs/50610608005)); S7 `any` gagal di `frontend-check` ([run](https://github.com/neppo-tumanggor/shop/actions/runs/50610611222)). Job lain pada tiap PR lulus, dan `ci-ok` gagal pada kelimanya.
    - _Requirements: 3.4, 3.5, 4.1, 4.3, 5.3_
  - [x] 8.2 Build dari klon baru tanpa cache (TC-035) — lulus lokal pada klon bersih (`cargo build --workspace --locked`, `pnpm build`, tanpa peringatan kompilator); ulangi di CI pada PR ini
    - _Requirements: 1.3_
  - [x] 8.3 Pastikan total waktu CI pada PR SPEC-001 < 10 menit; catat waktu tiap job
    - Hasil: total satu run 143 detik (< 10 menit). Per job: rust-test 44 s, frontend-check 33 s, frontend-test 32 s, rust-check 23 s, rust-security 22 s, rust-arch 22 s, frontend-security 14 s, secrets 6 s.
    - _Requirements: 7.4_
  - [ ] 8.4 Uji push langsung ke `main` ditolak
    - **Tertahan:** repositori privat di paket GitHub gratis tidak dapat memakai ruleset atau proteksi branch (API menjawab "Upgrade to GitHub Pro or make this repository public"). **Keputusan Neppo (2026-12-20): tanpa proteksi branch untuk sementara (opsi 3).** Task 7.2 dan 8.4 ditunda; aturan wajib PR dan `ci-ok` dijaga lewat disiplin, dan AI agent tetap tidak boleh merge sendiri. Rencana: upgrade ke GitHub Pro menjelang rilis, lalu aktifkan ruleset (langkah ada di PR #1) dan jalankan 8.4.
    - _Requirements: 8.1_

- [x] 9. Tutup spec (Selesai atas persetujuan Neppo; 7.2 dan 8.4 dikecualikan sampai upgrade)
  - Perbarui `../specification-index.md` (status **Selesai**) dan `../../../05-rencana-uji.md` bila ada kasus uji baru
  - Pastikan Definition of Done (`../../engineering-standards.md` bagian 12) terpenuhi
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.2 | 2026-12-20 | Dibuat (gaya Kiro) | Neppo, Claude |
| 0.3 | 2026-12-20 | Disetujui Neppo | Neppo |
