# Implementation Plan — SPEC-012 Inventori: Stok dan Reservasi

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-22 | Neppo | Disetujui |

> `- [ ]` belum, `- [x]` selesai. `*` setelah kotak = sub-tugas opsional (tidak menahan induk). Tugas dalam satu **wave** tidak saling bergantung dan boleh paralel; wave dikerjakan berurutan. Rujukan `3.2` = Requirement 3, kriteria 2. Jangan mulai sebelum spec **Disetujui** (semua keputusan terbuka di `design.md` terjawab); SPEC-011 sudah selesai. Kerjakan satu PR per wave (atau per kelompok tugas) agar tiap PR ≤ 400 baris, dengan kode `SPEC-012` dan nomor tugas di judul. Karena PR bertumpu hanya diuji CI bila basisnya `main`, **merge PR wave berurutan dari bawah ke `main`** (jangan membuka PR wave berikutnya sebelum wave sebelumnya masuk `main`, kecuali ditumpuk dan diarahkan ulang ke `main` sebelum merge).

## Wave 1 — Fondasi: antarmuka Katalog, kerangka, dan migrasi

- [x] 1. Antarmuka `VariantLifecycle` di `domain-catalog`
  - [x] 1.1 Definisikan trait `VariantLifecycle`, `VariantLifecycleError`, `NoopVariantLifecycle`; ganti fungsi kosong `init_stock` di `application/products.rs` dengan panggilan `variants_created` (varian baru) dan `variants_removing` (varian yang akan dihapus, termasuk penghapusan produk) di dalam transaksi tulis; `Products::new` menerima `Arc<dyn VariantLifecycle>`
    - _Requirements: 3.2, 10.1_
  - [x] 1.2 Tambah `CatalogError::VariantInUse(Vec<VariantId>)` dan petakan ke 409 `VARIANT_IN_USE` (`details` memuat id varian); perbarui uji `domain-catalog` memakai `NoopVariantLifecycle`
    - _Requirements: 10.2_

- [x] 2. Kerangka `domain-inventory`
  - [x] 2.1 Tambahkan dependensi (`shared-kernel`, `outbox`, `domain-catalog`, `sqlx`, `async-trait`, `serde`; dev: `proptest`) dari `[workspace.dependencies]`; dependensi baru hanya bila dipakai pada wave yang menggunakannya (`unused_crate_dependencies`)
    - _Requirements: 1.1_
  - [x] 2.2 Buat berkas `domain/{quantity,stock,reservation,reserve_plan,movement,events}.rs`, `application/{inventory,lifecycle}.rs`, `infrastructure/stock_repo.rs`; perbarui re-export di `lib.rs` dan izin dependensi di uji arsitektur (`domain-inventory` → `shared-kernel`, `outbox`, `domain-catalog`; `domain-catalog` tetap tanpa `domain-inventory`)
    - _Requirements: 1.1, 1.2, 1.3, 15.6_

- [x] 3. Migrasi `<stempel>_inventory_create_tables.sql`: tiga tabel, batasan, indeks, dan data awal stok 0 untuk varian yang sudah ada; lolos `gate-migrations` (dan lint awalan SQL dengan pengecualian tercatat untuk `INSERT … SELECT` data awal); uji batasan langsung ke tabel (TC-158)
  - _Requirements: 3.5, 14.1, 14.2, 14.3_

## Wave 2 — Domain murni (paralel)

- [x] 4. Stok dan penyesuaian
  - [x] 4.1 `Quantity`, batas (`MAX_RESERVE_QTY`, `MAX_ON_HAND`, `DEFAULT_LOW_STOCK_THRESHOLD`), `Stock` (`available`, `effective_threshold`), `crossed_low`
    - _Requirements: 2.1, 2.2, 2.3, 2.4, 9.1, 9.2_
  - [x] 4.2 `plan_adjust` (atomik, kesalahan dengan indeks butir, `STOCK_BELOW_RESERVED`, batas) dan `AdjustPlan`
    - _Requirements: 7.1, 7.2, 7.3, 7.4_
  - [x] 4.3 Uji PBT P8 dan P9 (TC-149)
    - _Requirements: 7, 9_

