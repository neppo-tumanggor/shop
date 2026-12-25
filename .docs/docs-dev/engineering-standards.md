# Engineering Standards — Platform Toko Online

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.4 | 2026-12-20 | Neppo | Draf |

> Standar wajib untuk semua kode di repositori, baik ditulis manusia maupun AI agent. Sebisa mungkin setiap aturan **ditegakkan otomatis** oleh alat atau CI; aturan yang tidak bisa diotomasi masuk daftar periksa tinjauan (bagian 11).
>
> Kata **WAJIB** = harus diikuti, pelanggaran memblokir merge. **SEBAIKNYA** = diikuti kecuali ada alasan tertulis di PR.
>
> Rujukan: `module-map.md` (struktur), `context-map.md` (dependensi), `sad.md` bagian 8 (konsep lintas modul), `../03-target-kualitas.md` (Q-xx), `../05-rencana-uji.md`, `../06-risiko-keamanan.md`, `../07-rencana-proyek-rilis.md`.

## 1. Prinsip

1. **Benar dulu, lalu cepat, lalu rapi.** Kebenaran uang dan stok tidak boleh dikorbankan demi kinerja.
2. **Sederhana dan eksplisit.** Kode yang mudah dibaca lebih berharga daripada kode yang pintar.
3. **Dokumen adalah sumber kebenaran.** Perubahan perilaku dimulai dari perubahan `.docs`.
4. **Otomasi menegakkan standar.** Jika aturan bisa dicek mesin, mesinlah yang mengecek.
5. **Kecil dan sering.** PR kecil, rilis sering, umpan balik cepat.

## 1a. Versi teknologi acuan (per 20 Desember 2026)

Diperiksa terhadap rilis resmi pada tanggal di atas. Ditinjau ulang setiap 3 bulan dan saat memulai tahap baru.

| Teknologi | Versi acuan | Catatan penting |
|-----------|-------------|-----------------|
| Rust | **1.100.0** (stabil terbaru, 12 Nov 2026); edisi **2024** (edisi terbaru) | Rust hanya mendukung versi stabil terbaru; naikkan toolchain setiap rilis 6 minggu setelah CI hijau. Fitur baru yang dipakai: tipe `!` stabil, `core::mem::DropGuard`, peringatan dependensi tak terpakai `[lints.cargo]`, `global-min-publish-age` |
| Tokio | **1.53.x (LTS sampai Sep 2027)** | Pakai jalur LTS agar stabil; terbaru 1.54.x |
| Axum | **0.8.x** (0.8.9) | Sintaks path `/{id}` (bukan `/:id`) |
| SQLx | **0.9.x** | Ada `sqlx.toml`; `query()` hanya menerima string yang aman (`SqlSafeStr`); `AssertSqlSafe` dilarang tanpa tinjauan |
| PostgreSQL | **18** | Fungsi bawaan `uuidv7()` (ADR-010); paket bawaan Ubuntu 26.04 |
| Node.js | **26 (Active LTS)** | Node 24 sudah Maintenance LTS |
| Next.js | **16.x** (16.5) | Turbopack bawaan; `middleware.ts` diganti `proxy.ts` sejak Next 16; `next build --analyze` untuk laporan bundel |
| Tailwind CSS | **4.x** (4.3) | Konfigurasi CSS-first lewat `@theme` di CSS, tanpa `tailwind.config.js` |
| Base UI | **`@base-ui/react` 1.x** (1.6) | Versi stabil 1.x |
| OS server | **Ubuntu 26.04 LTS** (utama), Ubuntu 24.04 LTS | |

Aturan pembaruan:
- Patch dan minor dependensi diperbarui otomatis lewat PR bot (Dependabot/Renovate) dan wajib lolos CI.
- Versi mayor dinaikkan lewat PR tersendiri dengan catatan di changelog.
- `global-min-publish-age = "3 days"` di `.cargo/config.toml` dan masa tunggu serupa di pnpm (`minimumReleaseAge`) untuk mengurangi risiko serangan rantai pasok (RISK-009).

## 2. Rust (backend)

