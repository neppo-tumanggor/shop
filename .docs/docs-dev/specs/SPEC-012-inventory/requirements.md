# Requirements Document — SPEC-012 Inventori: Stok dan Reservasi

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-22 | Neppo | Disetujui |

## Introduction

Spec ini mengisi konteks **Inventori** (`domain-inventory`): jumlah stok per varian, **reservasi** stok saat pesanan dibuat, pengurangan permanen saat pembayaran dikonfirmasi, pelepasan saat pesanan batal, serta pengelolaan stok oleh admin. Inilah penjaga risiko TR-01 ("stok salah"): stok tersedia tidak pernah negatif, dan dua pembeli yang berebut unit terakhir tidak pernah sama-sama berhasil (BR-003, QS-2, TC-009).

Isinya: model stok dan invarian, kontrak antarkonteks `reserve`/`commit_reservation`/`release_reservation`/`restock`/`available` (`../../context-map.md` 3, R2), inisialisasi stok lewat titik panggil varian dari SPEC-011 (diubah menjadi antarmuka yang menghindari siklus dependensi), penyesuaian stok oleh admin, buku mutasi (riwayat), peringatan stok menipis, penjaga penghapusan varian/produk, API admin, dan ketersediaan di API publik toko. Pemanggil kontrak reservasi (checkout, pembatalan, pembayaran) dikerjakan SPEC-022, SPEC-023, dan SPEC-026; spec ini menyediakan fungsi yang diuji, belum rute HTTP untuk pembeli.

Rujukan: FR-031 · BR-003 · US-21 (dan US-02 untuk stok di halaman produk) · TC-008, TC-009 · TR-01, QS-2 · `../../domain-map.md` 4 (agregat `StokVarian`) dan 5 (event) · `../../context-map.md` 3 (R2, R3), 4 (event `StokMenipis`), 5 (arah dependensi) · `../../module-map.md` 2.2 (`domain-inventory`), 2.3 (rute) · `../../sad.md` (alur checkout dan konfirmasi pembayaran, isolasi `READ COMMITTED` dengan kunci baris) · `../SPEC-011-products/` (varian, titik panggil `init_stock`, API publik) · `../SPEC-006-admin-access/` (izin `Products*`, `admin_route`) · `../SPEC-005-api-foundation/` (format error, OpenAPI) · `../SPEC-004-outbox/` (event).

**Bergantung pada:** SPEC-011 (varian, `Products`, API publik), SPEC-002 (`VariantId`, `OrderId`, `Clock`, `ValidationError`), SPEC-004 (`write_event`), SPEC-005 (`ApiError`, `ApiJson`, OpenAPI, Doc_Lint), SPEC-006 (`admin_route`, `ProductsRead`, `ProductsWrite`).

**Di luar ruang lingkup:** rute dan alur checkout, pembatalan, dan konfirmasi pembayaran yang memanggil kontrak reservasi (SPEC-022, SPEC-023, SPEC-026, SPEC-024); email peringatan stok menipis (SPEC-034 sebagai konsumen event); layar admin stok dan tanda "Habis" di halaman toko (SPEC-014, SPEC-013); pengaturan ambang stok menipis global di pengaturan toko (SPEC-033; di sini ambang per varian dengan nilai bawaan tetap); pesan-lalu-kirim (*backorder*), stok negatif, dan pra-pesan; banyak gudang atau lokasi; lot, tanggal kedaluwarsa, dan nomor seri; impor dan ekspor stok massal berkas (CSV); batas waktu reservasi yang berdiri sendiri (kedaluwarsa reservasi mengikuti pembatalan otomatis pesanan, FR-026, SPEC-023); stok untuk keranjang (keranjang hanya menampilkan ketersediaan, tidak menahan stok).

## Glossary

