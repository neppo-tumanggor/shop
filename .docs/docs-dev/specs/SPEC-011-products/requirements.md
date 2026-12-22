# Requirements Document — SPEC-011 Produk, Varian, dan Gambar

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-21 | Neppo | Disetujui |

## Introduction

Spec ini melanjutkan tahap 2 (Katalog) dengan inti toko: **produk**, **varian** (ukuran, warna, dan sejenisnya, masing-masing dengan harga, SKU, dan berat), dan **gambar produk**. Isinya model dan invarian, pembuatan slug produk, unggahan gambar yang aman (RISK-006), penyajian gambar, API admin (izin `Products*`), API publik untuk toko (daftar produk per kategori dan detail produk), event audit `ProdukDiubah`, dan kunci asing dari produk ke kategori (catatan dari SPEC-010). Stok dan reservasi menyusul di SPEC-012; pencarian, filter, dan halaman toko di SPEC-013; layar admin di SPEC-014.

Rujukan: FR-003, FR-004, FR-030 · US-02, US-20 · RISK-006 · Q-08, Q-12 · `../../domain-map.md` 4 (agregat `Produk`) · `../../module-map.md` 2.2 (`domain-catalog`), 2.3 (rute katalog) · `../../context-map.md` 3 (kontrak Katalog), 4 (event `ProdukDiubah`) · `../../sad.md` 8.4 (unggahan) · `../SPEC-010-categories/` (pola `domain-catalog`, kategori) · `../SPEC-006-admin-access/` (izin, `admin_route`) · `../SPEC-005-api-foundation/` (format error, OpenAPI).

**Bergantung pada:** SPEC-010 (kategori, `Catalog`, pola use case dan kunci penasihat), SPEC-002 (`ProductId`, `VariantId`, `Rupiah`, `Clock`, `ValidationError`), SPEC-004 (`write_event`), SPEC-005 (`ApiError`, `ApiJson`, OpenAPI, Doc_Lint), SPEC-006 (`admin_route`, `ProductsRead`, `ProductsWrite`).

**Di luar ruang lingkup:** stok, reservasi, dan kolom "tersedia" di respons publik (SPEC-012; Katalog memanggil `Inventori::init_stock` saat varian dibuat, dan hook itu ditambahkan SPEC-012); pencarian teks, filter harga, dan `GET /search` (SPEC-013); aksi massal `POST /admin/products/bulk` (SPEC-014); layar admin dan halaman toko serta konfigurasi `next/image` (SPEC-014, SPEC-013); bukti transfer pembayaran (SPEC-024, memakai `file-store` yang sama); riwayat slug dan pengalihan 301 (1.x); diskon per produk, harga coret, dan harga bertingkat; produk digital; terjemahan; editor teks kaya (deskripsi berupa teks polos); gambar per varian (gambar milik produk, bukan varian).

## Glossary

- **Product**: barang yang dijual, milik tepat satu Category, memiliki satu atau lebih Variant dan nol sampai sepuluh gambar.
- **Variant**: kombinasi pilihan sebuah Product (mis. Ukuran M, Warna Hitam) dengan SKU, harga, dan berat sendiri; satuan yang dibeli dan distok.
- **Option_Name**: nama sumbu pilihan (mis. `Ukuran`, `Warna`); maksimal tiga per Product.
- **Option_Values**: pasangan nama pilihan dan nilainya untuk satu Variant (mis. `{Ukuran: M, Warna: Hitam}`); Product tanpa pilihan punya tepat satu Variant dengan Option_Values kosong.
- **Variant_Label**: teks tampilan Variant, nilai-nilai pilihan berurutan dipisah ` / ` (mis. `M / Hitam`), atau `Standar` bila tanpa pilihan.
- **SKU**: kode stok unik di seluruh toko, disimpan huruf besar.
- **Price_Range**: harga terendah dan tertinggi di antara Variant aktif sebuah Product.
- **Image**: gambar produk yang sudah divalidasi dan diproses ulang (metadata dibuang, ukuran dibatasi).
- **Staged_Image**: Image yang sudah diunggah tetapi belum dilampirkan ke Product.
- **Image_Store**: penyimpanan berkas lokal di luar folder web (`/var/lib/shop/files`), lewat adaptor `FileStore`.
- **Visible_Product**: Product yang tampil di toko: aktif, punya paling sedikit satu Variant aktif, dan Category beserta induknya aktif.
- **Public_Product / Public_Product_Card**: bentuk Product yang dikirim ke toko (detail dan kartu daftar), tanpa data internal.

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci (WHEN, IF … THEN, WHILE, WHERE, THE … SHALL) dalam bahasa Inggris, isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Batas crate dan dependensi

