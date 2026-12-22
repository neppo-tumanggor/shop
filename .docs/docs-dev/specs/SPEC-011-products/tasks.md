# Implementation Plan — SPEC-011 Produk, Varian, dan Gambar

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-21 | Neppo | Disetujui |

> `- [ ]` belum, `- [x]` selesai. `*` setelah kotak = sub-tugas opsional (tidak menahan induk). Tugas dalam satu **wave** tidak saling bergantung dan boleh paralel; wave dikerjakan berurutan. Rujukan `3.2` = Requirement 3, kriteria 2. Jangan mulai sebelum spec **Disetujui** (semua keputusan terbuka di `design.md` terjawab); SPEC-010 sudah selesai. Spec ini besar: kerjakan satu PR per wave (atau per kelompok tugas) agar tiap PR ≤ 400 baris, dengan kode `SPEC-011` dan nomor tugas di judul.

## Wave 1 — Fondasi: `file-store`, kerangka, dan migrasi

- [x] 1. Crate `file-store` (ADR-017)
  - [x] 1.1 Buat crate (`Cargo.toml` dari `[workspace.dependencies]`, bergantung hanya pada `shared-kernel`), trait `FileStore`, `FileKey` (validasi jalur aman), `FileStoreError`
    - _Requirements: 1.2_
  - [x] 1.2 `LocalFileStore` (tulis atomik tmp + rename, izin `0640`, tanpa mengikuti tautan simbolik) dan `MemoryFileStore`; uji P15 (TC-132)
    - _Requirements: 1.2, 6.6_
  - [x] 1.3 Daftarkan crate di uji arsitektur (hanya `shared-kernel`) dan tambahkan ADR-017 ke `../../../04-arsitektur.md`
    - _Requirements: 1.1, 1.2, 15.6_

- [x] 2. Kerangka `domain-catalog` untuk produk
  - [x] 2.1 Tambahkan dependensi (`file-store`, `image` dengan fitur terbatas `jpeg`/`png`/`webp`, `kamadak-exif`, `bytes`, `base64`; dev: `proptest`) dari `[workspace.dependencies]`; versi dikonfirmasi saat implementasi dan lolos `cargo deny`
    - Catatan: wave 1 hanya mendeklarasikan `image` dan `kamadak-exif` di `[workspace.dependencies]`; tiap crate memakainya (`workspace = true`) pada wave yang pertama memakainya, karena `unused_crate_dependencies` melarang dependensi menganggur.
    - _Requirements: 1.1_
  - [x] 2.2 Buat berkas `domain/{product,variant,product_slug,image,product_plan,listing}.rs`, `application/{products,images}.rs`, `infrastructure/{product_repo,image_repo}.rs`; perbarui re-export dan izin dependensi di uji arsitektur
    - _Requirements: 1.1, 1.3, 15.6_

- [x] 3. Migrasi `<stempel>_catalog_create_products.sql`: tiga tabel, batasan, indeks unik dan parsial, kunci asing `category_id ON DELETE RESTRICT`; lolos `gate-migrations`; perluas TC-118 (hapus kategori yang punya produk → 409 `CATEGORY_NOT_EMPTY`) (TC-140)
  - _Requirements: 14.1, 14.2, 14.3, 14.4, 14.5_

## Wave 2 — Domain murni (paralel)

- [x] 4. Produk dan slug
  - [x] 4.1 `normalize_product_name`, `normalize_product_description`, `Product`, `NewProduct`, `ProductPatch`; slug produk memakai `slugify`/`unique_slug` (default `produk`)
    - _Requirements: 2, 3_
  - [x] 4.2 Uji PBT P1 untuk slug (TC-126)
    - _Requirements: 3_

- [x] 5. Varian
  - [x] 5.1 `Options` kanonik, `variant_label`, `normalize_sku`, `generate_sku`, `validate_variants` (mengumpulkan semua kesalahan dengan jalur `variants[i].…`), `price_range`
    - _Requirements: 4, 5_
  - [x] 5.2 Uji PBT P1 (SKU), P2, P3 (TC-126, TC-127)
    - _Requirements: 4, 5_

- [x] 6. Gambar murni
  - [x] 6.1 `inspect_image` (tipe dari byte, dimensi dari header, batas 4.000 px / 12 MP) dan `process_image` (decode dengan `Limits`, orientasi EXIF, kecilkan ≤ 2.000 px, sandi ulang JPEG q85 / PNG)
    - Catatan: orientasi EXIF dibaca lewat `ImageDecoder::orientation` milik crate `image`, jadi `kamadak-exif` tidak dipakai dan dicabut dari `[workspace.dependencies]`.
    - _Requirements: 6.1, 6.2, 6.3, 6.4, 6.5_
  - [x] 6.2 Aturan lampiran: urutan, batas 10, ganda, `alt`; uji P9, P10, P11 dan korpus berkas nakal sebagai fixture kecil di repo (TC-130, TC-131 sisi unit)
    - _Requirements: 6, 7.1, 7.2, 7.3, 7.4, 15.2_