- **Stock**: catatan stok satu Variant: `on_hand`, `reserved`, `available`, dan `low_stock_threshold`.
- **On_Hand**: jumlah unit fisik yang dimiliki toko (belum dikurangi reservasi).
- **Reserved**: jumlah unit yang ditahan untuk pesanan yang belum dibayar.
- **Available**: stok tersedia = On_Hand − Reserved; selalu ≥ 0 dan inilah yang bisa dibeli.
- **Quantity**: jumlah unit bilangan bulat positif pada satu baris reservasi (1 sampai 1.000).
- **Reservation**: satu baris (Order, Variant, Quantity) dengan status `reserved`, `committed`, `released`, atau `restocked`.
- **Reserve / Commit / Release / Restock**: menahan stok untuk pesanan baru / mengubah tahanan menjadi pengurangan permanen saat dibayar / melepas tahanan saat batal sebelum dibayar / mengembalikan unit ke On_Hand saat batal setelah dibayar.
- **Adjustment**: perubahan On_Hand oleh admin berupa selisih (`delta`) positif atau negatif, dengan catatan.
- **Movement**: satu baris buku mutasi (*ledger*) yang mencatat setiap perubahan Stock beserta nilai sesudahnya; hanya bertambah, tidak pernah diubah.
- **Low_Stock_Threshold**: batas Available (bawaan 5) pada atau di bawahnya stok dianggap menipis.
- **Shortage**: baris kekurangan stok pada penolakan reservasi: `variant_id`, `requested`, `available`.
- **Variant_Lifecycle**: antarmuka milik Katalog yang dipanggil di dalam transaksi tulis produk saat varian dibuat atau akan dihapus; diimplementasikan Inventori (Requirement 3 dan 10).

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci (WHEN, IF … THEN, WHILE, WHERE, THE … SHALL) dalam bahasa Inggris, isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Batas crate dan dependensi

**User Story:** Sebagai pengembang, saya ingin logika stok berdiri sendiri dan tidak bocor ke konteks lain, agar kebenaran stok bisa dibuktikan oleh uji murni.

#### Acceptance Criteria
1. THE `domain-inventory` SHALL bergantung hanya pada `shared-kernel`, `outbox`, dan `domain-catalog` di antara crate workspace (arah yang sudah diizinkan `../../context-map.md` 5), dan SHALL memiliki hanya tabel berawalan `inventory_`.
2. THE `domain-catalog` SHALL tidak bergantung pada `domain-inventory`; THE titik panggil stok SHALL berupa antarmuka `VariantLifecycle` yang dimiliki `domain-catalog` dan diimplementasikan `domain-inventory`, dirakit di `app-api` dan `app-worker` (kontrak pada Requirement 3 dan 10).
3. THE aturan stok (penyesuaian, kecukupan, penggabungan baris, kekurangan, mesin status reservasi, batas stok menipis, urutan kunci) SHALL berupa fungsi murni di `domain/` tanpa `sqlx`, `axum`, atau akses berkas.
4. THE crate SHALL tidak mencatat data selain id (varian, pesanan, admin) dan angka di log; catatan (`note`) yang dimasukkan admin SHALL tidak dipakai sebagai kunci atau isi pesan log.
5. THE semua item `pub` SHALL memiliki komentar `///` dan fungsi yang bisa gagal SHALL memiliki bagian `# Errors`.

### Requirement 2 — Model stok dan invarian

**User Story:** Sebagai pemilik toko, saya ingin angka stok yang selalu benar, agar barang tidak terjual dobel atau terjual saat sudah habis (US-21).

#### Acceptance Criteria
1. THE Stock SHALL memiliki: `variant_id`, `on_hand`, `reserved`, `available` (turunan), `low_stock_threshold` (opsional; kosong berarti bawaan), `created_at`, dan `updated_at`.
2. THE invarian `0 ≤ reserved ≤ on_hand` (sehingga `available ≥ 0`) SHALL berlaku setelah setiap operasi dan SHALL dijaga juga oleh batasan basis data.
3. THE `on_hand` yang diatur admin SHALL paling banyak 1.000.000 per varian; THE `low_stock_threshold` SHALL berupa bilangan bulat 0 sampai 100.000 atau kosong.
4. THE Quantity pada satu baris reservasi SHALL berupa bilangan bulat 1 sampai 1.000.
5. THE setiap Variant yang ada di Katalog SHALL memiliki tepat satu Stock, dan Stock SHALL tidak ada untuk Variant yang sudah dihapus.
6. THE kunci asing dari tabel `inventory_*` ke tabel `catalog_*` SHALL tidak ada; keterkaitan dijaga lewat antarmuka `VariantLifecycle` (Requirement 3 dan 10) dan `variant_exists`.