**User Story:** Sebagai pengembang, saya ingin logika produk berdiri sendiri dan penyimpanan berkas dipakai ulang, agar bisa diuji murni dan tidak bocor ke konteks lain.

#### Acceptance Criteria
1. THE `domain-catalog` SHALL bergantung hanya pada `shared-kernel`, `outbox`, dan `file-store` di antara crate workspace, dan SHALL memiliki hanya tabel berawalan `catalog_`.
2. THE crate `file-store` SHALL bergantung hanya pada `shared-kernel` dan menyediakan antarmuka `FileStore` (simpan, baca, hapus, daftar berkas) dengan adaptor sistem berkas lokal dan adaptor memori untuk uji.
3. THE aturan produk, varian, slug, harga, urutan gambar, dan validasi serta pemrosesan gambar (byte masuk, byte keluar) SHALL berupa fungsi murni di `domain/` tanpa `sqlx`, `axum`, atau akses berkas.
4. THE crate SHALL tidak mencatat data selain id (produk, varian, gambar) dan nama pelaku di log; nama produk, SKU, dan nama berkas asli yang dimasukkan pengguna SHALL tidak dipakai sebagai kunci pesan log.
5. THE semua item `pub` SHALL memiliki komentar `///` dan fungsi yang bisa gagal SHALL memiliki bagian `# Errors`.

### Requirement 2 — Model produk dan invarian

**User Story:** Sebagai pemilik toko, saya ingin menyimpan produk dengan keterangan yang jelas, agar pembeli yakin sebelum membeli.

#### Acceptance Criteria
1. THE Product SHALL memiliki: `id` (UUID v7), `category_id`, `name`, `slug`, `description` (opsional), `active`, `price_min` dan `price_max` (turunan, Requirement 5), `created_at`, dan `updated_at`.
2. THE `name` SHALL dipangkas spasi di tepi, dinormalisasi NFC, berisi 1 sampai 120 titik kode, dan tidak memuat karakter kontrol; IF tidak memenuhi THEN sistem SHALL menolak dengan kesalahan kolom `name`.
3. THE `description` SHALL berupa teks polos paling banyak 5.000 titik kode tanpa karakter kontrol selain baris baru; THE sistem SHALL tidak menafsirkan atau menyaring HTML (teks disajikan apa adanya dan di-escape oleh penampil).
4. THE `category_id` SHALL wajib dan menunjuk Category yang ada (aktif atau tidak); IF tidak ada THEN sistem SHALL menolak dengan kesalahan kolom `category_id` (422).
5. THE Product baru SHALL aktif secara bawaan kecuali dinyatakan lain.
6. THE jumlah Product SHALL tidak dibatasi aplikasi, dan jumlah Variant per Product SHALL paling banyak 100.

### Requirement 3 — Slug produk

**User Story:** Sebagai pemilik toko, saya ingin alamat halaman produk yang rapi dan stabil, agar mudah dibagikan.

#### Acceptance Criteria
1. WHEN sebuah Product dibuat tanpa `slug`, THE sistem SHALL membuatnya dari `name` dengan aturan `slugify` SPEC-010 (hasil kosong menjadi `produk`).
2. IF slug yang dibuat sudah dipakai THEN sistem SHALL menambahkan akhiran `-2`, `-3`, dan seterusnya sampai unik.
3. WHEN `slug` diberikan eksplisit, THE sistem SHALL menerimanya hanya bila cocok pola `^[a-z0-9]+(-[a-z0-9]+)*$` dengan panjang 1 sampai 80, dan IF sudah dipakai Product lain THEN SHALL menolak dengan 409 `PRODUCT_SLUG_TAKEN` tanpa menambah akhiran.
4. THE slug Product SHALL unik di seluruh Product dan tidak bergantung pada Category; slug Product dan slug Category berada di ruang nama terpisah.
5. WHEN `name` diubah, THE sistem SHALL tidak mengubah `slug` secara otomatis.