- [x] 7. Rencana agregat
  - [x] 7.1 `plan_create_product`, `plan_update_product` (semantik daftar lengkap, `id` varian asing, tanpa perubahan = rencana kosong), `plan_delete_product`
    - _Requirements: 2, 3, 4, 5, 9, 10_
  - [x] 7.2 `RefCatalog` dan uji PBT P4, P5, P6 (TC-127, TC-128)
    - _Requirements: 2, 4, 9, 10, 13_

- [x] 8. Event dan daftar publik
  - [x] 8.1 `ProdukDiubah` (payload, diff varian dan gambar), uji P6 sisi payload
    - Catatan: berkas bernama `domain/product_events.rs` (bukan menambah `events.rs`) agar `events.rs` tetap kecil.
    - _Requirements: 13_
  - [x] 8.2 `is_visible`, kartu dan detail publik, `Cursor` (`encode_cursor`/`decode_cursor`), uji P7, P8 (TC-129)
    - _Requirements: 12_

## Wave 3 — Infrastruktur dan use case

- [x] 9. Repositori SQLx produk: kunci penasihat, muat agregat (produk + varian + gambar), kumpulan slug/SKU terpakai, `apply` (upsert produk, sinkron varian, sinkron lampiran gambar), kueri daftar admin dan publik dengan kursor keyset, pemetaan pelanggaran (`23505`, `23503`) ke `CatalogError`; jalankan `cargo sqlx prepare`
  - _Requirements: 9.6, 9.7, 11.1, 12.1, 14_

- [x] 10. `Products`: `list`, `get`, `create`, `update`, `delete`, `public_list`, `public_by_slug`, dalam satu transaksi dengan kunci penasihat dan `write_event`; titik panggil `init_stock` kosong untuk SPEC-012 (TC-133, TC-134, TC-138, TC-142)
  - _Requirements: 2, 3, 4, 5, 9, 10, 12, 13_

- [x] 11. `Images`: `upload` (semafor 1 dengan batas tunggu 10 dtk, `spawn_blocking`, `FileStore.put`, baris Staged_Image), `staged`, `serve`, `gc` (TC-131, TC-135, TC-136, TC-137)
  - _Requirements: 6, 7, 8_

- [x] 12. Uji konkurensi dan pengaman basis data: pembuatan serentak slug/SKU sama, hapus kategori serentak dengan buat produk (TC-139); pelanggaran langsung ke tabel (TC-140)
  - _Requirements: 9.6, 9.7, 14.1, 14.4, 14.6_
  - Catatan: uji ada di `integration/products_it.rs` (TC-133..136, 138, 139, 142); `FILE_STORE_ROOT` sudah dibaca `ApiConfig` agar `AppState` dapat dirakit (sisanya di tugas 13).

## Wave 4 — HTTP dan pekerja

- [x] 13. Kesalahan dan katalog pesan: `CatalogError` baru → `DomainError`, kode `PRODUCT_SLUG_TAKEN`, `SKU_TAKEN`, `IMAGE_INVALID` di `errors/catalog.rs`; `FILE_STORE_ROOT` di konfigurasi dan perakitan `AppState` (`products`, `images`, `FileStore`); `/api/v1/ready` memeriksa folder berkas dapat ditulis
  - _Requirements: 3.3, 4.6, 6.2, 11_
  - Catatan: antrean gambar penuh dijawab 503 `SERVICE_OVERLOADED` (kode SPEC-005 yang ada), bukan `SERVICE_UNAVAILABLE` seperti tertulis di design; selaraskan di tugas 23.

- [x] 14. Rute admin `routes/admin_products.rs` dengan `admin_route` (`GET` daftar, `GET {id}`, `POST`, `PATCH`, `DELETE`), pola `null` vs tidak ada, `Location` pada 201 (TC-133, TC-141)
  - _Requirements: 11.1, 11.2, 11.3, 11.4, 11.5, 11.6_

- [x] 15. Rute unggahan `routes/admin_uploads.rs` (multipart, batas badan sendiri, pembacaan aliran berhenti di 5 MB, `GET` Staged_Image) dan rute `routes/media.rs` (`GET /media/images/{id}`, cache imutabel, `ETag`/304, tanpa cookie)
  - _Requirements: 6.7, 6.8, 6.9, 8, 11.1, 11.7_

