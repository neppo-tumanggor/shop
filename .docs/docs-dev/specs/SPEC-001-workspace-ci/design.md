# Design Document — SPEC-001 Workspace, CI, dan gerbang kualitas

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.4 | 2026-12-20 | Neppo | Disetujui (catatan implementasi menunggu tinjauan) |

## Overview

Rancangan ini mewujudkan `requirements.md` (Requirement 1 sampai 9): kerangka monorepo, workspace Rust dengan konfigurasi lint dan audit terpusat, kerangka Next.js yang ketat, uji arsitektur, serta workflow CI dengan satu status wajib `ci-ok`. Semua versi mengikuti `../../engineering-standards.md` bagian 1a.

## Architecture

### Struktur repositori (Req 1)
```
shop/
├── .docs/  .docs-master/
├── backend/
│   ├── Cargo.toml  Cargo.lock  rust-toolchain.toml  rustfmt.toml  clippy.toml  deny.toml  sqlx.toml
│   ├── .cargo/config.toml
│   ├── crates/<semua crate dari module-map 2.2>/
│   ├── migrations/            (kosong, berisi .gitkeep)
│   └── tests/architecture.rs
├── frontend/
│   ├── package.json  pnpm-lock.yaml  .nvmrc  tsconfig.json  eslint.config.mjs  prettier.config.mjs  vitest.config.ts
│   └── src/{app,features,components/ui,lib,styles}/
├── deploy/  tools/            (berisi README.md; tools/check.sh)
├── .github/
│   ├── workflows/ci.yml
│   ├── pull_request_template.md
│   └── dependabot.yml
├── .gitignore  .gitleaks.toml  lefthook.yml  README.md
```

### Alur CI
```
PR / push ke main
   │
   ├─ rust-check ──────┐
   ├─ rust-test ───────┤
   ├─ rust-arch ───────┤
   ├─ rust-security ───┤
   ├─ frontend-check ──┼──► ci-ok (wajib untuk merge)
   ├─ frontend-test ───┤
   ├─ frontend-security┤
   ├─ secrets ─────────┤
   └─ [gate bertahap, dilewati di M1] ┘
```

## Components and Interfaces

### C1. Workspace Rust (Req 2, 3, 4)
- `backend/Cargo.toml`: `[workspace]` dengan `resolver = "3"` dan `members = ["crates/*"]`.
- `[workspace.package]`: `edition = "2024"`, `rust-version = "1.100"`, `license = "Proprietary"`, `publish = false`.
- `[workspace.dependencies]`: Tokio 1.53 (LTS), Axum 0.8, SQLx 0.9 (fitur `postgres`, `runtime-tokio`, `tls-rustls`, `uuid`, `time`, `macros`, `migrate`), `thiserror` 2, `tracing`, `serde`, `uuid` (fitur `v7`). Crate menulis `dep = { workspace = true }`.
- `[workspace.lints]`:
  - `rust`: `unsafe_code = "forbid"`, `unused_crate_dependencies = "warn"`, `missing_docs = "warn"`.
  - `clippy`: `pedantic = { level = "warn", priority = -1 }`, `unwrap_used`, `expect_used`, `panic`, `todo`, `dbg_macro`, `await_holding_lock` = `"deny"`; `missing_errors_doc = "warn"`.
  - Setiap crate: `[lints] workspace = true`. Modul `tests` boleh `#[allow(clippy::unwrap_used, clippy::expect_used)]`.
- `[profile.release]`: `panic = "unwind"` (ADR-014), `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`.
- `rust-toolchain.toml`: `channel = "1.100.0"`, `components = ["rustfmt", "clippy", "llvm-tools-preview"]`.
- `.cargo/config.toml`: `global-min-publish-age = "3 days"`.
- `rustfmt.toml`: `max_width = 100`, `imports_granularity = "Crate"`, `group_imports = "StdExternalCrate"`.
- `clippy.toml`: `disallowed-methods` untuk `tokio::spawn` dan `std::thread::spawn` dengan alasan "pakai supervisor::spawn_supervised (ADR-014)"; crate `supervisor` diberi `#[allow]` setempat.
- `deny.toml`: lisensi yang diizinkan MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Unicode-3.0, Zlib, MPL-2.0; advisori RustSec ditolak; sumber hanya crates.io; duplikat versi diberi peringatan.
- Pemeriksaan Req 2.4 (versi di luar workspace): skrip kecil di `rust-check` yang memastikan setiap dependensi di `crates/*/Cargo.toml` memakai `workspace = true`.