### 2.1 Versi dan alat
| Hal | Standar |
|-----|---------|
| Toolchain | Rust **1.100.0**, dikunci di `rust-toolchain.toml` (dinaikkan tiap rilis stabil); `edition = "2024"` dan `rust-version = "1.100"` di `[workspace.package]` |
| Format | `rustfmt` (bawaan, `max_width = 100`) — **WAJIB**, dicek CI |
| Lint | `cargo clippy --all-targets --all-features -- -D warnings` dengan grup `clippy::pedantic` aktif — **WAJIB** (Q-22) |
| Konfigurasi lint | Satu tabel `[workspace.lints]` di `Cargo.toml` root, setiap crate memakai `[lints] workspace = true` (bukan atribut `#![...]` per file) |
| Lint yang dilarang dimatikan global | `unsafe_code = "forbid"`, `unused_crate_dependencies` / `[lints.cargo]` dependensi tak terpakai, `clippy::unwrap_used`, `clippy::expect_used` (kecuali di uji), `clippy::panic`, `clippy::todo`, `clippy::dbg_macro` |
| Dependensi | `cargo deny` (lisensi, advisori, duplikat, sumber) dan `cargo audit` — **WAJIB** |
| Workspace | Versi dependensi dideklarasikan sekali di `[workspace.dependencies]` |

### 2.2 Penamaan
| Elemen | Gaya | Contoh |
|--------|------|--------|
| Crate | `kebab-case`, awalan `domain-` untuk konteks | `domain-sales` |
| Modul, fungsi, variabel | `snake_case` | `commit_reservation` |
| Tipe, trait, enum | `PascalCase` | `OrderStatus`, `PaymentProvider` |
| Konstanta | `SCREAMING_SNAKE_CASE` | `MAX_UPLOAD_BYTES` |
| Use case | Kata kerja + objek | `PlaceOrder`, `ConfirmPayment` |
| Error | `<Konteks>Error`, varian deskriptif | `SalesError::InvalidTransition` |
| Nama di kode | Bahasa Inggris, mengikuti kolom "Nama di kode" di `domain-map.md` bagian 7 | `ShippingRate` |

### 2.3 Struktur dan desain
- Ikuti struktur crate di `module-map.md` bagian 2.1 (domain / application / infrastructure). **WAJIB**
- `domain/` tanpa I/O, tanpa `sqlx`, tanpa `axum`. **WAJIB** (dicek uji arsitektur)
- Agregat menjaga invariannya sendiri: field privat, perubahan lewat metode yang mengembalikan `Result`. **WAJIB**
- Gunakan tipe untuk mencegah kesalahan: `Rupiah`, ID bertipe, `NonEmptyString`, enum status — bukan `i64`/`String` mentah. **WAJIB** untuk uang, ID, dan status.
- Fungsi ≤ 60 baris dan file ≤ 500 baris. **SEBAIKNYA**
- Hindari `clone()` yang tidak perlu di jalur panas; ukur sebelum mengoptimasi.
- Async hanya di application/infrastructure; jangan memblokir runtime Tokio (operasi CPU berat → `spawn_blocking`, mis. hash Argon2).

### 2.4 Error
- Error domain dan aplikasi memakai `thiserror` 2.x; operasi yang tidak mungkin gagal memakai `Result<T, !>` bila perlu; `anyhow` hanya di binary (`app-*`) untuk startup.
- Tidak ada `unwrap`/`expect`/`panic!` di kode produksi. **WAJIB**
- Setiap error yang sampai ke API dipetakan ke kode stabil (`INSUFFICIENT_STOCK`, `INVALID_TRANSITION`, ...) sesuai `sad.md` bagian 8.3.
- Error membawa konteks (ID entitas) tanpa data pribadi.

### 2.4a Isolasi kegagalan (ADR-014, `sad.md` 8.13)
- Profil rilis memakai `panic = "unwind"`; dilarang mengubah ke `abort`. **WAJIB**
- Setiap task latar dibuat lewat `supervisor::spawn_supervised(nama, kebijakan, fn)`; `tokio::spawn` langsung dilarang di luar crate `supervisor` (dicek `clippy::disallowed_methods`). **WAJIB**
- Job harus idempoten dan aman dimulai ulang kapan saja. **WAJIB**
- Kunci (`Mutex`/`RwLock`) tidak dipegang melintasi `.await` (`clippy::await_holding_lock`). **WAJIB**
- State bersama antar-permintaan hanya di PostgreSQL atau cache yang bisa dibangun ulang; tidak ada state penting yang hanya ada di memori. **WAJIB**
- Setiap panggilan keluar (DB, SMTP, HTTP) punya batas waktu. **WAJIB**