### Requirement 4 — Varian dan pilihan

**User Story:** Sebagai pemilik toko, saya ingin satu produk punya beberapa ukuran atau warna dengan harga masing-masing, agar pembeli memilih sesuai kebutuhan.

#### Acceptance Criteria
1. THE Product SHALL memiliki paling sedikit 1 dan paling banyak 100 Variant; IF kosong atau lebih THEN sistem SHALL menolak dengan kesalahan kolom `variants` (422).
2. THE Option_Values tiap Variant SHALL memiliki 0 sampai 3 pasangan; nama pilihan SHALL 1 sampai 30 titik kode dan nilai SHALL 1 sampai 40 titik kode, dipangkas dan dinormalisasi NFC, tanpa karakter kontrol; nama pilihan SHALL unik per Variant tanpa membedakan huruf besar-kecil.
3. THE seluruh Variant sebuah Product SHALL memakai himpunan Option_Name yang sama persis; IF berbeda THEN sistem SHALL menolak dengan kesalahan kolom `variants[i].options` (422).
4. THE kombinasi Option_Values SHALL unik di antara Variant satu Product tanpa membedakan huruf besar-kecil; Product tanpa pilihan SHALL memiliki tepat satu Variant; IF melanggar THEN sistem SHALL menolak dengan 422 pada kolom terkait.
5. THE tiap Variant SHALL memiliki: `id`, `sku`, `option_values`, `label` (Variant_Label turunan), `price` (`Rupiah`, bilangan bulat lebih dari 0 dan tidak melebihi batas `Rupiah`), `weight_gram` (bilangan bulat 1 sampai 100.000), `active`, `position`, `created_at`, dan `updated_at`.
6. THE SKU SHALL cocok pola `^[A-Z0-9][A-Z0-9._-]{0,39}$` setelah diubah ke huruf besar dan dipangkas, dan SHALL unik di seluruh Variant semua Product; IF sudah dipakai THEN sistem SHALL menolak dengan 409 `SKU_TAKEN` dengan daftar SKU yang bentrok di `details`.
7. WHEN `sku` suatu Variant baru tidak diberikan, THE sistem SHALL membuatnya dari slug Product (huruf besar, tanda hubung dipertahankan, dipotong 28 karakter) diikuti `-1`, `-2`, … sampai unik; THE pembuatan SHALL deterministik untuk masukan dan himpunan SKU terpakai yang sama.
8. WHEN sebuah Variant lama dipertahankan dalam pembaruan, THE `id` dan `sku`-nya SHALL tidak berubah kecuali `sku` diubah eksplisit.
9. THE Variant_Label SHALL dibentuk dari nilai pilihan sesuai urutan Option_Name pada Variant pertama (` / ` sebagai pemisah), atau `Standar` bila tanpa pilihan.
10. THE urutan tampil Variant SHALL mengikuti `position` (0, 1, 2, … tanpa lubang) yang ditentukan urutan dalam permintaan.

### Requirement 5 — Harga ringkasan dan Variant aktif

**User Story:** Sebagai pembeli, saya ingin melihat rentang harga di daftar produk, agar bisa membandingkan dengan cepat.

#### Acceptance Criteria
1. THE `price_min` dan `price_max` Product SHALL sama dengan harga terendah dan tertinggi di antara Variant aktif, dan SHALL kosong (`null`) bila tidak ada Variant aktif.
2. WHEN Variant ditambah, diubah (harga atau `active`), atau dihapus, THE `price_min` dan `price_max` SHALL dihitung ulang dalam transaksi yang sama dengan perubahan itu.
3. THE Product SHALL boleh berstatus aktif tanpa Variant aktif, tetapi SHALL bukan Visible_Product.
4. THE semua perhitungan harga SHALL memakai `Rupiah` bilangan bulat tanpa pecahan atau kehilangan presisi.

