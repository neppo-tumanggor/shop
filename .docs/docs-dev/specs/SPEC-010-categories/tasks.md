# Implementation Plan — SPEC-010 Kategori

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-21 | Neppo | Disetujui |

> `- [ ]` belum, `- [x]` selesai. `*` setelah kotak = sub-tugas opsional (tidak menahan induk). Tugas dalam satu **wave** tidak saling bergantung dan boleh paralel; wave dikerjakan berurutan. Rujukan `3.2` = Requirement 3, kriteria 2. Jangan mulai sebelum spec **Disetujui**; SPEC-002, SPEC-004, SPEC-005, dan SPEC-006 sudah selesai.

## Wave 1 — Kerangka crate dan migrasi

- [ ] 1. Siapkan crate `domain-catalog`
  - [ ] 1.1 Tambahkan dependensi ke `Cargo.toml` (`shared-kernel`, `outbox`, `sqlx`, `tokio`, `thiserror`, `serde`, `unicode-normalization`; dev: `proptest`) dari `[workspace.dependencies]`; versi terbaru dikonfirmasi saat implementasi
    - _Requirements: 1.1_
  - [ ] 1.2 Buat struktur `domain/`, `application/`, `infrastructure/`, `error.rs`; `lib.rs` hanya me-re-export
    - _Requirements: 1.1, 1.2_
  - [ ] 1.3 Pastikan uji arsitektur memuat `domain-catalog` → `catalog_` dan izin dependensinya (sudah ada di peta; perbarui bila perlu)
    - _Requirements: 1.1, 12.5_

- [ ] 2. Migrasi `<stempel>_catalog_create_categories.sql`: tabel, batasan, indeks unik, indeks induk, fungsi dan pemicu kedalaman; lolos `gate-migrations` (TC-120)
  - _Requirements: 11.1, 11.2_

## Wave 2 — Domain murni (paralel)

- [ ] 3. Slug: `slugify`, `validate_slug`, `unique_slug`; uji PBT P1, P2 (TC-112)
  - _Requirements: 3_

- [ ] 4. Model dan validasi: `Category`, `NewCategory`, `CategoryPatch`, `normalize_name`, `normalize_description`
  - _Requirements: 2.1, 2.2, 2.3, 2.6_

- [ ] 5. Pohon dan rencana
  - [ ] 5.1 `CategoryTree`, `siblings`, `check_parent`, pemadatan; `plan_create`, `plan_update`, `plan_delete`
    - _Requirements: 2.4, 2.5, 4, 5.1, 5.5, 7.2, 7.4_
  - [ ] 5.2 `plan_reorder`; `public_tree`, `public_by_slug`
    - _Requirements: 5.2, 5.3, 5.4, 6, 9_
  - [ ] 5.3 `RefModel` dan uji PBT P3 sampai P8 (TC-113, TC-114, TC-115)
    - _Requirements: 2, 4, 5, 6, 9.6, 10.5_

- [ ] 6. Event: `KategoriDiubah`, `changes`, payload `reordered`; uji P8 sisi payload
  - _Requirements: 10.1, 10.2, 10.3, 10.5_

## Wave 3 — Infrastruktur dan use case

- [ ] 7. Repositori SQLx: `lock`, `load_all`, `apply`, pemetaan pelanggaran batasan (`23505`, `23503`, `P0001`) ke `CatalogError`
  - _Requirements: 7.3, 11.3, 11.4, 11.5_

- [ ] 8. `Categories`: `list`, `get`, `create`, `update`, `reorder`, `delete`, `public_tree`, `public_by_slug`, semuanya dalam satu transaksi dengan kunci penasihat dan `write_event` (TC-116, TC-117, TC-118, TC-123)
  - _Requirements: 2, 4, 5, 6, 7, 10, 11.5_

- [ ] 9. Uji konkurensi: pembuatan serentak slug sama, pemindahan serentak yang melanggar kedalaman, tanpa 500 (TC-119); uji pelanggaran langsung ke tabel (TC-120)
  - _Requirements: 11.1, 11.2, 11.3, 11.4_

## Wave 4 — HTTP

- [ ] 10. Kesalahan dan katalog pesan
  - [ ] 10.1 `CatalogError` → `DomainError` (kind dan kode) dan lima kode `CATEGORY_*` di `errors/catalog.rs`
    - _Requirements: 2.4, 2.5, 3.3, 4, 7_
  - [ ] 10.2 `AppState.catalog` dan perakitan di `main.rs` serta uji
    - _Requirements: 8_

- [ ] 11. Rute admin `routes/admin_categories.rs` dengan `admin_route` (`GET`, `GET {id}`, `POST`, `PATCH`, `PUT order`, `DELETE`), pola `null` vs tidak ada pada PATCH, `Location` pada 201 (TC-116, TC-122)
  - _Requirements: 8_

- [ ] 12. Rute publik `routes/catalog_public.rs`: `GET /categories` dan `GET /categories/{slug}` (404 seragam, slug tak sah 404) (TC-121)
  - _Requirements: 9_

- [ ] 13. Regenerasi `backend/openapi.json` dan klien TypeScript (`pnpm generate:api`); pastikan Doc_Lint dan `gate-openapi` hijau (TC-124)
  - _Requirements: 8.6, 12.3_

## Wave 5 — Pengujian terpadu dan penutupan

- [ ] 14. Uji integrasi API: otorisasi per peran untuk semua rute (sapuan TC-085 mencakup rute baru), CSRF, kesalahan kolom, pemetaan error P11 (TC-122)
  - _Requirements: 8.2, 8.4, 8.5, 12.4_

- [ ] 15. Dokumentasi `///` lengkap termasuk `# Errors`; contoh menambah agregat baru di komentar modul `domain-catalog` (pola yang dipakai SPEC-011)
  - _Requirements: 1.4_

- [ ] 16. Ukur kualitas: cakupan ≥ 90 %, skor mutasi `domain/` ≥ 80 % dengan `cargo-mutants` (TC-125)
  - _Requirements: 12.2_
  - [ ]* 16.1 Jalankan `cargo-mutants` lokal sebelum PR

- [ ] 17. Selaraskan dokumen: `../../context-map.md` 4 (event `KategoriDiubah`); `../../module-map.md` 2.2 (modul dan tabel `catalog_categories`, rute); catatan untuk SPEC-011 di indeks (kunci asing `category_id ON DELETE RESTRICT`, uji hapus dengan produk) dan untuk SPEC-013 (`revalidate` 60 detik untuk `/categories`); buktikan semua kriteria penerimaan, perbarui status spec, penuhi Definition of Done (`../../engineering-standards.md` 12)
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-21 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-21 | Disetujui Neppo | Neppo |
