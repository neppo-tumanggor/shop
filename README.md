# Platform Toko Online

Platform toko online (backend Rust, frontend Next.js) yang dikembangkan dengan alur **spec-driven**.
Dokumen proyek ada di [`.docs/`](.docs/README.md); templatnya di [`.docs-master/`](.docs-master/README.md).

## Struktur

```
backend/    Workspace Rust (crate per konteks, migrasi, uji arsitektur)
frontend/   Next.js 16 (App Router, TypeScript ketat)
deploy/     Skrip pasang, perbarui, backup
tools/      Skrip pemeriksaan lokal dan pendukung CI
.github/    Workflow CI, templat PR, Dependabot
.docs/      Dokumen proyek (ISO + docs-dev + spec)
```

## Prasyarat

| Alat | Versi | Catatan |
|------|-------|---------|
| Rust | 1.100.0 | Dikunci di `backend/rust-toolchain.toml`; pasang lewat [rustup](https://rustup.rs) |
| Node.js | 26 | Dikunci di `frontend/.nvmrc` |
| pnpm | 12.30.1 | Dikunci di `frontend/package.json` (`packageManager`); aktifkan dengan `corepack enable` |
| PostgreSQL | 18 | Dipakai uji backend (SPEC-004): atur `DATABASE_URL`, mis. `postgres://shop:shop@localhost:5432/shop_test`; pengguna harus boleh membuat database (`#[sqlx::test]`) |
| sqlx-cli | 0.9.1 | Untuk migrasi dan data `.sqlx/`: `cargo install sqlx-cli --version 0.9.1 --locked --no-default-features --features rustls,postgres,sqlx-toml`; setelah mengubah kueri jalankan `cargo sqlx prepare --workspace -- --workspace --all-targets` di `backend/` |
| cargo-nextest, cargo-deny | terbaru | `cargo install --locked cargo-nextest cargo-deny` |
| gitleaks, lefthook | terbaru | Untuk hook lokal; lefthook juga tersedia lewat `pnpm --dir frontend exec lefthook` |
| Python | 3.11+ | Hanya untuk `tools/check_workspace_deps.py` |

## Konfigurasi akses admin (SPEC-006)

API menolak start tanpa dua variabel lingkungan berikut (nilainya tidak pernah dicetak di log atau pesan error):

| Variabel | Isi |
|----------|-----|
| `APP_SECRET_KEY` | Kunci 32 byte dalam base64 untuk mengenkripsi rahasia di basis data (ADR-015). Buat: `openssl rand -base64 32`. Menggantinya membuat rahasia 2FA lama tak terbaca |
| `PUBLIC_ORIGIN` | Origin publik toko, mis. `https://toko.example` (tanpa path); dipakai untuk pemeriksaan `Origin` terhadap CSRF |
| `REVALIDATE_SECRET` | Rahasia bersama worker dan server Next.js (minimal 32 karakter, mis. `openssl rand -hex 24`) agar perubahan produk, kategori, dan stok tampil di toko dalam hitungan detik (SPEC-013). Worker dan Next.js menolak start tanpanya |
| `WEB_INTERNAL_URL` | Opsional, untuk worker: alamat server Next.js, bawaan `http://127.0.0.1:3000` (harus loopback `http`) |

Gambar produk disimpan di folder `FILE_STORE_ROOT` (opsional, bawaan `/var/lib/shop/files`; ADR-017). Folder dibuat dan harus dapat ditulis oleh pengguna layanan API dan worker (izin berkas `0640`); `/api/v1/ready` gagal bila folder tidak dapat ditulis. Sertakan folder ini dalam backup.

Pemilik pertama dibuat dengan `app-cli create-owner --email <email> --name <nama>` (butuh `DATABASE_URL` dan `APP_SECRET_KEY`; kata sandi dibaca dari terminal tanpa gema, atau dari stdin bila bukan terminal, tidak pernah dari argumen).

## Konfigurasi frontend (SPEC-007)

Server Next.js membaca `PUBLIC_ORIGIN` (wajib, sama dengan nilai API), `API_INTERNAL_URL` (bawaan `http://127.0.0.1:8080`, harus loopback), dan `REVALIDATE_SECRET` (wajib, sama dengan nilai worker). Server berhenti saat start bila nilainya tidak sah. Pengembangan, perintah, struktur, dan cara menjalankan E2E (Playwright, gerbang CI `gate-e2e`) ada di [`frontend/README.md`](frontend/README.md).

## Pemeriksaan lokal

Satu perintah menjalankan gerbang yang sama dengan CI (format, lint, uji, uji arsitektur, audit):

```sh
tools/check.sh              # backend lalu frontend
tools/check.sh backend      # hanya backend
tools/check.sh frontend     # hanya frontend
```

### Hook commit (wajib untuk AI agent)

Pasang sekali per klon, lalu hook berjalan otomatis pada setiap commit:

```sh
pnpm --dir frontend install --frozen-lockfile
pnpm --dir frontend exec lefthook install
```

Hook memeriksa format file yang di-stage, rahasia (`gitleaks protect --staged`), dan pesan commit
Conventional Commits (`feat(sales): ...`, `fix: ...`).

## CI dan merge

CI (`.github/workflows/ci.yml`) menjalankan semua gerbang secara paralel dan menerbitkan satu status
wajib, **`ci-ok`**. Aturan `main`: wajib PR, `ci-ok`, satu persetujuan, riwayat linear, hanya squash
merge, tanpa force push. Langkah mengaktifkannya ada di
[`.docs/docs-dev/specs/SPEC-001-workspace-ci/`](.docs/docs-dev/specs/SPEC-001-workspace-ci/design.md)
(Req 8) dan di deskripsi PR SPEC-001.

## Alur spec-driven

1. Setiap fitur dimulai dari spec berstatus **Disetujui** di `.docs/docs-dev/specs/`
   (`requirements.md` → `design.md` → `tasks.md`; indeks di `specification-index.md`).
2. Implementasi mengikuti `tasks.md` dan [`engineering-standards.md`](.docs/docs-dev/engineering-standards.md);
   kotak centang dicentang saat tugas selesai.
3. PR menyebut `SPEC-xxx` dan ID kebutuhan, lalu ditinjau dan disetujui pemilik produk.
4. Perubahan perilaku memperbarui `.docs` dalam PR yang sama.

## Lisensi

Proyek ini dirilis di bawah [Lisensi MIT](LICENSE).