### 2.5 Basis data dan SQL
- Semua kueri lewat makro SQLx 0.9 yang diperiksa saat kompilasi (`query!`, `query_as!`); data offline (`.sqlx/`) dan `sqlx.toml` di-commit. **WAJIB**
- `sqlx::AssertSqlSafe` dan `raw_sql` hanya untuk migrasi/alat, dengan komentar alasan dan tinjauan. **WAJIB**
- Tidak ada SQL yang disusun dengan penggabungan string. **WAJIB**
- Tabel berawalan konteks (`sales_orders`); crate hanya menyentuh tabelnya sendiri. **WAJIB** (dicek CI)
- Setiap tabel: kunci utama UUID v7 `id`, `created_at`, `updated_at` (`timestamptz`); kolom uang `bigint` dengan sufiks `_idr`.
- Setiap foreign key dan kolom yang dipakai filter/urut diberi indeks.
- Nama migrasi: `YYYYMMDDHHMMSS_<konteks>_<deskripsi>.sql`. Migrasi **wajib** kompatibel mundur (expand/contract, ADR-011 diusulkan); tidak ada `DROP` kolom dalam rilis yang sama dengan penghentian pemakaiannya.
- Kueri baru di jalur panas diperiksa `EXPLAIN ANALYZE` dengan data uji 10.000 produk / 100.000 pesanan.

### 2.6 Logging
- `tracing` dengan log terstruktur JSON; level: `error` (butuh tindakan), `warn` (anomali), `info` (peristiwa bisnis penting), `debug` (pengembangan).
- **Dilarang** mencatat kata sandi, token, kode TOTP, kredensial SMTP, isi bukti transfer, email/ponsel utuh. **WAJIB**
- Setiap log permintaan membawa `request_id`.

### 2.7 Dokumentasi kode
- Setiap item `pub` punya komentar `///` yang menjelaskan **apa** dan **kapan dipakai**; fungsi yang bisa gagal punya bagian `# Errors`. (`clippy::missing_errors_doc` aktif)
- Komentar di dalam fungsi menjelaskan **mengapa**, bukan **apa**.
- Rujuk ID kebutuhan atau aturan bila relevan: `// BR-003: stok direservasi saat pesanan dibuat`.

## 3. TypeScript dan Next.js (frontend)

### 3.1 Versi dan alat
| Hal | Standar |
|-----|---------|
| Bahasa | TypeScript dengan `strict: true`, `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes` — **WAJIB** |
| Format | Prettier (bawaan + `printWidth: 100`) — **WAJIB** |
| Lint | ESLint: `next/core-web-vitals`, `@typescript-eslint/strict-type-checked`, `jsx-a11y/strict`, `import/no-cycle` — 0 peringatan **WAJIB** |
| Paket | `pnpm`, lockfile di-commit; Node.js 26 dikunci di `.nvmrc` dan `engines` |
| Dilarang | `any` (kecuali dengan komentar alasan), `// @ts-ignore` (pakai `@ts-expect-error` + alasan), `console.log` di kode produksi |

### 3.2 Penamaan dan struktur
| Elemen | Gaya | Contoh |
|--------|------|--------|
| Komponen | `PascalCase`, satu komponen utama per file | `ProductCard.tsx` |
| Hook | `useCamelCase` | `useCart.ts` |
| Fungsi, variabel | `camelCase` | `formatRupiah` |
| Folder fitur, route | `kebab-case` | `features/admin/command-palette` |
| Tipe | `PascalCase`, tanpa awalan `I` | `OrderSummary` |

- Ikuti struktur `module-map.md` bagian 3.1: halaman di `app/` tipis, logika di `features/`, UI di `components/ui`. **WAJIB**
- Fitur tidak saling impor; berbagi lewat `lib/` atau `components/ui`. **WAJIB** (`import/no-restricted-paths`)
- Logika sebelum routing (mis. pengalihan) di `proxy.ts` (Next 16), bukan `middleware.ts`. **WAJIB**
- Server Component sebagai bawaan; `"use client"` hanya untuk bagian interaktif. **WAJIB** (Q-06)

### 3.3 Data dan state
- Semua panggilan API lewat klien bertipe di `lib/api` hasil generate OpenAPI; tidak ada `fetch` manual ke API. **WAJIB**
- Tidak ada akses basis data atau rahasia server di kode klien. **WAJIB** (ADR-004)
- State server di Server Component atau lewat pustaka query di klien; state global klien hanya untuk keranjang dan UI.
- Formulir: validasi instan memakai skema yang sama dengan backend (`lib/validation`), backend tetap memvalidasi ulang.