### Requirement 3 — Stok awal saat varian dibuat

**User Story:** Sebagai admin, saya ingin varian baru langsung punya catatan stok, agar bisa langsung saya isi.

#### Acceptance Criteria
1. WHEN sebuah Variant baru dibuat oleh `Products` (pembuatan produk atau penambahan varian lewat `PATCH`), THE sistem SHALL membuat Stock dengan `on_hand = 0` dan `reserved = 0` dalam transaksi yang sama dengan pembuatan Variant, dan menulis Movement `initial`.
2. THE antarmuka `VariantLifecycle` SHALL didefinisikan di `domain-catalog` dengan dua operasi yang dipanggil di dalam transaksi tulis produk: `variants_created(conn, ids)` dan `variants_removing(conn, ids)`; THE implementasi kosong (`NoopVariantLifecycle`) SHALL tersedia untuk uji `domain-catalog`.
3. IF pembuatan Stock gagal THEN seluruh penulisan produk SHALL dibatalkan dan tidak ada Variant yang tersisa tanpa Stock.
4. WHILE sebuah Variant belum diisi stoknya (Available 0), THE Variant SHALL tetap bisa dibuat dan diubah, dan SHALL tidak bisa dibeli (Requirement 4.3).
5. THE migrasi SHALL membuat Stock `0` untuk setiap Variant yang sudah ada sebelum spec ini (data awal), tanpa mengubah tabel `catalog_*`.

### Requirement 4 — Reservasi stok saat pesanan dibuat

**User Story:** Sebagai pemilik toko, saya ingin stok langsung ditahan saat pesanan dibuat, agar dua pembeli tidak mendapat unit yang sama (BR-003, QS-2).

#### Acceptance Criteria
1. WHEN `reserve(tx, order_id, items)` dipanggil dengan daftar (Variant, Quantity), THE sistem SHALL menahan semua baris dalam transaksi pemanggil, atau tidak sama sekali (semua-atau-tidak): untuk tiap Variant, `reserved` bertambah sebesar Quantity dan Reservation berstatus `reserved` dibuat.
2. THE sistem SHALL menggabungkan baris yang memuat Variant sama (jumlahnya dijumlahkan) sebelum memeriksa kecukupan, dan SHALL menolak daftar kosong atau Quantity di luar 1 sampai 1.000 sebagai kesalahan validasi.
3. IF untuk salah satu Variant jumlah yang diminta melebihi Available, atau Stock Variant itu tidak ada, THEN THE sistem SHALL menolak seluruh permintaan dengan `InsufficientStock` yang memuat **semua** Shortage (`variant_id`, `requested`, `available`; 0 untuk Stock yang tidak ada), dan SHALL tidak mengubah apa pun.
4. WHEN dua atau lebih transaksi berebut Variant yang sama, THE sistem SHALL menyerialkannya dengan kunci baris `SELECT … FOR UPDATE` berurut menurut `variant_id`, sehingga Available tidak pernah negatif, tidak ada deadlock antar-pesanan yang memuat himpunan varian berbeda urutan, dan untuk stok terakhir tepat satu pemesan berhasil (TC-009).
5. WHEN `reserve` dipanggil lagi dengan `order_id` yang sama dan himpunan baris yang sama, THE sistem SHALL menjawab sukses tanpa mengubah apa pun (idempoten, juga untuk panggilan serentak); IF himpunan barisnya berbeda THEN sistem SHALL menolak dengan `ReservationMismatch` tanpa mengubah apa pun.
6. IF `order_id` sudah memiliki Reservation yang statusnya bukan `reserved` THEN `reserve` SHALL menolak dengan `ReservationState` (pesanan yang sudah diselesaikan atau dibatalkan tidak boleh menahan lagi).
7. WHEN reservasi berhasil, THE sistem SHALL menulis satu Movement `reserve` per Variant, dan WHEN Available suatu Variant melintasi batas stok menipis (Requirement 9) THE sistem SHALL menulis event `StokMenipis` dalam transaksi yang sama.
8. THE `reserve` SHALL memakai transaksi milik pemanggil (use case Penjualan) dan SHALL tidak melakukan `COMMIT` sendiri; THE `InsufficientStock` SHALL dipetakan pemanggil ke 409 `INSUFFICIENT_STOCK`.