### Requirement 6 — Unggahan gambar yang aman

**User Story:** Sebagai admin, saya ingin mengunggah foto produk dengan cepat, dan sebagai pemilik, saya ingin unggahan tidak bisa dipakai menyerang server.

#### Acceptance Criteria
1. WHEN gambar diunggah, THE sistem SHALL menentukan tipenya dari isi berkas (byte awal), menerima hanya JPEG, PNG, dan WebP, dan SHALL mengabaikan nama berkas dan header `Content-Type` yang dikirim klien.
2. IF tipe tidak didukung, berkas rusak, atau tidak bisa didekode THEN sistem SHALL menolak dengan 422 `IMAGE_INVALID` dengan pesan yang jelas, tanpa menyimpan apa pun.
3. IF ukuran berkas melebihi 5 MB THEN sistem SHALL menolak dengan 413 `PAYLOAD_TOO_LARGE` sebelum menyimpan, dan IF dimensi atau jumlah piksel hasil baca header melebihi 4.000 piksel per sisi atau 12 juta piksel THEN sistem SHALL menolak dengan 422 `IMAGE_INVALID` sebelum mendekode seluruh piksel.
4. THE sistem SHALL mendekode lalu menyandikan ulang gambar sehingga seluruh metadata (EXIF, GPS, profil tertanam, komentar) hilang; orientasi EXIF SHALL diterapkan ke piksel lebih dulu; sisi terpanjang SHALL dikecilkan ke paling banyak 2.000 piksel tanpa membesarkan gambar yang lebih kecil.
5. THE keluaran SHALL berformat JPEG (kualitas 85) untuk gambar tanpa transparansi dan PNG untuk gambar dengan transparansi; WebP dan AVIF untuk pembeli dihasilkan `next/image` saat disajikan (SPEC-013).
6. THE berkas tersimpan SHALL bernama acak (id gambar UUID v7 ditambah ekstensi dari tipe keluaran) di Image_Store di luar folder web, dengan izin yang tidak bisa dieksekusi; nama berkas asli SHALL tidak disimpan.
7. THE pemrosesan gambar SHALL berjalan di luar penjadwal async (`spawn_blocking`) dan paling banyak satu pemrosesan berjalan sekaligus (menjaga RAM puncak sesuai Q-08); permintaan lain SHALL menunggu giliran dengan batas waktu 10 detik, lalu menerima 503 `SERVICE_OVERLOADED`.
8. WHEN unggahan berhasil, THE sistem SHALL membuat Staged_Image dan menjawab 201 dengan `id`, `url`, `width`, `height`, `bytes`, dan `content_type`.
9. THE unggahan SHALL memerlukan izin `ProductsWrite` dan token CSRF, dan SHALL dibatasi laju (SPEC-005).

### Requirement 7 — Gambar pada produk

**User Story:** Sebagai admin, saya ingin memilih urutan foto dan memberi teks alternatif, agar galeri rapi dan mudah diakses.

#### Acceptance Criteria
1. THE Product SHALL memiliki 0 sampai 10 gambar terurut; gambar pertama SHALL menjadi gambar utama (kartu daftar dan pratinjau).
2. WHEN Product dibuat atau diperbarui dengan `images` (daftar terurut berisi `id` dan `alt` opsional), THE sistem SHALL melampirkan Staged_Image yang disebut dan mengatur `position` 0, 1, 2, … sesuai urutan daftar.
3. IF sebuah id gambar tidak ada, atau sudah terlampir ke Product lain, atau daftar memuat id ganda atau lebih dari 10 gambar THEN sistem SHALL menolak dengan 422 pada kolom `images` tanpa mengubah apa pun.
4. THE `alt` SHALL paling banyak 125 titik kode tanpa karakter kontrol; WHEN kosong THE penampil SHALL memakai nama Product sebagai teks alternatif.
5. WHEN sebuah gambar dilepas dari daftar atau Product dihapus, THE baris gambar SHALL dihapus dalam transaksi yang sama, dan berkasnya SHALL dihapus oleh pembersihan (Requirement 7.6).
6. THE pekerja SHALL menjalankan pembersihan berkala yang (a) menghapus Staged_Image berusia lebih dari 24 jam dan (b) menghapus berkas di Image_Store yang tidak punya baris gambar dan berusia lebih dari 24 jam; THE pembersihan SHALL tidak pernah menghapus berkas yang masih dirujuk sebuah baris gambar.
7. THE pembersihan SHALL idempoten dan gagal-aman: IF penghapusan satu berkas gagal THEN sistem SHALL mencatat id (bukan nama berkas pengguna), melanjutkan berkas lain, dan mencoba lagi pada putaran berikutnya.