### 3.4 UI, aksesibilitas, kinerja
- Gunakan komponen `components/ui` (Base UI + Tailwind); jangan membuat ulang tombol, input, dialog. **WAJIB**
- Warna, jarak, dan tipografi hanya dari token desain (`ui-ux-design.md` bagian 3); tidak ada warna hex lepas di komponen. **WAJIB**
- Setiap elemen interaktif bisa dipakai dengan keyboard dan punya nama yang bisa dibaca pembaca layar. **WAJIB** (Q-13)
- Gambar lewat `next/image` dengan `width`/`height` atau `sizes`; ikon Lucide diimpor per ikon. **WAJIB**
- Anggaran per halaman toko: JS awal ≤ 170 KB gzip, LCP < 1,2 s pada profil 4G (dicek `gate-lighthouse-bundle`). Jangan memasukkan komponen `components/ui` berbasis Base UI ke tata letak toko tanpa mengukur ulang. **WAJIB** (Q-03, Q-06)
- Teks UI dalam bahasa Indonesia, dari berkas pesan terpusat, mengikuti `ui-ux-design.md` bagian 9.

## 4. API

- REST/JSON di `/api/v1`; nama sumber daya jamak, `kebab-case`: `/admin/shipping/rates`.
- Aksi yang bukan CRUD memakai sub-sumber daya kata kerja: `POST /admin/orders/{id}/payment/confirm`.
- Kolom JSON `snake_case`; uang sebagai bilangan bulat rupiah dengan sufiks `_idr`; waktu ISO 8601 UTC.
- Kode status dan format error sesuai `sad.md` bagian 8.3. **WAJIB**
- Endpoint yang mengubah uang atau stok menerima `Idempotency-Key`. **WAJIB**
- Setiap endpoint terdokumentasi di OpenAPI (anotasi `utoipa`) dengan contoh dan izin yang dibutuhkan. **WAJIB** (Q-11)
- Perubahan yang merusak kontrak hanya di versi API baru.

## 5. Pengujian

| Aturan | Tingkat |
|--------|---------|
| Setiap PR yang mengubah perilaku menyertakan uji | **WAJIB** |
| Setiap perbaikan bug menyertakan uji yang gagal sebelum perbaikan | **WAJIB** |
| Cakupan backend ≥ 90 %, frontend ≥ 75 % (tidak boleh turun dari `main`) | **WAJIB** (Q-21) |
| Modul harga, stok, pembayaran, status pesanan: uji berbasis properti + skor mutasi ≥ 80 % (`cargo-mutants`) | **WAJIB** |
| Nama uji menjelaskan perilaku: `reserve_fails_when_stock_insufficient` | **WAJIB** |
| Pola Arrange–Act–Assert, satu perilaku per uji | SEBAIKNYA |
| Uji tidak bergantung urutan, waktu nyata, atau jaringan luar (pakai `Clock` dan Mailpit) | **WAJIB** |
| Uji integrasi memakai PostgreSQL sungguhan (`sqlx::test`), bukan tiruan | **WAJIB** |
| Uji yang tidak stabil (flaky) diperbaiki atau dihapus dalam 2 hari, tidak dilewati diam-diam | **WAJIB** |
| Kasus uji di `05` dirujuk di nama/komentar uji E2E: `// TC-009` | SEBAIKNYA |

## 6. Keamanan

- Ikuti daftar periksa OWASP ASVS Level 2 (Q-19); item yang relevan dicentang di PR yang menyentuh autentikasi, otorisasi, unggahan, atau pembayaran. **WAJIB**
- Setiap rute admin menyatakan `Permission`; rute tanpa izin eksplisit gagal di uji. **WAJIB**
- Setiap endpoint pembeli yang mengakses data milik seseorang punya uji akses silang (IDOR). **WAJIB** (RISK-005)
- Rahasia tidak pernah di-commit; pemindai rahasia (gitleaks) di CI dan pre-commit. **WAJIB** (RISK-010)
- Dependensi baru wajib disebutkan di deskripsi PR beserta alasan, lisensi, dan tingkat pemeliharaannya. **WAJIB**
- Celah kritis di dependensi ditambal ≤ 72 jam (SO-03).