### C2. Kerangka frontend (Req 5)
- Node.js 26 (`.nvmrc`, `engines.node = ">=26 <27"`), pnpm dikunci di `packageManager`, `minimumReleaseAge` 3 hari.
- Next.js 16 App Router, Tailwind CSS 4 (`@theme` di `src/styles/globals.css`), `@base-ui/react` 1.x, `lucide-react`.
- `tsconfig.json`: `strict`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, `noImplicitOverride`, alias `@/*` → `src/*`.
- ESLint flat config: `next/core-web-vitals`, `typescript-eslint` `strictTypeChecked`, `jsx-a11y` strict, `import/no-cycle`, `import/no-restricted-paths` (fitur tidak saling impor), `no-console` (kecuali `warn`/`error`).
- Prettier `printWidth: 100`; Vitest dengan cakupan V8.
- `app/page.tsx` placeholder ("Toko sedang disiapkan") dan satu uji Vitest contoh.

### C3. Uji arsitektur `backend/tests/architecture.rs` (Req 6)
- Antarmuka: fungsi murni `check_dependency_graph(graph, allowed) -> Vec<Violation>` dan `check_sql_prefixes(files, prefix_map) -> Vec<Violation>`, dipanggil oleh uji yang membaca data nyata (`cargo metadata --format-version 1`, berkas `crates/*/src/**/*.rs`, `migrations/*.sql`).
- Daftar izin graf disalin dari `context-map.md` bagian 5.1 ke konstanta di dalam uji; perubahan graf wajib lewat ADR (`context-map.md` 5.3).
- Pemindaian SQL: nama tabel setelah `FROM`, `JOIN`, `INTO`, `UPDATE`, `CREATE TABLE`, `ALTER TABLE` harus berawalan konteks pemilik crate (pemetaan awalan → crate di dalam uji).
- Uji negatif memakai graf dan SQL palsu di `tests/fixtures/`.

### C4. Workflow CI `.github/workflows/ci.yml` (Req 4, 7)
Pemicu: `pull_request` ke `main`, `push` ke `main`, `workflow_dispatch`. `concurrency` membatalkan run lama per branch. Semua action dikunci SHA. `permissions: contents: read`.

| Job | Langkah | Gagal bila |
|-----|---------|-----------|
| `rust-check` | `cargo fmt --check`; `cargo clippy --workspace --all-targets --all-features -- -D warnings`; cek `workspace = true` | Perbedaan format, peringatan, versi dependensi lokal |
| `rust-test` | Service PostgreSQL 18; `cargo nextest run --workspace`; `cargo llvm-cov nextest` (ambang bertahap) | Uji gagal, cakupan turun |
| `rust-arch` | `cargo test --test architecture` | Pelanggaran graf atau awalan tabel |
| `rust-security` | `cargo deny check`; `cargo audit` | Advisori, lisensi, sumber terlarang |
| `frontend-check` | `pnpm install --frozen-lockfile`; `prettier --check`; `eslint --max-warnings 0`; `tsc --noEmit` | Format, peringatan, error tipe |
| `frontend-test` | `vitest run --coverage`; `next build` | Uji gagal, build gagal |
| `frontend-security` | `pnpm audit --audit-level moderate` | Temuan sedang ke atas |
| `secrets` | gitleaks pada diff PR | Rahasia terdeteksi |
| `ci-ok` | `needs:` semua job aktif; gagal jika ada yang gagal | — |

Cache Rust (`Swatinem/rust-cache` atau setara) dan cache pnpm store. Target total < 10 menit; waktu tiap job dicatat, dan tiga kali berturut-turut di atas 10 menit memicu issue optimasi.