### Requirement 8 — Penyajian gambar

**User Story:** Sebagai pembeli, saya ingin foto produk tampil cepat, agar halaman terasa ringan.

#### Acceptance Criteria
1. THE `GET /media/images/{id}` (publik, `x-permission: public`) SHALL menyajikan berkas gambar yang terlampir ke sebuah Product (lihat 8.2) dengan `Content-Type` dari tipe tersimpan, `X-Content-Type-Options: nosniff`, `ETag`, dan `Cache-Control: public, max-age=31536000, immutable`.
2. THE endpoint SHALL menyajikan hanya gambar yang terlampir ke sebuah Product (apa pun statusnya aktif atau tidak, supaya pratinjau admin bekerja); Staged_Image SHALL hanya dapat diakses admin berizin `ProductsRead` lewat `GET /admin/uploads/images/{id}`.
3. THE `id` yang bukan UUID atau tidak ada SHALL menjawab 404 seragam; THE endpoint SHALL tidak menerima atau menulis cookie.
4. WHEN permintaan membawa `If-None-Match` yang cocok, THE sistem SHALL menjawab 304 tanpa badan.
5. THE `url` gambar di semua respons SHALL berupa jalur relatif `/api/v1/media/images/{id}` yang stabil selama gambar ada.

### Requirement 9 — Membuat dan memperbarui produk

**User Story:** Sebagai admin baru, saya ingin menambah produk lengkap dengan varian dan foto dalam beberapa menit, agar toko cepat terisi (Q-12).

#### Acceptance Criteria
1. WHEN Product dibuat, THE sistem SHALL menerima `name`, `category_id`, `slug?`, `description?`, `active?`, `variants` (minimal satu), dan `images?` dalam **satu permintaan** dan menyimpan seluruhnya secara atomik.
2. WHEN `PATCH` dikirim, THE sistem SHALL mengubah hanya kolom produk yang disertakan; `description` boleh `null` untuk mengosongkan.
3. WHERE `variants` disertakan pada `PATCH`, THE sistem SHALL memperlakukannya sebagai daftar lengkap: entri ber-`id` memperbarui Variant itu, entri tanpa `id` membuat Variant baru, dan Variant yang tidak disebut SHALL dihapus; IF ada `id` yang bukan milik Product itu THEN sistem SHALL menolak dengan 422 tanpa mengubah apa pun.
4. WHERE `images` disertakan pada `PATCH`, THE sistem SHALL memperlakukannya sebagai daftar lengkap sesuai Requirement 7.
5. WHEN `category_id` diubah, THE Product SHALL berpindah Category dalam transaksi yang sama.
6. THE seluruh pembuatan dan pembaruan SHALL berjalan dalam satu transaksi dengan satu kunci penasihat transaksi untuk semua penulisan produk, sehingga hasil akhir sama dengan salah satu urutan serial dan tidak ada deadlock; operasi baca SHALL tidak terhalang.
7. IF dua permintaan serentak memakai slug atau SKU yang sama THEN tepat satu SHALL berhasil dan yang lain SHALL menerima 409 (bukan 500).
8. WHEN sebuah Variant baru dibuat, THE sistem SHALL menyediakan titik panggil `init_stock(variant_id)` yang tidak melakukan apa pun sampai SPEC-012 mengisinya (kontrak `../../context-map.md` 3). _Catatan SPEC-012: titik panggil ini digantikan antarmuka `VariantLifecycle.variants_created`, yang kini mengisi stok awal 0 di transaksi yang sama._
9. THE operasi yang tidak mengubah apa pun (PATCH tanpa perubahan nilai) SHALL tidak menulis event dan tidak mengubah `updated_at`.