- [x] 5. Reservasi
  - [x] 5.1 `merge_items`, `lock_order`, `plan_reserve` (kekurangan lengkap, idempotensi, `ReservationMismatch`, `ReservationState`) dan `ReservePlan`
    - _Requirements: 4.1, 4.2, 4.3, 4.5, 4.6_
  - [x] 5.2 Uji PBT P2, P3, P10 (TC-146, TC-149)
    - _Requirements: 4_

- [x] 6. Mesin status dan siklus hidup reservasi
  - [x] 6.1 `ReservationStatus`, tabel transisi, `plan_commit`, `plan_release`, `plan_restock` (no-op, `ReservationState`, `NoReservation`, Stock yang sudah dihapus)
    - _Requirements: 5.1, 5.2, 5.3, 5.5, 6.1, 6.2, 6.3, 6.4, 6.5_
  - [x] 6.2 Uji PBT P4, P5, P7 (TC-147)
    - _Requirements: 5, 6_

- [x] 7. Mutasi dan event
  - [x] 7.1 `MovementKind`, `Movement` (nilai sesudah), payload `StokDiubah` dan `StokMenipis` (versi 1, tanpa `note`)
    - _Requirements: 8.1, 13.1, 13.2_
  - [x] 7.2 `RefInventory` (model referensi) dan uji PBT P1, P6, P11 (TC-146, TC-148)
    - _Requirements: 2.2, 8.3_

## Wave 3 — Infrastruktur, use case, dan tambahan Katalog

- [x] 8. `stock_repo`: kunci baris berurut (`FOR UPDATE ORDER BY variant_id`), muat Stock dan Reservation, terapkan rencana (UPDATE stok, INSERT/UPDATE reservasi, INSERT mutasi), kueri daftar (kursor `available`, `variant_id`) dan riwayat, pemetaan pelanggaran batasan; `cargo sqlx prepare` dan commit `.sqlx/`
  - _Requirements: 4.4, 7.5, 8, 14.4_

- [x] 9. `Inventory`
  - [x] 9.1 `reserve`, `commit_reservation`, `release_reservation`, `restock` memakai transaksi pemanggil; pemeriksaan reservasi sesudah kunci baris; tulis event `StokMenipis` dalam transaksi yang sama
    - _Requirements: 4, 5, 6, 9, 13.2, 13.3_
  - [x] 9.2 `available`, `get`, `list`, `movements`, `adjust` (batch, satu percobaan ulang saat `deadlock_detected`), `set_threshold`; event `StokDiubah` dan `StokMenipis`
    - _Requirements: 7, 8.4, 9, 12.1, 13_
  - [x] 9.3 `impl VariantLifecycle for Inventory`: `variants_created` (stok 0 + mutasi `initial`), `variants_removing` (tolak bila ada reservasi `reserved`, selain itu hapus Stock + mutasi `removed`)
    - _Requirements: 3.1, 3.3, 10.1, 10.2, 10.3, 10.4, 10.5_

- [x] 10. Tambahan baca di Katalog: `variant_briefs`, `variant_ids_of_product`, dan `active_variant_ids` (tidak diserialisasi) pada kartu publik; uji unit dan integrasi kecil
  - _Requirements: 12.6, 11.2_

- [x] 11. Uji integrasi domain dengan PostgreSQL
  - [x] 11.1 Siklus hidup reserve/commit/release/restock, idempotensi serentak, kesalahan status (TC-152)
    - _Requirements: 4.5, 4.6, 5, 6_
  - [x] 11.2 Konkurensi: berebut stok terakhir (TC-009 → TC-150), urutan varian berlawanan tanpa deadlock, reservasi vs penyesuaian/pelepasan/penghapusan varian (TC-151)
    - _Requirements: 4.4, 7.5, 10.5, 14.4, 15.2_
  - [x] 11.3 Hook dengan `Products`: stok awal, tambah/hapus varian, penjaga `VARIANT_IN_USE`, kegagalan hook membatalkan tulis produk (TC-155); event dan kegagalan tulis event (TC-154)
    - _Requirements: 3, 9, 10, 13.3_