### Requirement 5 — Pengurangan permanen saat pembayaran dikonfirmasi

**User Story:** Sebagai pemilik toko, saya ingin stok berkurang permanen saat pembayaran dikonfirmasi, agar jumlah fisik di pembukuan sesuai (FR-031, TC-008).

#### Acceptance Criteria
1. WHEN `commit_reservation(tx, order_id)` dipanggil, THE sistem SHALL untuk setiap Reservation berstatus `reserved` milik pesanan itu mengurangi `on_hand` dan `reserved` sebesar Quantity (Available tidak berubah), mengubah statusnya menjadi `committed`, dan menulis Movement `commit`.
2. IF semua Reservation pesanan sudah `committed` THEN `commit_reservation` SHALL menjawab sukses tanpa mengubah apa pun (idempoten; konfirmasi ganda aman).
3. IF pesanan tidak punya Reservation THEN `commit_reservation` SHALL menolak dengan `NoReservation`; IF ada Reservation berstatus `released` atau `restocked` THEN SHALL menolak dengan `ReservationState`; dalam kedua kasus tidak ada yang berubah.
4. THE `commit_reservation` SHALL berjalan dalam transaksi pemanggil bersama `Payment::confirm` dan `Order::mark_paid` (`../../context-map.md` 5, R10) sehingga kegagalan salah satunya membatalkan semuanya.
5. IF Stock sebuah Variant sudah dihapus (varian dihapus setelah reservasi dibuat) THEN `commit_reservation` SHALL tetap menandai Reservation `committed` tanpa mengubah stok; THE kasus ini SHALL tidak terjadi bila penjaga penghapusan (Requirement 10) bekerja, dan hanya menjadi pengaman.

### Requirement 6 — Pelepasan dan pengembalian stok saat pesanan batal

**User Story:** Sebagai pemilik toko, saya ingin stok kembali bila pesanan batal, agar barang bisa dijual lagi (FR-026, US-24).

#### Acceptance Criteria
1. WHEN `release_reservation(tx, order_id)` dipanggil, THE sistem SHALL untuk setiap Reservation berstatus `reserved` mengurangi `reserved` sebesar Quantity, mengubah statusnya menjadi `released`, dan menulis Movement `release`; Available bertambah sebesar Quantity.
2. WHEN `restock(tx, order_id)` dipanggil (pesanan dibatalkan setelah dibayar), THE sistem SHALL untuk setiap Reservation berstatus `committed` menambah `on_hand` sebesar Quantity, mengubah statusnya menjadi `restocked`, dan menulis Movement `restock`.
3. IF semua Reservation pesanan sudah berstatus akhir yang sama dengan operasi (`released` untuk `release_reservation`, `restocked` untuk `restock`) THEN operasi SHALL menjawab sukses tanpa mengubah apa pun (idempoten; pembatalan otomatis dan manual yang berpacu aman).
4. IF `release_reservation` dipanggil pada Reservation `committed`, atau `restock` pada Reservation `reserved`, THEN sistem SHALL menolak dengan `ReservationState` tanpa mengubah apa pun (pemanggil harus memilih operasi sesuai status pembayaran); IF pesanan tidak punya Reservation THEN SHALL menolak dengan `NoReservation`.
5. IF Stock sebuah Variant sudah dihapus THEN kedua operasi SHALL tetap memperbarui status Reservation tanpa mengubah stok.
6. WHEN Available melintasi batas stok menipis ke atas atau ke bawah, THE sistem SHALL mengikuti Requirement 9.