### Requirement 10 — Menghapus produk

**User Story:** Sebagai pemilik toko, saya ingin menghapus produk yang tidak dijual lagi, tanpa merusak pesanan lama.

#### Acceptance Criteria
1. WHEN Product dihapus, THE sistem SHALL menghapus Product, seluruh Variant, dan baris gambarnya secara permanen dalam satu transaksi.
2. THE pesanan lama SHALL tidak terpengaruh karena item pesanan menyalin data varian (`VariantSnapshot`, `../../domain-map.md` 3); THE tabel katalog SHALL tidak memiliki kunci asing dari konteks lain.
3. IF Product tidak ada THEN sistem SHALL menjawab 404 `NOT_FOUND`.
4. THE penghapusan SHALL menulis event `ProdukDiubah` (`deleted`) yang memuat ringkasan Product dan SKU Variant yang terhapus.
5. THE saran menonaktifkan produk sebagai alternatif SHALL ditampilkan layar admin (SPEC-014); WHEN SPEC-012, SPEC-020, atau SPEC-022 menambah konteks yang merujuk Variant, THE spec itu SHALL menambah penjaga penghapusan (mis. reservasi aktif) dan mengubah Requirement ini lewat prosedur perubahan. _Catatan SPEC-012: penjaga untuk reservasi `reserved` kini ada lewat `VariantLifecycle.variants_removing` (409 `VARIANT_IN_USE`)._

### Requirement 11 — API admin

**User Story:** Sebagai admin, saya ingin mengelola produk lewat API yang jelas dan terlindungi, agar layar admin kelak tinggal memakainya.

#### Acceptance Criteria
1. THE API SHALL menyediakan, semuanya di bawah `/api/v1` dan didaftarkan lewat `admin_route`:
   - `GET /admin/products` (`ProductsRead`): daftar berpaginasi kursor dengan `q?` (substring nama atau SKU, tanpa membedakan huruf), `category_id?` (termasuk subkategori bila kategori utama), `active?`, `limit?` (bawaan 25, maksimal 100), `cursor?`; urutan `updated_at` menurun lalu `id`;
   - `GET /admin/products/{id}` (`ProductsRead`): Product lengkap dengan Variant dan gambar;
   - `POST /admin/products` (`ProductsWrite`);
   - `PATCH /admin/products/{id}` (`ProductsWrite`);
   - `DELETE /admin/products/{id}` (`ProductsWrite`);
   - `POST /admin/uploads/images` (`ProductsWrite`, `multipart/form-data` dengan satu bagian `file`);
   - `GET /admin/uploads/images/{id}` (`ProductsRead`): metadata dan berkas Staged_Image.
2. THE badan JSON SHALL menolak kolom tak dikenal dan nilai berjenis salah dengan 422 lewat `ApiJson`, dan kesalahan kolom bersarang SHALL menyebut jalur lengkap (mis. `variants[2].price`); `PATCH` SHALL tidak mengubah kolom yang tidak disertakan.
3. THE respons pembuatan SHALL 201 dengan Product lengkap dan header `Location`; pembaruan 200 dengan Product lengkap; penghapusan 204.
4. THE peran Staf (hanya `ProductsRead`) SHALL dapat memanggil `GET` dan SHALL ditolak 403 `FORBIDDEN` pada operasi tulis; permintaan tanpa Session SHALL ditolak 401.
5. THE `id` pada jalur yang bukan UUID SHALL menghasilkan 422 (bukan 500) lewat `ApiPath`; `cursor` yang tidak sah SHALL menghasilkan 422 pada kolom `cursor`.
6. THE respons admin SHALL memuat untuk tiap Variant: `id`, `sku`, `options`, `label`, `price`, `weight_gram`, `active`, `position`; dan untuk tiap gambar: `id`, `url`, `alt`, `position`, `width`, `height`.
7. THE semua endpoint SHALL terdokumentasi di OpenAPI dengan contoh, `x-permission`, dan respons error, dan lolos Doc_Lint; THE rute unggahan SHALL mendeklarasikan batas badan sendiri (5 MB ditambah ruang bagian multipart) tanpa melonggarkan batas rute lain.

