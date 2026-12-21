# CLAUDE.md — backend (Rust)

Aturan umum ada di `../CLAUDE.md`; standar lengkap di `../.docs/docs-dev/engineering-standards.md` bagian 2. Rujukan struktur: `module-map.md`, kontrak antarkonteks: `context-map.md`.

## Wajib
- Toolchain Rust dikunci di `rust-toolchain.toml`; `edition = "2024"`. Lint dikonfigurasi sekali di `[workspace.lints]`; crate baru memakai `[lints] workspace = true`.
- Tanpa `unwrap`/`expect`/`panic!`/`todo!`/`dbg!` di kode produksi; tanpa `unsafe`. Error dengan `thiserror`; `anyhow` hanya di binary `app-*`.
- `domain/` murni: tanpa I/O, `sqlx`, `axum`. Struktur crate: `domain/`, `application/`, `infrastructure/`; `lib.rs` hanya re-export. Uji arsitektur (`tests/architecture.rs`) menjaga izin dependensi antar-crate dan awalan tabel; ubah bila dependensi crate berubah.
- Dependensi baru dideklarasikan sekali di `[workspace.dependencies]` dan dipakai dengan `workspace = true`.
- Waktu lewat `shared_kernel::Clock`, task latar lewat `supervisor::spawn_supervised` (dilarang oleh `clippy.toml`: `tokio::spawn`, `SystemTime::now`, dsb.).
- Kueri memakai makro SQLx yang diperiksa saat kompilasi; setelah mengubahnya jalankan `cargo sqlx prepare --workspace -- --workspace --all-targets` dan commit `.sqlx/`. Tabel berawalan konteks (`admin_…`), migrasi `YYYYMMDDHHMMSS_<konteks>_<deskripsi>.sql` kompatibel mundur.
- Jangan mencatat kata sandi, token, kode TOTP, atau rahasia di log. Setiap item `pub` punya komentar `///`.
- Perubahan kontrak API memperbarui `openapi.json`.

## Perintah (dari folder ini)
`cargo fmt --all --check` · `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` · `cargo nextest run --workspace` (butuh `DATABASE_URL`) · `cargo test --test architecture --locked` · `cargo deny --workspace check` · cakupan: `cargo llvm-cov nextest --workspace --locked`.
Variabel lingkungan: `DATABASE_URL`; API juga butuh `APP_SECRET_KEY` dan `PUBLIC_ORIGIN`.