## 7. Git dan alur kerja

### 7.1 Branch
- `main` selalu siap rilis dan dilindungi: tanpa push langsung, wajib PR, wajib CI hijau, riwayat linear. **WAJIB**
- Nama branch: `<jenis>/<id>-<ringkas>`, mis. `feat/FR-024-tarif-ongkir`, `fix/123-stok-negatif`, `docs/sad-runtime`.

### 7.2 Commit
- **Conventional Commits** — **WAJIB**: `feat(sales): reservasi stok saat checkout`, `fix(inventory): ...`, `docs: ...`, `test: ...`, `refactor: ...`, `chore: ...`, `perf: ...`, `security: ...`.
- Lingkup (`scope`) = nama konteks atau `web`, `deploy`, `ci`.
- Badan commit menjelaskan **mengapa**; rujuk ID (`Refs: FR-024, BR-008`).
- Perubahan merusak ditandai `!` dan `BREAKING CHANGE:`.
- Commit oleh AI agent menyertakan baris atribusi `Co-Authored-By`.

### 7.3 Pull request
- Ukuran: ≤ 400 baris diubah (di luar file hasil generate dan lockfile). **SEBAIKNYA**; lebih dari itu dipecah.
- Satu PR = satu tujuan.
- Templat PR **WAJIB** diisi:
  - Ringkasan dan alasan
  - ID terkait (FR/Q/RISK/TC/ADR)
  - Cara menguji
  - Dampak pada `.docs` (dokumen yang diperbarui, atau "tidak ada")
  - Daftar periksa keamanan (bila relevan)
  - Tangkapan layar ponsel dan desktop (untuk perubahan UI)
- Merge memakai squash; judul PR mengikuti Conventional Commits.

### 7.4 Versi dan rilis
- SemVer; tag `vX.Y.Z`; changelog dihasilkan dari commit.
- Rilis dibuat oleh CI: binary, build web, checksum SHA-256, tanda tangan, laporan uji (`07` bagian 5 dan 6).

## 8. Gerbang CI (CI gates)

Semua **WAJIB** lulus sebelum merge ke `main`:

| Gerbang | Alat | Batas | Rujukan |
|---------|------|-------|---------|
| Format | `cargo fmt --check`, `prettier --check` | 0 perbedaan | Q-22 |
| Lint | `clippy -D warnings` (pedantic), ESLint, `tsc --noEmit` | 0 peringatan | Q-22 |
| Uji unit + integrasi | `cargo nextest`, Vitest | 100 % lulus | Q-01 |
| Cakupan | `cargo-llvm-cov`, Vitest coverage | ≥ 90 % / ≥ 75 %, tidak turun | Q-21 |
| Uji arsitektur | Uji `cargo metadata` + awalan tabel | 0 pelanggaran | `context-map` 5.3 |
| Kontrak API | OpenAPI terbaru = hasil generate; klien TS sinkron | Tidak ada selisih | Q-11 |
| E2E + aksesibilitas | Playwright + axe | 100 % lulus, 0 pelanggaran serius | Q-13 |
| Kinerja ringkas | `gate-lighthouse-bundle` (3 halaman, median 3 pengukuran), `gate-k6` (50 req/detik, 30 detik) | Skor ≥ 95, CLS < 0,05, p95 < 20 ms | Q-02, Q-14 |
| Ukuran bundel | `tools/report-js-size.mjs` pada HTML yang disajikan | JS awal ≤ 170 KB | Q-06 |
| Keamanan | `cargo audit`, `cargo deny`, `pnpm audit`, gitleaks | 0 temuan sedang ke atas | Q-18 |
| Migrasi | Jalankan dari nol + dari rilis sebelumnya | Berhasil | Q-25 |
| Waktu CI | — | < 10 menit | Q-23 |

Sebelum rilis, tambahan: uji beban penuh, OWASP ZAP, uji pasang/perbarui/pulih (`05`).

## 9. Dokumentasi

- Perubahan perilaku → perbarui dokumen terkait di `.docs` dalam PR yang sama (naikkan versi dokumen, isi riwayat perubahan). **WAJIB**
- Keputusan arsitektur baru → ADR di `../04-arsitektur.md` bagian 5 dengan status Diusulkan / Diterima / Diganti. **WAJIB**
- README di setiap crate dan di `frontend/` menjelaskan tujuan dan cara menjalankan uji.
- Panduan operasional (`deploy/README.md`) diperbarui bersama skrip.