### Requirement 12 — API publik untuk toko

**User Story:** Sebagai pembeli, saya ingin melihat produk per kategori dan detail lengkap, agar saya bisa memilih dan membeli (US-02).

#### Acceptance Criteria
1. THE `GET /products` (publik) SHALL mengembalikan Public_Product_Card dari Visible_Product dengan filter `category` (slug; kategori utama mencakup produk subkategori aktifnya), `sort` (`newest` bawaan, `price_asc`, `price_desc`), `limit` (bawaan 24, maksimal 60), dan `cursor`, beserta `next_cursor`.
2. THE Public_Product_Card SHALL memuat hanya `id`, `name`, `slug`, `price_min`, `price_max`, `image` (gambar utama: `url`, `alt`, `width`, `height`, atau `null`), dan `category` (`name`, `slug`).
3. THE urutan SHALL deterministik dengan kunci urut (`created_at` menurun atau `price_min`, lalu `id`) sehingga paginasi kursor tidak melewatkan atau mengulang produk bila data tidak berubah; `cursor` bersifat buram dan IF tidak sah THEN sistem SHALL menjawab 422 pada kolom `cursor`.
4. THE `GET /products/{slug}` SHALL mengembalikan Public_Product: `id`, `name`, `slug`, `description`, `price_min`, `price_max`, `images` (terurut), `options` (nama pilihan dan daftar nilai berurutan kemunculan), `variants` aktif terurut (`id`, `label`, `options`, `price`), `category` beserta `ancestors` untuk jejak navigasi; slug tidak ada atau bukan Visible_Product SHALL menjawab 404 `NOT_FOUND` sama persis.
5. THE respons publik SHALL tidak memuat `active`, SKU, `weight_gram`, `position`, tanggal, atau data internal lain, dan SHALL tidak memuat Variant tidak aktif.
6. THE slug pada jalur yang tidak sesuai pola SHALL menjawab 404 (bukan 422).
7. WHEN Category atau induknya dinonaktifkan, THE Product di dalamnya SHALL otomatis menghilang dari API publik tanpa mengubah `active` Product, dan SHALL muncul kembali saat Category diaktifkan.
8. THE endpoint SHALL tidak memerlukan Session dan SHALL tidak menerima atau menulis cookie; header `Cache-Control` SHALL tetap bawaan API (`no-store`) dan penyimpanan sementara dilakukan Next.js (SPEC-013, `revalidate` 60 detik per slug).

### Requirement 13 — Event audit

**User Story:** Sebagai Pemilik, saya ingin perubahan produk, terutama harga, tercatat, agar saya tahu siapa mengubah apa.

#### Acceptance Criteria
1. WHEN Product dibuat, diubah, atau dihapus, THE sistem SHALL menulis event `ProdukDiubah` (versi 1) ke outbox dalam transaksi yang sama dengan perubahan, dengan aktor berjenis admin.
2. THE payload SHALL memuat `product_id`, `action` (`created`, `updated`, `deleted`), `changes` berisi pasangan `[sebelum, sesudah]` untuk kolom produk yang berubah (`name`, `slug`, `description`, `category_id`, `active`), `variants` berisi catatan per Variant (`added`, `removed`, atau `changed` dengan `sku` dan pasangan `[sebelum, sesudah]` untuk `price`, `weight_gram`, `active`, `sku`, `options`), dan `images` berisi pasangan daftar id gambar sebelum dan sesudah bila berubah.
3. THE perubahan harga SHALL selalu muncul eksplisit di payload (sebagai `variants[].changes.price`) agar Audit dapat menandainya.
4. THE payload SHALL tidak memuat data pribadi.
5. IF penulisan event gagal THEN seluruh perubahan SHALL dibatalkan.
6. WHERE Next.js perlu menyegarkan cache halaman produk, THE event ini SHALL menjadi pemicu revalidasi (SAD 8.8; dikerjakan SPEC-013).