## Wave 4 — HTTP dan perakitan

- [x] 12. Rute admin `routes/admin_inventory.rs`: lima endpoint (`admin_route`, `ProductsRead`/`ProductsWrite`), komposisi dengan Katalog (`variant_briefs`, `variant_ids_of_product`), pemetaan error (`STOCK_BELOW_RESERVED`, `INSUFFICIENT_STOCK`, `VARIANT_IN_USE`, 404, 422), OpenAPI dengan contoh dan `x-permission`; regenerasi `backend/openapi.json` dan klien TypeScript (`gate-openapi`)
  - _Requirements: 11, 15.4_

- [x] 13. API publik: tambah `available` per varian dan `in_stock` per kartu dengan satu panggilan `Inventory.available` per respons; perbarui OpenAPI dan klien; uji bentuk JSON (tanpa `on_hand`/`reserved`) (TC-156)
  - _Requirements: 12.1, 12.2, 12.3, 12.4, 12.6_

- [x] 14. Perakitan: `AppState.inventory` dan `Products` dengan `Arc<dyn VariantLifecycle>` (`Inventory`) di `app-api`; `Inventory` yang sama untuk `app-worker` (tanpa job baru) _— penyimpangan: `app-worker` tidak merakit `Products`/`Catalog` dan belum punya job yang memakai stok, jadi `Inventory` ditambahkan SPEC-023 bersama job pertama yang memerlukannya_; perbarui uji arsitektur dan lint SQL
  - _Requirements: 1.2, 15.6_

## Wave 5 — Pengujian terpadu dan penutupan

- [x] 15. Uji integrasi API: penyesuaian batch atomik, PATCH ambang, riwayat, otorisasi per peran untuk semua rute (sapuan TC-085 mencakup rute baru), CSRF, kesalahan kolom bersarang, pemetaan error (TC-153, TC-157)
  - _Requirements: 7, 8.4, 11, 15.5_

- [x] 16. Dokumentasi `///` lengkap termasuk `# Errors`; komentar modul `domain-inventory` (kontrak reservasi, urutan kunci, idempotensi)
  - _Requirements: 1.5_

- [x] 17. Ukur kualitas: cakupan ≥ 95 % (modul `domain/` 100 %), skor mutasi `domain/` ≥ 90 % dengan `cargo-mutants` (TC-160); perbarui baseline cakupan di `tools/coverage-baseline/`
  - _Requirements: 15.3_
  - [x]* 17.1 Jalankan `cargo-mutants` lokal sebelum PR

- [x] 18. Ukur kinerja ringan: 50 transaksi serentak, `reserve` 10 baris; laporkan p95 di PR (TC-161)
  - _Requirements: 15.7_

- [x] 19. Selaraskan dokumen: `../../context-map.md` 3 (R3 diganti antarmuka `VariantLifecycle`; R2 menyebut `OrderId`, tipe galat, idempoten) dan 4 (`StokDiubah`, aturan `StokMenipis`); `../../module-map.md` 2.2 (`domain-inventory`: modul dan fungsi publik), 2.3 (rute `/admin/inventory/*`, kolom publik baru); `../../domain-map.md` bila istilah berubah; `../../05-rencana-uji.md` (TC-146–TC-161); `../SPEC-011-products/requirements.md` 9.8 dan 10.5 (catatan penggantian titik panggil `init_stock` dan penjaga hapus oleh SPEC-012); catatan di indeks untuk SPEC-013 (`in_stock`, `available`, `revalidate` 60 detik), SPEC-014 (layar stok, penyesuaian massal, saran nonaktifkan), SPEC-020/022 (kontrak `available`/`reserve`), SPEC-023 (`release_reservation`), SPEC-026/024 (`commit_reservation`, `restock`); buktikan semua kriteria penerimaan, perbarui status spec, penuhi Definition of Done (`../../engineering-standards.md` 12)
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-22 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-22 | Disetujui Neppo | Neppo |