### C5. Gate bertahap (Req 7.5)
| Gate | Keadaan di SPEC-001 | Diaktifkan oleh |
|------|---------------------|-----------------|
| Cakupan backend ≥ 90 % | Aktif "tidak boleh turun"; ambang absolut saat ada logika | SPEC-002 |
| Cakupan frontend ≥ 75 % | Sama | SPEC-007 |
| Kontrak OpenAPI sinkron | Job ada, dilewati | SPEC-005 |
| E2E + axe (Playwright) | Job ada, dilewati | SPEC-007 |
| Lighthouse CI, ukuran bundel (`next build --analyze`) | Job ada, dilewati | SPEC-013 |
| k6 ringkas | Job ada, dilewati | SPEC-013 |
| Migrasi dari nol dan dari rilis sebelumnya | Job ada, dilewati | SPEC-002 |
| Uji ketahanan (TC-029, TC-030) | Job ada, dilewati | SPEC-003 |

### C6. Perlindungan repositori (Req 8)
- Ruleset `main`: wajib PR, wajib `ci-ok`, 1 persetujuan, riwayat linear, tanpa force push dan hapus, hanya squash merge.
- `pull_request_template.md`: ringkasan, `SPEC-xxx` dan ID terkait, cara menguji, dampak ke `.docs`, daftar periksa keamanan, tangkapan layar UI.
- `dependabot.yml`: `cargo` (`/backend`), `npm` (`/frontend`), `github-actions` (`/`), mingguan, patch/minor dikelompokkan per ekosistem.
- `.gitignore`: `target/`, `node_modules/`, `.next/`, `*.env`, `shop.env`; `.sqlx/` dan `pnpm-lock.yaml` tetap di-commit.

### C7. Pemeriksaan lokal (Req 9)
- `tools/check.sh`: menjalankan berurutan fmt, clippy, nextest, uji arsitektur, `cargo deny`, lalu prettier, eslint, tsc, vitest. Berhenti pada kegagalan pertama dengan kode keluar bukan nol.
- `lefthook.yml`: pre-commit `cargo fmt --check`, `prettier --check` untuk file yang di-stage, gitleaks `protect --staged`; commit-msg memeriksa Conventional Commits.

## Data Models

Tidak ada tabel atau migrasi. `backend/migrations/` kosong. `sqlx.toml` berisi konfigurasi dasar (variabel `DATABASE_URL`, folder migrasi).

## Correctness Properties

Properti yang harus selalu benar, diuji dengan uji berbasis properti (`proptest`) pada fungsi murni C3:

- **P1 (Req 6.1):** Untuk setiap graf dependensi G dan daftar izin A, `check_dependency_graph(G, A)` kosong **jika dan hanya jika** setiap sisi di G ada di A.
- **P2 (Req 6.3):** Untuk setiap teks SQL S dan pemetaan awalan M, setiap nama tabel di S yang tidak berawalan M(crate) menghasilkan tepat satu pelanggaran, dan tabel yang berawalan benar tidak menghasilkan pelanggaran.
- **P3 (Req 7.2):** Untuk setiap kombinasi hasil job aktif, `ci-ok` lulus **jika dan hanya jika** semua job aktif lulus. (Dibuktikan lewat konfigurasi `needs:` dan PR percobaan, bukan PBT.)

## Error Handling

- Setiap gate gagal dengan pesan yang menunjuk aturan sumbernya, mis. `clippy::unwrap_used`, `disallowed method tokio::spawn: pakai supervisor::spawn_supervised (ADR-014)`, `crate domain-catalog tidak boleh bergantung pada domain-sales (context-map 5.2)`.
- Uji arsitektur mengumpulkan **semua** pelanggaran sebelum gagal, bukan berhenti di yang pertama.
- Kegagalan jaringan saat mengunduh dependensi di CI dicoba ulang sekali; kegagalan kedua menggagalkan job (bukan dilewati).