### Requirement 7 — Penyesuaian stok oleh admin

**User Story:** Sebagai admin, saya ingin menambah stok barang masuk, mengoreksi hasil hitung fisik, dan mengurangi barang rusak, agar angka sistem sesuai kenyataan (FR-031).

#### Acceptance Criteria
1. WHEN admin mengirim penyesuaian, THE sistem SHALL menerima 1 sampai 100 butir (`variant_id`, `delta`, `note?`) dan menerapkannya **atomik**: semua berhasil atau tidak ada yang berubah.
2. THE `delta` SHALL berupa bilangan bulat bukan nol dengan nilai mutlak paling banyak 1.000.000; THE `note` SHALL berupa teks paling banyak 200 titik kode tanpa karakter kontrol; THE `variant_id` dalam satu permintaan SHALL tidak berulang.
3. IF `on_hand + delta` kurang dari `reserved` THEN sistem SHALL menolak seluruh permintaan dengan 409 `STOCK_BELOW_RESERVED` yang menyebut varian penyebab (admin tidak bisa memotong stok yang sudah ditahan pesanan); IF hasilnya melebihi 1.000.000 THEN SHALL menolak dengan 422 pada kolom `items[i].delta`.
4. IF `variant_id` tidak punya Stock THEN sistem SHALL menolak dengan 422 pada kolom `items[i].variant_id` (kode `NOT_FOUND`) tanpa mengubah apa pun.
5. THE penerapan SHALL mengunci baris Stock berurut menurut `variant_id`, sehingga dua penyesuaian atau penyesuaian dan reservasi serentak tidak menyebabkan deadlock dan tidak ada pembaruan yang hilang (selisih diterapkan pada nilai terkini, bukan nilai yang dilihat admin).
6. WHEN penyesuaian berhasil, THE sistem SHALL menulis satu Movement `adjust` per butir (dengan `admin_id` dan `note`), satu event `StokDiubah` per butir, dan event `StokMenipis` bila batas dilintasi, semuanya dalam transaksi yang sama.
7. THE respons SHALL memuat keadaan Stock terkini tiap butir (Requirement 11).

### Requirement 8 — Buku mutasi (riwayat stok)

**User Story:** Sebagai pemilik toko, saya ingin tahu mengapa stok suatu barang berubah, agar selisih bisa ditelusuri.

#### Acceptance Criteria
1. THE setiap perubahan Stock (stok awal, penyesuaian, reservasi, pelepasan, konfirmasi, pengembalian, penghapusan) SHALL menulis tepat satu Movement dalam transaksi yang sama, memuat: `id`, `variant_id`, `kind` (`initial`, `adjust`, `reserve`, `release`, `commit`, `restock`, `removed`), `delta_on_hand`, `delta_reserved`, `on_hand_after`, `reserved_after`, `order_id?`, `admin_id?`, `note?`, dan `created_at`.
2. THE tabel Movement SHALL hanya bertambah: aplikasi SHALL tidak mengubah atau menghapus barisnya, dan SHALL tidak ada kunci asing yang menghapusnya bila Variant atau Stock dihapus (riwayat varian yang dihapus tetap ada, hanya bisa dibaca lewat basis data).
3. FOR setiap Variant yang Stock-nya ada, jumlah `delta_on_hand` seluruh Movement-nya SHALL sama dengan `on_hand` dan jumlah `delta_reserved` SHALL sama dengan `reserved`; dan `reserved` SHALL sama dengan jumlah Quantity Reservation berstatus `reserved` untuk Variant itu.
4. WHEN admin meminta riwayat sebuah Variant, THE sistem SHALL mengembalikan Movement terbaru lebih dulu dengan paginasi kursor (bawaan 50, maksimal 200).

### Requirement 9 — Stok menipis

**User Story:** Sebagai pemilik toko, saya ingin diberi tahu saat stok hampir habis, agar sempat menambah (FR-031, `../../context-map.md` 4).