### Requirement 14 — Migrasi, kunci asing, dan konkurensi

**User Story:** Sebagai pengembang, saya ingin skema yang menjaga aturan di tingkat basis data, agar data tidak rusak walau kode punya celah.

#### Acceptance Criteria
1. THE migrasi SHALL membuat tabel `catalog_products`, `catalog_variants`, dan `catalog_images` dengan batasan `CHECK` (panjang, pola, harga lebih dari 0, berat, `position`), indeks unik pada `slug` Product dan pada `sku` Variant, indeks unik kombinasi opsi per produk, dan SHALL lolos `gate-migrations`.
2. THE `catalog_products.category_id` SHALL `REFERENCES catalog_categories (id) ON DELETE RESTRICT`; THE penghapusan Category yang masih dipakai Product SHALL ditolak basis data dan dipetakan repositori kategori ke 409 `CATEGORY_NOT_EMPTY` (uji TC-118 diperluas dengan kasus produk).
3. THE `catalog_variants.product_id` dan `catalog_images.product_id` SHALL `REFERENCES catalog_products (id) ON DELETE CASCADE`; baris Staged_Image SHALL memiliki `product_id` kosong.
4. THE basis data SHALL menolak Variant dengan SKU tidak berpola atau bukan huruf besar, harga nol atau negatif, dan Product dengan `price_min > price_max`, sebagai pengaman selain pemeriksaan aplikasi.
5. THE migrasi SHALL murni penambahan (expand) dan kompatibel mundur.
6. IF sebuah Category dihapus bersamaan dengan pembuatan Product di Category itu THEN tepat salah satu SHALL berhasil dan yang lain SHALL menerima 409 (hapus) atau 422 kolom `category_id` (buat), bukan 500.

### Requirement 15 — Kualitas

**User Story:** Sebagai Neppo, saya ingin aturan harga, varian, dan gambar terbukti benar, agar tidak ada kejutan saat pesanan dibuat.

#### Acceptance Criteria
1. THE aturan murni (slug produk, SKU, varian, harga ringkasan, urutan gambar, validasi dan pemrosesan gambar, kursor) SHALL diuji dengan `proptest` terhadap model referensi sederhana atau sifat universal, dan operasi basis data SHALL diuji dengan PostgreSQL sungguhan (`#[sqlx::test]`) memakai `ManualClock` dan adaptor memori `FileStore`.
2. THE uji unggahan SHALL mencakup korpus berkas nakal: bukan gambar yang berekstensi `.jpg`, polyglot (gambar sah dengan data tambahan), SVG, GIF, gambar ber-EXIF/GPS, `Content-Type` palsu, bom dekompresi (header berukuran sangat besar), berkas terpotong, dan berkas 0 byte (TC-007).
3. THE cakupan baris `domain-catalog` SHALL tidak kurang dari 90 % dan skor mutasi modul `domain/` (produk, varian, harga, gambar) SHALL tidak kurang dari 80 %; cakupan baris crate `file-store` SHALL tidak kurang dari 90 %.
4. THE `backend/openapi.json` dan klien TypeScript SHALL diregenerasi dan lolos `gate-openapi`.
5. THE uji otorisasi per peran (SPEC-006 TC-085) SHALL mencakup semua rute `/admin/products` dan `/admin/uploads` secara otomatis.
6. THE uji arsitektur SHALL lolos: `domain-catalog` hanya memakai tabel `catalog_` dan hanya bergantung pada crate yang diizinkan; `file-store` hanya bergantung pada `shared-kernel`.
7. THE puncak RAM proses API saat memproses gambar 12 juta piksel SHALL diukur dan tidak melebihi anggaran Q-08 (80 MB puncak) ditambah ruang yang disepakati pada keputusan terbuka nomor 3 di `design.md`.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-21 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-21 | Disetujui Neppo | Neppo |