- [x] 16. Rute publik `routes/catalog_products_public.rs`: `GET /products` dan `GET /products/{slug}` (404 seragam, slug tak sah 404, kursor tak sah 422) (TC-138)
  - _Requirements: 12_

- [x] 17. Pekerjaan `image_gc` di `app-worker` (tiap 1 jam, di bawah supervisor, gagal-aman, idempoten) (TC-136)
  - _Requirements: 7.6, 7.7_
  - Catatan: `app-worker` kini boleh bergantung pada `domain-catalog` (uji arsitektur dan `context-map.md` 5.1 diperbarui).

- [x] 18. Regenerasi `backend/openapi.json` dan klien TypeScript (`pnpm generate:api`); pastikan Doc_Lint (termasuk multipart) dan `gate-openapi` hijau (TC-143)
  - _Requirements: 11.7, 15.4_

## Wave 5 — Pengujian terpadu dan penutupan

- [x] 19. Uji integrasi API: otorisasi per peran untuk semua rute (sapuan TC-085 mencakup rute baru), CSRF, kesalahan kolom bersarang, pemetaan error P16 (TC-141)
  - _Requirements: 11.2, 11.4, 11.5, 15.5_
  - Catatan: sapuan TC-085 (`admin_http.rs`) memuat tujuh rute baru; uji HTTP di `products_http.rs`.

- [x] 20. Dokumentasi `///` lengkap termasuk `# Errors`; perbarui komentar modul `domain-catalog` (pola agregat dan gambar)
  - _Requirements: 1.5_

- [x] 21. Ukur kualitas: cakupan ≥ 90 % (`domain-catalog`, `file-store`), skor mutasi `domain/` ≥ 80 % dengan `cargo-mutants` (TC-144); simpan baseline cakupan di `tools/coverage-baseline/`
  - _Requirements: 15.3_
  - Hasil (lokal, 2026-12-21): cakupan baris workspace 98,24 % (baseline 98,2 % tetap), `domain-catalog` 98,4 %, `file-store` 98,5 %. Mutasi `domain/` (8 berkas SPEC-011, 347 mutan): 277 tertangkap + 5 timeout, 31 lolos, 34 tak layak → skor 90,1 %; uji tambahan untuk mutan yang lolos ditambahkan sesudahnya. Uji properti menemukan satu bug nyata (SKU lama yang dipertahankan bisa kembar dengan SKU eksplisit varian lain pada PATCH) dan sudah diperbaiki di `resolve_variants`.
  - [x]* 21.1 Jalankan `cargo-mutants` lokal sebelum PR

- [x] 22. Ukur RAM puncak API saat memproses gambar 12 MP dan saat dua unggahan bersamaan (hanya satu diproses); laporkan angka di PR dan sesuaikan batas piksel bila perlu lewat keputusan Neppo (TC-145)
  - _Requirements: 6.7, 15.7_
  - Hasil (lokal, build rilis, 4 vCPU): JPEG 4.000×3.000 (12 MP, 5,3 MB) diproses dalam ±0,5 detik dengan RSS puncak ±150 MB (termasuk pendekodean 36 MB piksel dan hasil 2.000×1.500); karena satu pemrosesan sekaligus (semafor), puncak total tidak bertambah saat dua unggahan bersamaan, yang kedua menunggu giliran (maks 10 detik, lalu 503). Batas piksel tidak perlu diubah.

- [x] 23. Selaraskan dokumen: `../../context-map.md` 4 (`ProdukDiubah` menjadi lengkap) dan 5 (`file-store`); `../../module-map.md` 2.2 (modul, tabel `catalog_products/variants/images`, rute, `file-store`), 2.3 (aksi massal dipindah ke SPEC-014, `GET /search` ke SPEC-013); `../../05-rencana-uji.md` (TC-126–TC-145); `CLAUDE.md` dan README (`FILE_STORE_ROOT`); catatan di indeks untuk SPEC-012 (hook `init_stock`, penjaga hapus varian), SPEC-013 (`revalidate` 60 detik per slug, `images.remotePatterns`/loader untuk `/api/v1/media/images/*`, kolom stok), SPEC-014 (aksi massal, saran nonaktifkan), SPEC-024 (pakai `file-store`), SPEC-040 (folder `FILE_STORE_ROOT` dan Caddy untuk media, izin, backup); buktikan semua kriteria penerimaan, perbarui status spec, penuhi Definition of Done (`../../engineering-standards.md` 12)
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-21 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-21 | Disetujui Neppo | Neppo |