#### Acceptance Criteria
1. THE batas stok menipis efektif sebuah Variant SHALL berupa `low_stock_threshold` bila diisi, atau 5 bila kosong.
2. WHEN sebuah operasi menurunkan Available dari nilai **di atas** batas menjadi nilai **pada atau di bawah** batas (termasuk menjadi 0), THE sistem SHALL menulis event `StokMenipis` (versi 1; `variant_id`, `available`, `threshold`) ke outbox dalam transaksi yang sama.
3. THE sistem SHALL tidak menulis `StokMenipis` bila Available sudah pada atau di bawah batas sebelum operasi (tidak berulang), dan SHALL tidak menulisnya saat Available naik.
4. WHEN admin mengubah `low_stock_threshold` (PATCH), THE sistem SHALL tidak menulis `StokMenipis` karena perubahan batas saja; peringatan hanya dipicu oleh perubahan Available.
5. THE `commit_reservation` SHALL tidak menulis `StokMenipis` karena tidak mengubah Available.

### Requirement 10 — Penjaga penghapusan varian dan produk

**User Story:** Sebagai pemilik toko, saya ingin tidak bisa menghapus barang yang sedang ditahan pesanan, agar pesanan yang belum dibayar tidak kehilangan barangnya (catatan SPEC-011 R10.5).

#### Acceptance Criteria
1. WHEN `Products` akan menghapus Variant (varian tidak disebut dalam `PATCH` daftar lengkap, atau produk dihapus), THE sistem SHALL memanggil `variants_removing(conn, ids)` dalam transaksi tulis produk yang sama.
2. IF salah satu Variant itu memiliki Reservation berstatus `reserved` THEN `variants_removing` SHALL gagal dengan daftar `variant_id` penyebab, dan THE API SHALL menjawab 409 `VARIANT_IN_USE` tanpa mengubah apa pun (saran: nonaktifkan produk atau varian, atau tunggu pesanan dibayar atau dibatalkan).
3. WHEN tidak ada Reservation `reserved`, THE `variants_removing` SHALL menghapus Stock Variant itu (termasuk sisa On_Hand), menulis Movement `removed` dengan `delta_on_hand = −on_hand` dan `on_hand_after = 0`, dan membiarkan Reservation lama (`committed`, `released`, `restocked`) dan Movement tetap sebagai catatan.
4. THE penonaktifan Variant atau Product (`active = false`) SHALL tidak dihalangi dan SHALL tidak melepas Reservation yang ada; pesanan yang sudah menahan stok tetap dapat dibayar atau dibatalkan.
5. WHEN `reserve` berpacu dengan penghapusan Variant yang sama, THE sistem SHALL menyerialkannya lewat kunci baris Stock: bila penghapusan menang, `reserve` melaporkan Shortage `available = 0` untuk Variant itu (bukan 500); bila `reserve` menang, penghapusan ditolak 409 `VARIANT_IN_USE`.

### Requirement 11 — API admin

**User Story:** Sebagai admin, saya ingin mengelola stok lewat API yang jelas dan terlindungi, agar layar admin kelak tinggal memakainya.

#### Acceptance Criteria
1. THE API SHALL menyediakan, semuanya di bawah `/api/v1` dan didaftarkan lewat `admin_route`:
   - `GET /admin/inventory/stock` (`ProductsRead`): daftar Stock dengan `product_id?` (hanya varian produk itu), `status?` (`low` untuk Available ≤ batas, `out` untuk Available = 0), `limit?` (bawaan 50, maksimal 100), `cursor?`; urutan Available menaik lalu `variant_id`;
   - `GET /admin/inventory/stock/{variant_id}` (`ProductsRead`): satu Stock;
   - `PATCH /admin/inventory/stock/{variant_id}` (`ProductsWrite`): hanya `low_stock_threshold` (bilangan bulat 0 sampai 100.000 atau `null` untuk bawaan);
   - `POST /admin/inventory/adjustments` (`ProductsWrite`): penyesuaian atomik (Requirement 7);
   - `GET /admin/inventory/stock/{variant_id}/movements` (`ProductsRead`): riwayat (Requirement 8.4).