## 10. Aturan kerja AI agent

| Aturan | Tingkat |
|--------|---------|
| Membaca dokumen relevan sebelum menulis kode: `module-map.md` untuk lokasi, `context-map.md` untuk kontrak, SRS untuk kebutuhan | **WAJIB** |
| Setiap tugas dimulai dari spec berstatus **Disetujui** (`specs/specification-index.md`); PR menyebut `SPEC-xxx` dan ID kebutuhan (FR/US/TC). Tanpa spec yang disetujui, tidak ada implementasi | **WAJIB** |
| Bila implementasi menuntut perubahan rancangan, spec diperbarui lebih dulu | **WAJIB** |
| Mengikuti seluruh standar di dokumen ini; tidak menonaktifkan lint, uji, atau gerbang CI untuk "membuat hijau" | **WAJIB** |
| Tidak membuat dependensi baru, crate baru, atau pola baru tanpa menyebutkannya dan alasannya di PR | **WAJIB** |
| Tidak pernah diberi atau menulis rahasia (kunci, kata sandi, akses VPS klien) | **WAJIB** |
| Tidak merge sendiri; Neppo menyetujui setiap PR | **WAJIB** |
| PR yang menyentuh keamanan, pembayaran, stok, atau migrasi ditandai label `review:line-by-line` | **WAJIB** |
| Menulis uji sebelum atau bersama implementasi; menjelaskan kasus tepi yang diuji | **WAJIB** |
| Bila dokumen dan permintaan bertentangan, berhenti dan tanyakan, bukan menebak | **WAJIB** |
| Menjaga perubahan kecil dan fokus (bagian 7.3) | SEBAIKNYA |

## 11. Daftar periksa tinjauan kode

Untuk setiap PR, peninjau memeriksa:

- [ ] Tujuan PR sesuai ID kebutuhan yang dirujuk
- [ ] Kode berada di modul yang benar (`module-map.md`) dan tidak melanggar arah dependensi
- [ ] Invarian agregat terjaga; transisi status hanya yang sah
- [ ] Uang memakai `Rupiah`, waktu memakai `Clock`, ID bertipe
- [ ] Transaksi dan kunci baris benar untuk operasi stok/pesanan/pembayaran
- [ ] Error ditangani, tidak ada `unwrap`, pesan pengguna jelas
- [ ] Tidak ada data pribadi atau rahasia di log
- [ ] Izin rute admin dan cek kepemilikan objek ada dan diuji
- [ ] Uji mencakup jalur sukses, gagal, dan kasus tepi
- [ ] UI: responsif di ponsel dan desktop, dapat diakses keyboard, memakai komponen dan token desain
- [ ] Kinerja: tidak ada kueri N+1, indeks tersedia, bundel tidak membengkak
- [ ] Dokumen `.docs` diperbarui bila perilaku berubah

## 12. Definition of Done

Sebuah tugas selesai bila:
1. Kriteria penerimaan di spec (`SPEC-xxx`) dan FR/US terpenuhi dan dibuktikan dengan uji; status spec diperbarui menjadi Selesai.
2. Semua gerbang CI (bagian 8) hijau.
3. Daftar periksa tinjauan (bagian 11) lulus dan PR disetujui Neppo.
4. Dokumen terkait diperbarui.
5. Perubahan bisa dipasang dengan skrip pembaruan tanpa langkah manual tambahan.

## 13. Pengecualian

Pengecualian terhadap aturan **WAJIB** hanya boleh dengan: komentar alasan di kode (`// standar-pengecualian: <alasan>`), penyebutan di deskripsi PR, dan persetujuan Neppo. Pengecualian yang berulang menjadi sinyal untuk merevisi standar ini.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Versi teknologi acuan Desember 2026 (Rust 1.100, SQLx 0.9, Tokio LTS, Next 16, Node 26, Tailwind 4, PostgreSQL 18) dan konfigurasi lint workspace | Neppo, Claude |
| 0.3 | 2026-12-20 | Isolasi kegagalan ala Erlang/OTP (ADR-014) | Neppo, Claude |
| 0.4 | 2026-12-20 | Alur spec-driven: implementasi hanya dari spec yang disetujui | Neppo, Claude |
| 0.5 | 2026-12-25 | SPEC-013: anggaran JavaScript 170 KB, gerbang kinerja aktif | Claude |
