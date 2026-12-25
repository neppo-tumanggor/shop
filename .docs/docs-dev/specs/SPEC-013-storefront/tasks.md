# Implementation Plan — SPEC-013 Etalase Toko

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-25 | Neppo | Disetujui |

> `- [ ]` belum, `- [x]` selesai. `*` setelah kotak = sub-tugas opsional (tidak menahan induk). Tugas dalam satu **wave** tidak saling bergantung; wave dikerjakan berurutan. Rujukan `3.2` = Requirement 3, kriteria 2. Jangan mulai sebelum spec **Disetujui** (semua keputusan terbuka di `design.md` terjawab). Setiap PR berbasis `main`: Wave 1 (backend) satu PR, Wave 2–4 (frontend dan worker) satu PR, Wave 5 (gerbang kinerja) satu PR; PR berikutnya dibuka setelah yang sebelumnya masuk `main`.

## Wave 1 — Backend: pencarian dan filter harga

- [x] 1. Migrasi `<stempel>_catalog_add_search_columns.sql` (kolom turunan `name_search`), lolos `gate-migrations`
  - _Requirements: 5.3_
- [x] 2. Domain murni
  - [x] 2.1 `domain/search.rs`: `SearchQuery`, `PriceRange`, `prefix_pattern`, `relevance`; `SortKey::Relevance` dan nilai kursornya
    - _Requirements: 4.2, 5.2, 5.4_
  - [x] 2.2 Uji PBT P3, P4 (TC-162)
    - _Requirements: 5.2, 5.4_
- [x] 3. Repositori dan use case
  - [x] 3.1 Filter harga di `public_list`; `search`, `suggest`, `sitemap` di `search_repo.rs` dengan `.persistent(false)`; `cargo sqlx prepare`
    - _Requirements: 4.1, 4.3, 5.1, 5.3, 5.4, 6.1, 11.5_
  - [x] 3.2 Uji PBT dengan PostgreSQL P1, P2 (TC-163, TC-164)
    - _Requirements: 4.1, 4.3, 5.1, 5.3, 5.4_
- [x] 4. Rute `catalog_search.rs` dan parameter baru `GET /products`; OpenAPI dengan contoh; regenerasi `backend/openapi.json` dan klien TypeScript; uji bentuk, 422, dan log (TC-165, TC-166, TC-168)
  - _Requirements: 4.2, 5.1, 5.2, 5.7, 6.1, 11.5, 12.3_
- [x] 5. `tools/perf/seed.sql` (10.000 produk) dan pengukuran kueri terburuk (TC-167); `EXPLAIN ANALYZE` dilampirkan di PR
  - _Requirements: 14.5_

## Wave 2 — Fondasi frontend (paralel)

- [x] 6. Fungsi murni `features/catalog`
  - [x] 6.1 `list-params.ts` dan `listRevalidate` dengan uji P5, P8 (TC-169)
    - _Requirements: 3.2, 3.4, 3.6, 10.1, 11.3_
  - [x] 6.2 `variant-selection.ts`, `stock-label.ts` dengan uji P6 (TC-170)
    - _Requirements: 7.4, 8.1, 8.3, 8.4_
  - [x] 6.3 `structured-data.ts` dengan uji P7 (TC-171)
    - _Requirements: 11.2, 12.2_
- [x] 7. `data.ts`: pemanggil API bertag `catalog`, 404 menjadi `null`, kursor ditolak, kegagalan lain melempar
  - _Requirements: 2.2, 3.5, 10.1, 10.5_
- [x] 8. `next.config.ts`: gambar, `rewrites` media di semua lingkungan, batas cache memori, `staleTimes`, header keamanan toko
  - _Requirements: 9.1, 9.3, 9.4, 10.6, 12.1_
- [x] 9. Penyegaran cache
  - [x] 9.1 `app/internal/revalidate/route.ts` dan `REVALIDATE_SECRET` di `lib/env.ts` dengan uji P9
    - _Requirements: 10.3_
  - [x] 9.2 `CacheRefresher` di `app-worker` beserta konfigurasinya; uji setiap jawaban pada tabel C8 (TC-173)
    - _Requirements: 10.2, 10.4_

## Wave 3 — Komponen dan halaman

- [x] 10. Shell: `STORE_NAV` dengan `available`, menu kategori laptop, laci tablet, kolom pencarian di header
  - _Requirements: 1.4, 1.5_