## Testing Strategy

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-032 | Uji arsitektur menolak graf terlarang dan menerima graf sah (fixture + P1) | Unit + PBT | Req 6.1, 6.2, 6.4 |
| TC-033 | Uji arsitektur menolak SQL tanpa awalan konteks (fixture + P2) | Unit + PBT | Req 6.3, 6.4 |
| TC-034 | PR percobaan berisi `unwrap`, `tokio::spawn`, lisensi GPL, rahasia, `any` gagal di job yang tepat | Manual sekali, tautan run CI dicatat di PR | Req 3.4, 3.5, 4.1, 4.3, 5.3 |
| TC-035 | Build dari klon baru tanpa cache | Manual sekali | Req 1.3 |

## Keputusan terbuka

Tidak ada. Semua keputusan sudah dijawab Neppo pada 2026-12-20:
1. **Pembaruan dependensi otomatis:** **Dependabot** (bawaan GitHub).
2. **Hook lokal:** **lefthook**, wajib untuk AI agent.
3. **Pelari tugas lokal:** **`tools/check.sh`**.

## Catatan implementasi

Penyimpangan kecil yang ditemukan saat implementasi; menunggu tinjauan Neppo di PR SPEC-001.

1. **Paket akar `shop-backend`.** Workspace virtual tidak dapat memiliki target uji, sehingga `backend/Cargo.toml` memuat paket kecil `shop-backend` (hanya `src/lib.rs` kosong dan `tests/architecture.rs`) agar perintah `cargo test --test architecture` di C3 dan C4 berlaku. Paket ini bukan crate dari `module-map.md` 2.2 dan tidak berisi logika.
2. **`global-min-publish-age`** berada di tabel `[registry]` pada `.cargo/config.toml` (Cargo 1.100), bukan di tingkat atas.
3. **`cargo deny --workspace check`.** Tanpa `--workspace`, `cargo deny` hanya memeriksa paket akar dan melewatkan crate di `crates/*`.
4. **ESLint 9 dan TypeScript 6.0.** `typescript-eslint` 8 dan `eslint-config-next` 16.5 belum mendukung TypeScript 7 (`<6.1.0`), dan plugin `import`/`jsx-a11y` belum mendukung ESLint 10. Naikkan setelah dukungan tersedia. Versi paket lain mengikuti rilis terbaru yang lolos `minimumReleaseAge`.
5. **Opsi `rustfmt` `imports_granularity` dan `group_imports`** hanya berlaku di toolchain nightly; di stable `cargo fmt` mencetak peringatan dan mengabaikannya. Tetap dicantumkan sesuai standar.
6. **Gate cakupan "tidak boleh turun"** memakai baseline di `tools/coverage-baseline/*.txt` dan `tools/coverage-gate.sh`.
7. **Pemeriksaan `workspace = true`** ditulis sebagai `tools/check_workspace_deps.py` (Python 3.11+, tersedia di runner GitHub).
8. **gitleaks** dipasang di CI dari rilis resmi dengan verifikasi SHA-256 (bukan `gitleaks-action`, yang memerlukan lisensi untuk organisasi). Pemeriksaan commit-msg ada di `tools/check-commit-msg.sh`.
9. **Pemindaian SQL** memakai tokenisasi sederhana (bukan parser SQL penuh): cukup untuk `FROM`, `JOIN`, `INTO`, `UPDATE`, `CREATE TABLE`, `ALTER TABLE`; crate `reporting` boleh membaca tabel mana saja tetapi hanya menulis ke `report_*`.
10. **Proteksi branch ditunda (C6, Req 8.1–8.3).** Repositori privat di paket GitHub gratis tidak mendapat ruleset. Keputusan Neppo 2026-12-20: berjalan tanpa proteksi; upgrade ke GitHub Pro direncanakan menjelang rilis.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat sebagai satu dokumen `SPEC-001-workspace-ci.md` | Neppo, Claude |
| 0.2 | 2026-12-20 | Dipecah ke gaya Kiro: design dengan komponen, correctness properties, testing strategy | Neppo, Claude |
| 0.3 | 2026-12-20 | Disetujui Neppo; keputusan terbuka ditutup (Dependabot, lefthook, tools/check.sh) | Neppo |
| 0.4 | 2026-12-20 | Catatan implementasi (penyimpangan kecil saat SPEC-001 dikerjakan) | Claude |
