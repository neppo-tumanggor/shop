# CLAUDE.md — Platform Toko Online

Backend Rust (`backend/`), frontend Next.js 16 (`frontend/`), dikembangkan dengan alur **spec-driven**.
Gunakan **bahasa Indonesia** untuk dokumen, komentar, pesan commit (deskripsi), judul dan isi PR, serta balasan.

## Aturan kerja

- Semua pengerjaan spec (kode maupun dokumen) dilakukan **di cloud lewat repositori GitHub ini**, dengan model **Sonnet 5.5**, bukan di laptop.
- Alur per spec:
  1. Tulis dokumen spec (`requirements.md` → `design.md` → `tasks.md`) dalam satu PR.
  2. Neppo menyetujui semua *keputusan terbuka* (bagian itu harus kosong sebelum Disetujui).
  3. Spec ditandai **Disetujui** (PR sendiri; perbarui `specification-index.md`).
  4. Kode diimplementasikan di PR terpisah, mengikuti `tasks.md`; centang tugas saat selesai.
  5. Neppo merge setelah CI hijau (`ci-ok`). Jangan merge sendiri.
- Jangan mengerjakan kode spec yang belum Disetujui. Satu PR = satu tujuan, usahakan ≤ 400 baris diubah.
- Perubahan perilaku memperbarui `.docs` dalam PR yang sama. PR mengikuti `.github/pull_request_template.md` dan menyebut `SPEC-xxx` serta ID kebutuhan.
- Pesan commit dan judul PR memakai Conventional Commits (`feat(sales): ...`, `fix: ...`); hook memeriksanya.
- Jangan pernah meng-commit rahasia (`.env*`, `shop.env`); gitleaks berjalan di hook.

## Penomoran spec

Per tahap: 001–009 tahap 1, 010–019 tahap 2, 020–029 tahap 3, 030–039 tahap 4, 040–049 tahap 5, 050+ rilis 1.x.
Nomor 008–009 dicadangkan. Folder: `.docs/docs-dev/specs/SPEC-<nomor>-<slug>/`; indeks induk: `.docs/docs-dev/specs/specification-index.md`.
Status spec: Belum ditulis → Draf → Ditinjau → Disetujui → Dikerjakan → Selesai (juga Ditunda, Diganti).

## Lokasi dokumen (`.docs/`)

- `01-visi-bisnis.md` … `07-rencana-proyek-rilis.md`: dokumen ISO (visi, SRS, target kualitas, arsitektur, rencana uji, risiko, rencana rilis); `00-matriks-kesesuaian-iso.md`.
- `docs-dev/`: `prd.md`, `ui-ux-design.md`, `domain-map.md`, `context-map.md`, `module-map.md`, `sad.md`, `engineering-standards.md` (baca sebelum menulis kode), dan `specs/`.
- `.docs-master/`: templat dokumen; jangan diubah kecuali diminta.

## Perintah (jalankan dari root repo)

Gerbang lengkap seperti CI: `tools/check.sh` (atau `tools/check.sh backend` / `tools/check.sh frontend`).

Backend (`cd backend`; toolchain dikunci di `rust-toolchain.toml`):
- Format: `cargo fmt --all --check`
- Lint: `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`
- Uji: `cargo nextest run --workspace` (butuh `DATABASE_URL`)
- Uji arsitektur: `cargo test --test architecture --locked`
- Dependensi `workspace = true`: `python3 ../tools/check_workspace_deps.py .`
- Audit: `cargo deny --workspace check`
- Cakupan (CI): `cargo llvm-cov nextest --workspace --locked`; baseline di `tools/coverage-baseline/`, gerbang `tools/coverage-gate.sh` (tidak boleh turun).
- Setelah mengubah kueri SQLx: `cargo sqlx prepare --workspace -- --workspace --all-targets` dan commit `.sqlx/`.

Frontend (`cd frontend`; pnpm 12.30.1, Node 26):
- `pnpm install --frozen-lockfile`, `pnpm dev`, `pnpm build`
- `pnpm format:check`, `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm test:coverage`

Pasang hook sekali per klon (wajib sebelum commit): `pnpm --dir frontend install --frozen-lockfile && pnpm --dir frontend exec lefthook install`.

## Variabel lingkungan wajib

| Variabel | Keterangan |
|----------|------------|
| `DATABASE_URL` | PostgreSQL 18 untuk uji dan worker, mis. `postgres://shop:shop@localhost:5432/shop_test`; pengguna harus boleh membuat database (`#[sqlx::test]`) |
| `APP_SECRET_KEY` | Kunci 32 byte base64 (`openssl rand -base64 32`), ADR-015; API menolak start tanpanya |
| `PUBLIC_ORIGIN` | Origin publik toko tanpa path, mis. `https://toko.example`; untuk pemeriksaan CSRF |

Nilai rahasia tidak boleh dicetak ke log, pesan error, atau commit. Pemilik pertama: `app-cli create-owner --email <email> --name <nama>`.

## Struktur

`backend/` (workspace Rust, crate per konteks, `migrations/`, `tests/architecture.rs`), `frontend/`, `deploy/`, `tools/`, `.github/` (CI `ci.yml`, status wajib `ci-ok`), `.docs/`.
`main` dilindungi: wajib PR, `ci-ok`, satu persetujuan, squash merge, tanpa force push.