- [x] 11. Listing: `product-card`, `product-grid`, `filter-form`, `listing`, `breadcrumb`, keadaan kosong
  - _Requirements: 2.3, 2.4, 2.5, 2.6, 3.1, 3.3, 3.5, 3.7, 9.2_
- [x] 12. Detail: `gallery`, `variant-picker`, `product-view`, bilah lengket, `lib/store/selected-variant.tsx`
  - _Requirements: 7.1, 7.2, 7.4, 7.5, 7.6, 8, 9.2_
- [x] 13. `search-box.tsx`: formulir GET dan combobox saran
  - _Requirements: 5.5, 6.2, 6.3, 6.4_
- [x] 14. Uji komponen dan axe untuk tugas 10–13 (TC-172)
  - _Requirements: 1, 2, 6, 7, 8, 13.3_
- [x] 15. Halaman `/`, `/kategori`, `/c/[slug]`, `/p/[slug]`, `/cari`, serta `error`, `not-found`; `pnpm build` tanpa API (tanpa `loading.tsx`: streaming menaruh isi di balik skrip sehingga tanpa JavaScript halaman kosong, bertentangan dengan R3.3 dan R8.6)
  - _Requirements: 1.1, 1.2, 1.3, 2.1, 2.2, 5.5, 5.6, 7.3, 10.5, 10.7, 13.3_
- [x] 16. Metadata, Open Graph, `sitemap.ts`, `robots.ts`
  - _Requirements: 11.1, 11.3, 11.4_

## Wave 4 — E2E

- [x] 17. Penyiapan data lewat API admin di `e2e/`; `gate-e2e` menjalankan `app-worker` dengan `REVALIDATE_SECRET`
  - _Requirements: 10.2_
- [x] 18. TC-001, TC-002, tanpa JavaScript (TC-177), 6 lebar layar, axe, dan papan ketik (TC-178)
  - _Requirements: 2, 3, 5, 7, 8, 13_
- [x] 19. Kesegaran (TC-174), ketahanan (TC-175), gambar (TC-176), header keamanan (TC-179). Catatan TC-175: E2E memeriksa 404 untuk slug acak dan penolakan rute internal; perilaku saat API mati (melempar, tidak menyimpan galat) diuji di `data.test.ts` (dan layout tetap tampil, `store-pages.test.tsx`) karena `gate-e2e` tidak mematikan API di tengah rangkaian
  - _Requirements: 9, 10, 12_

## Wave 5 — Gerbang kinerja dan penutupan

- [x] 20. `gate-lighthouse-bundle`: `lighthouse.mjs`, `seed-images.spec.ts`, `report-js-size.mjs` (diukur dari HTML yang disajikan; laci kategori memakai `<dialog>` bawaan karena Base UI menambah ± 25 KB gzip); masuk `ci-ok` (TC-180)
  - _Requirements: 14.1, 14.2, 14.3_
- [x] 21. `gate-k6`: `k6-catalog.js`, API build rilis, versi k6 dikunci dengan checksum; masuk `ci-ok` (TC-181); tinjau ulang konstanta batas beban SPEC-005
  - _Requirements: 14.4_
- [x] 22. Cakupan, baseline, dan `cargo-mutants` untuk `domain/search.rs` (TC-182); catat RAM Next.js saat mengoptimalkan gambar di PR (anggaran SAD 7.2: 150–250 MB). Hasil: `cargo mutants` pada `domain/search.rs`: 50 mutan, 48 tertangkap, 2 tidak layak, 0 lolos (100 %); RAM Next.js tidak diukur di sandbox pengembangan, `gate-lighthouse-bundle` melaporkan ukuran halaman, dan batas `cacheMaxMemorySize` 32 MB sudah dipasang
  - _Requirements: 14.6_
- [x] 23. Selaraskan dokumen: `../../../03-target-kualitas.md` (Q-03 cara ukur, Q-06 batas baru), `../../ui-ux-design.md` 10, `../../engineering-standards.md` 3 (anggaran JavaScript), `../../module-map.md` (alamat `/cari` dan `/kategori`, rute `/search`, `/sitemap`), `../../context-map.md` 4 (konsumen Cache_Refresher), `../../sad.md` 8.8; README (`REVALIDATE_SECRET`, `WEB_INTERNAL_URL`); catatan indeks untuk SPEC-014, SPEC-020, SPEC-022, SPEC-023, SPEC-030, SPEC-033, SPEC-040; buktikan semua kriteria dan perbarui status spec
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-25 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-25 | Disetujui Neppo | Neppo |
| 0.3 | 2026-12-25 | Seluruh tugas selesai; status Selesai | Claude |
