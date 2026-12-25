# CLAUDE.md — Platform Toko Online

Backend Rust (`backend/`), frontend Next.js 16 (`frontend/`), dikembangkan dengan alur **spec-driven**.
Gunakan **bahasa Indonesia** untuk dokumen, komentar, pesan commit (deskripsi), judul dan isi PR, serta balasan.

## Aturan kerja

- Semua pengerjaan spec (kode maupun dokumen) dilakukan **di cloud lewat repositori GitHub ini**, bukan di laptop. Model: **Opus** untuk dokumen spec, **Sonnet 5.5** untuk kode.
- Alur per spec:
  1. Tulis dokumen spec (`requirements.md` → `design.md` → `tasks.md`) dalam satu PR.
  2. Neppo menyetujui semua *keputusan terbuka* (bagian itu harus kosong sebelum Disetujui).
  3. Spec ditandai **Disetujui** (PR sendiri; perbarui `specification-index.md`).
  4. Kode diimplementasikan di PR terpisah, mengikuti `tasks.md`; centang tugas saat selesai.
  5. Claude merge PR (squash) otomatis setelah CI hijau (`ci-ok`), tanpa menunggu Neppo (permintaan Neppo, 2026-12-25). Keputusan terbuka pada spec tetap diajukan ke Neppo.
- Jangan mengerjakan kode spec yang belum Disetujui. Satu PR = satu tujuan, usahakan ≤ 400 baris diubah.
- Perubahan perilaku memperbarui `.docs` dalam PR yang sama. PR mengikuti `.github/pull_request_template.md` dan menyebut `SPEC-xxx` serta ID kebutuhan.
- Pesan commit dan judul PR memakai Conventional Commits (`feat(sales): ...`, `fix: ...`); hook memeriksanya.
- Jangan pernah meng-commit rahasia (`.env*`, `shop.env`); gitleaks berjalan di hook.

## Penomoran spec

Per tahap: 001–009 tahap 1, 010–019 tahap 2, 020–029 tahap 3, 030–039 tahap 4, 040–049 tahap 5, 050+ rilis 1.x.
Nomor 008–009 dicadangkan. Folder: `.docs/docs-dev/specs/SPEC-<nomor>-<slug>/`; indeks induk: `.docs/docs-dev/specs/specification-index.md`.
Status spec: Belum ditulis → Draf → Ditinjau → Disetujui → Dikerjakan → Selesai (juga Ditunda, Diganti).

## Pola spec: Kiro

Spec mengikuti pola **Kiro**: tiga berkas per folder spec, dikerjakan berurutan.
- `requirements.md`: pengantar, glosarium, lalu Requirement dengan *User Story* dan *Acceptance Criteria* berpola **EARS** (`WHEN … THE <sistem> SHALL …`, `IF … THEN …`, `WHILE …`, `WHERE …`; kata kunci Inggris, isi Indonesia; tiap kriteria bisa diuji).
- `design.md`: Overview, Architecture, Components and Interfaces, Data Models, Correctness Properties (proptest), Error Handling, Testing Strategy, Keputusan terbuka.
- `tasks.md`: rencana implementasi per *wave* dengan kotak centang `- [ ]`/`- [x]`, sub-tugas, `*` untuk opsional, dan rujukan `_Requirements: 1.1_`. Tugas dalam satu wave boleh paralel; wave berurutan.
Format lengkap ada di `specification-index.md` bagian 4. Contoh acuan: `SPEC-006-admin-access/`. Bantuan: skill `spec-kiro`, agen `penulis-spec`, perintah `/spec-baru` dan `/spec-status`.

## Struktur Claude Code di repo ini

- `CLAUDE.md` (root) aturan umum; `backend/CLAUDE.md` dan `frontend/CLAUDE.md` aturan khusus bagian itu.
- `.claude/settings.json` izin bersama (di-commit); `.claude/settings.local.json` pribadi (di-gitignore).
- `.claude/commands/` perintah slash; `.claude/agents/` subagen (`peninjau-kode`, `penulis-spec`, `penguji`); `.claude/skills/` skill (`spec-kiro`, `pr-siap`).
- Standar rinci ada di `.docs/docs-dev/engineering-standards.md` (bagian 10 = aturan AI agent); jangan menggandakannya di sini.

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
| `REVALIDATE_SECRET` | Rahasia ≥ 32 karakter yang dibagi worker dan server Next.js (`openssl rand -hex 24`); pengosongan cache toko (SPEC-013). Opsional di worker: `WEB_INTERNAL_URL` (bawaan `http://127.0.0.1:3000`) |
| `FILE_STORE_ROOT` | Opsional: folder berkas unggahan (gambar produk), bawaan `/var/lib/shop/files`; harus dapat ditulis (`/api/v1/ready` memeriksanya) dan ikut backup (ADR-017) |

Nilai rahasia tidak boleh dicetak ke log, pesan error, atau commit. Pemilik pertama: `app-cli create-owner --email <email> --name <nama>`.

## Struktur

`backend/` (workspace Rust, crate per konteks, `migrations/`, `tests/architecture.rs`), `frontend/`, `deploy/`, `tools/`, `.github/` (CI `ci.yml`, status wajib `ci-ok`), `.docs/`.
`main` dilindungi: wajib PR, `ci-ok`, satu persetujuan, squash merge, tanpa force push.