2. THE respons Stock SHALL memuat `variant_id`, `on_hand`, `reserved`, `available`, `low_stock_threshold` (nilai yang diatur atau `null`), `effective_threshold`, `low` (benar bila Available ≤ batas efektif), `updated_at`, serta keterangan dari Katalog: `sku`, `label`, `variant_active`, `product` (`id`, `name`).
3. THE badan JSON SHALL menolak kolom tak dikenal dan nilai berjenis salah dengan 422 lewat `ApiJson`, dan kesalahan kolom bersarang SHALL menyebut jalur lengkap (mis. `items[2].delta`); `variant_id` pada jalur yang bukan UUID SHALL menghasilkan 422 lewat `ApiPath`; `cursor` yang tidak sah SHALL menghasilkan 422 pada kolom `cursor`.
4. IF `variant_id` pada jalur tidak punya Stock THEN API SHALL menjawab 404 `NOT_FOUND`; IF `product_id` pada filter tidak ada THEN daftar SHALL kosong (bukan error).
5. THE peran Staf (hanya `ProductsRead`) SHALL dapat memanggil `GET` dan SHALL ditolak 403 `FORBIDDEN` pada `PATCH` dan `POST`; permintaan tanpa Session SHALL ditolak 401; mutasi SHALL dilindungi pemeriksaan CSRF seperti rute admin lain.
6. THE respons penyesuaian SHALL 200 dengan daftar Stock terkini; THE `PATCH` SHALL 200 dengan Stock; `GET` movements SHALL memuat `items` dan `next_cursor`.
7. THE semua endpoint SHALL terdokumentasi di OpenAPI dengan contoh, `x-permission`, dan respons error, dan lolos Doc_Lint.

### Requirement 12 — Ketersediaan untuk toko dan konteks lain

**User Story:** Sebagai pembeli, saya ingin melihat apakah varian masih tersedia dan berapa sisanya, agar yakin sebelum membeli (US-02).

#### Acceptance Criteria
1. THE `Inventory` SHALL menyediakan `available(variant_ids) -> map VariantId → u32` untuk dipakai Keranjang, Checkout, dan API publik; varian tanpa Stock SHALL dilaporkan 0.
2. THE `GET /products/{slug}` (publik) SHALL menambahkan `available` (bilangan bulat ≥ 0) pada setiap Variant dalam `variants`; THE `GET /products` (publik) SHALL menambahkan `in_stock` (benar bila ada Variant aktif dengan Available > 0) pada setiap kartu; kedua kolom bersifat tambahan (kompatibel mundur terhadap SPEC-011).
3. THE produk yang semua Variant aktifnya habis SHALL tetap tampil di API publik (keputusan terbuka 6), dengan `in_stock = false` dan `available = 0`.
4. THE respons publik SHALL tidak memuat `on_hand`, `reserved`, batas stok menipis, atau data Movement.
5. THE data ketersediaan di respons publik SHALL dianggap petunjuk (Next.js menyimpan halaman sampai 60 detik, SPEC-013); keputusan akhir selalu pada `reserve` saat checkout.
6. THE komposisi ketersediaan SHALL dilakukan di `app-api` (membaca `Inventory::available`) dan SHALL tidak membuat `domain-catalog` membaca tabel `inventory_`; `domain-catalog` SHALL menyediakan daftar id Variant aktif per kartu dan fungsi baca `variant_briefs` dan `variant_ids_of_product` untuk keperluan komposisi.

### Requirement 13 — Event

**User Story:** Sebagai Pemilik, saya ingin perubahan stok manual tercatat dan stok menipis memberi peringatan, agar ada jejak dan tindakan.

#### Acceptance Criteria
1. WHEN admin menyesuaikan stok, THE sistem SHALL menulis event `StokDiubah` (versi 1) dengan aktor admin dan payload `variant_id`, `delta`, `on_hand_before`, `on_hand_after`; THE payload SHALL tidak memuat `note` maupun data pribadi.
2. THE event `StokMenipis` (versi 1; `variant_id`, `available`, `threshold`) SHALL ditulis dengan aktor `system` (reservasi, pelepasan) atau admin (penyesuaian) sesuai pemicunya.
3. THE penulisan event SHALL berada dalam transaksi yang sama dengan perubahan stok, dan IF penulisan event gagal THEN seluruh perubahan SHALL dibatalkan.
4. THE event reservasi, konfirmasi, pelepasan, dan pengembalian SHALL tidak ditulis Inventori sendiri; jejaknya adalah event pesanan dan pembayaran (`PesananDibuat`, `PembayaranDikonfirmasi`, `PesananDibatalkan`) ditambah Movement.

### Requirement 14 — Migrasi dan konkurensi

**User Story:** Sebagai pengembang, saya ingin skema yang menjaga aturan stok di tingkat basis data, agar data tidak rusak walau kode punya celah.

#### Acceptance Criteria
1. THE migrasi SHALL membuat tabel `inventory_stock`, `inventory_reservations`, dan `inventory_movements` dengan batasan `CHECK` (`on_hand ≥ 0`, `reserved ≥ 0`, `reserved ≤ on_hand`, status dan jenis dari himpunan tetap, Quantity 1 sampai 1.000, panjang catatan), kunci unik `(order_id, variant_id)` pada Reservation, dan indeks pendukung, dan SHALL lolos `gate-migrations`.
2. THE basis data SHALL menolak penulisan langsung yang membuat `reserved > on_hand`, `on_hand` atau `reserved` negatif, atau Reservation ganda per (pesanan, varian), sebagai pengaman selain pemeriksaan aplikasi.
3. THE migrasi SHALL membuat baris Stock `0` untuk setiap `catalog_variants` yang ada, dan SHALL murni penambahan (expand) dan kompatibel mundur.
4. THE operasi yang mengubah beberapa Stock SHALL mengunci baris berurut menurut `variant_id` (naik) pada setiap jalur kode (reserve, penyesuaian, penghapusan varian), dan tidak satu pun jalur SHALL mengambil kunci penasihat Katalog setelah memegang kunci baris Stock.
5. THE sistem SHALL berjalan pada isolasi `READ COMMITTED` dengan kunci baris eksplisit (`../../sad.md`); hasil akhir serentak SHALL sama dengan salah satu urutan serial.

### Requirement 15 — Kualitas

**User Story:** Sebagai Neppo, saya ingin aturan stok terbukti benar, karena inilah risiko terbesar toko (TR-01).

#### Acceptance Criteria
1. THE aturan murni SHALL diuji dengan `proptest` terhadap model referensi sederhana atau sifat universal, dan operasi basis data SHALL diuji dengan PostgreSQL sungguhan (`#[sqlx::test]`) memakai `ManualClock`.
2. THE uji konkurensi SHALL mencakup: banyak transaksi serentak berebut stok terakhir (TC-009), banyak pesanan multi-varian dengan urutan varian berlawanan (tanpa deadlock), dan reservasi serentak dengan penyesuaian, pelepasan, dan penghapusan varian.
3. THE cakupan baris `domain-inventory` SHALL tidak kurang dari 95 % dan modul `domain/`-nya SHALL 100 % (TR-01, kecuali baris yang dibuktikan tak terjangkau dan dicatat di PR); THE skor mutasi modul `domain/` SHALL tidak kurang dari 90 %.
4. THE `backend/openapi.json` dan klien TypeScript SHALL diregenerasi dan lolos `gate-openapi`.
5. THE uji otorisasi per peran (SPEC-006 TC-085) SHALL mencakup semua rute `/admin/inventory` secara otomatis.
6. THE uji arsitektur SHALL lolos: `domain-inventory` hanya memakai tabel `inventory_` dan hanya bergantung pada `shared-kernel`, `outbox`, dan `domain-catalog`; `domain-catalog` tidak bergantung pada `domain-inventory`.
7. THE uji kinerja ringan SHALL melaporkan di PR waktu `reserve` untuk 10 baris dengan 50 transaksi serentak pada PostgreSQL lokal (acuan p95 ≤ 100 ms) tanpa kegagalan.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-22 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-22 | Disetujui Neppo | Neppo |
