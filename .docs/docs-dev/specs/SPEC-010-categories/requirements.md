# Requirements Document — SPEC-010 Kategori

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-21 | Neppo | Disetujui |

## Introduction

Spec ini membuka tahap 2 (Katalog) dengan bagian yang paling mandiri: **kategori produk**. Isinya model kategori berhierarki dua tingkat (kategori dan subkategori), aturan slug, urutan tampil, status aktif, penghapusan yang aman, API admin untuk mengelolanya (izin `Products*`), API publik untuk toko (pohon kategori dan halaman satu kategori), dan event audit. Produk, varian, dan gambar menyusul di SPEC-011; layar admin di SPEC-014; halaman toko di SPEC-013.

Rujukan: FR-001, FR-030 · US-01, US-20 · `../../domain-map.md` 4 (agregat `Kategori`) · `../../module-map.md` 2.2 (`domain-catalog`), 2.3 (rute katalog) · `../../context-map.md` 4 (katalog event) · `../../sad.md` 8.2 (urutan kunci), 8.3 (format error) · `../SPEC-006-admin-access/` (izin, `admin_route`) · `../SPEC-005-api-foundation/` (format error, OpenAPI).

**Bergantung pada:** SPEC-002 (`CategoryId`, `Clock`, `ValidationError`), SPEC-004 (`write_event`), SPEC-005 (`ApiError`, `ApiJson`, OpenAPI, Doc_Lint), SPEC-006 (`admin_route`, izin `ProductsRead` dan `ProductsWrite`, `Principal`).

**Di luar ruang lingkup:** produk, varian, harga, gambar, pencarian (SPEC-011, SPEC-013); jumlah produk per kategori dan larangan hapus karena ada produk dari sisi produk (aturan ditegakkan di sini lewat kunci asing yang ditambahkan SPEC-011, lihat Requirement 7.3); layar admin dan halaman toko (SPEC-014, SPEC-013); gambar atau ikon kategori; riwayat slug dan pengalihan 301 (1.x); terjemahan nama kategori.

## Glossary

- **Category**: satu kategori produk; bisa berupa kategori utama (tanpa induk) atau subkategori (punya induk).
- **Category_Tree**: kumpulan Category berikut hubungan induk-anak dan urutannya.
- **Slug**: pengenal URL kategori, huruf kecil dan angka dipisah tanda hubung, unik di seluruh toko.
- **Position**: nomor urut Category di antara saudaranya (induk yang sama), mulai 0.
- **Active**: status tampil di toko; Category tidak aktif tidak tampil di toko beserta seluruh turunannya.
- **Sibling**: Category lain dengan induk yang sama (atau sama-sama kategori utama).
- **Depth**: tingkat Category: 1 untuk kategori utama, 2 untuk subkategori. Maksimal 2.
- **Public_Category**: bentuk Category yang dikirim ke toko (tanpa data internal).

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci (WHEN, IF … THEN, WHILE, WHERE, THE … SHALL) dalam bahasa Inggris, isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Batas crate dan dependensi

**User Story:** Sebagai pengembang, saya ingin logika kategori berdiri sendiri di crate katalog, agar bisa diuji murni dan tidak bocor ke konteks lain.

#### Acceptance Criteria
1. THE `domain-catalog` SHALL bergantung hanya pada `shared-kernel` dan `outbox` di antara crate workspace, dan SHALL memiliki hanya tabel berawalan `catalog_`.
2. THE aturan hierarki, slug, dan urutan SHALL berupa fungsi murni di `domain/` tanpa `sqlx`, `axum`, atau I/O.
3. THE crate SHALL tidak mencatat data selain id kategori dan nama pelaku di log; nama kategori yang dimasukkan pengguna SHALL tidak dipakai sebagai kunci pesan log.
4. THE semua item `pub` SHALL memiliki komentar `///` dan fungsi yang bisa gagal SHALL memiliki bagian `# Errors`.

### Requirement 2 — Model kategori dan invarian

**User Story:** Sebagai pemilik toko, saya ingin mengelompokkan produk dalam kategori yang rapi, agar pembeli mudah menemukan barang.

#### Acceptance Criteria
1. THE Category SHALL memiliki: `id` (UUID v7), `name`, `slug`, `description` (opsional), `parent_id` (opsional), `position`, `active`, `created_at`, dan `updated_at`.
2. THE `name` SHALL dipangkas spasi di tepi, dinormalisasi NFC, berisi 1 sampai 80 titik kode, dan tidak memuat karakter kontrol; IF tidak memenuhi THEN sistem SHALL menolak dengan kesalahan kolom `name`.
3. THE `description` SHALL, bila diisi, berisi paling banyak 500 titik kode tanpa karakter kontrol selain baris baru.
4. THE nama SHALL unik di antara Sibling tanpa membedakan huruf besar-kecil; IF melanggar THEN sistem SHALL menolak dengan 409 `CATEGORY_NAME_TAKEN`.
5. THE jumlah seluruh Category SHALL paling banyak 500; IF batas tercapai THEN pembuatan SHALL ditolak dengan 409 `CATEGORY_LIMIT_REACHED`.
6. THE Category baru SHALL aktif secara bawaan kecuali dinyatakan lain.

### Requirement 3 — Slug

**User Story:** Sebagai pemilik toko, saya ingin alamat halaman kategori yang rapi dan stabil, agar mudah dibagikan dan dikenali mesin pencari.

#### Acceptance Criteria
1. WHEN sebuah Category dibuat tanpa `slug`, THE sistem SHALL membuat slug dari `name`: huruf kecil, huruf beraksen diubah ke huruf dasar (mis. `é` menjadi `e`), kata dipisah satu tanda hubung, karakter selain `a-z` dan `0-9` dibuang, dipotong di 80 karakter tanpa tanda hubung di tepi; hasil kosong SHALL menjadi `kategori`.
2. IF slug yang dibuat sudah dipakai THEN sistem SHALL menambahkan akhiran `-2`, `-3`, dan seterusnya sampai unik.
3. WHEN `slug` diberikan eksplisit, THE sistem SHALL menerimanya hanya bila cocok pola `^[a-z0-9]+(-[a-z0-9]+)*$` dengan panjang 1 sampai 80, dan IF sudah dipakai Category lain THEN SHALL menolak dengan 409 `CATEGORY_SLUG_TAKEN` tanpa menambah akhiran.
4. THE slug SHALL unik di seluruh toko, tidak bergantung pada induk.
5. WHEN `name` diubah, THE sistem SHALL tidak mengubah `slug` secara otomatis.
6. THE pembuatan slug SHALL deterministik: masukan yang sama dan himpunan slug terpakai yang sama selalu menghasilkan keluaran yang sama.

### Requirement 4 — Hierarki

**User Story:** Sebagai pemilik toko, saya ingin membuat subkategori, agar katalog besar tetap tertata tanpa menjadi rumit.

#### Acceptance Criteria
1. THE Category_Tree SHALL memiliki paling banyak dua tingkat (Depth ≤ 2); Category yang punya induk SHALL tidak boleh menjadi induk Category lain.
2. IF `parent_id` menunjuk Category yang tidak ada THEN sistem SHALL menolak dengan kesalahan kolom `parent_id` (422).
3. IF `parent_id` menunjuk Category yang sudah berinduk, atau menunjuk dirinya sendiri, THEN sistem SHALL menolak dengan 409 `CATEGORY_PARENT_INVALID`.
4. IF memindahkan Category yang masih punya anak ke bawah induk lain THEN sistem SHALL menolak dengan 409 `CATEGORY_PARENT_INVALID`.
5. WHEN sebuah subkategori dijadikan kategori utama (`parent_id` dikosongkan), THE sistem SHALL menempatkannya di urutan terakhir kategori utama.
6. THE perubahan induk SHALL atomik: tidak ada keadaan antara yang terlihat oleh pembaca lain.

### Requirement 5 — Urutan tampil

**User Story:** Sebagai pemilik toko, saya ingin mengatur urutan kategori, agar yang terpenting tampil paling depan.

#### Acceptance Criteria
1. THE Category baru SHALL ditempatkan di urutan terakhir di antara Sibling-nya.
2. THE sistem SHALL menyediakan operasi mengatur ulang urutan untuk satu induk dengan menerima daftar lengkap id anak dalam urutan yang diinginkan; IF daftar tidak memuat tepat himpunan anak induk itu (kurang, lebih, atau ganda) THEN sistem SHALL menolak dengan 422 tanpa mengubah apa pun.
3. WHEN pengaturan ulang berhasil, THE `position` Sibling SHALL menjadi 0, 1, 2, … sesuai urutan daftar.
4. THE urutan tampil SHALL diurutkan menurut `position`, lalu `name` (tanpa membedakan huruf besar-kecil), lalu `id`, sehingga tetap deterministik walau `position` sama.
5. WHEN sebuah Category dihapus atau dipindah, THE `position` Sibling yang tersisa SHALL dirapatkan kembali menjadi 0, 1, 2, …

### Requirement 6 — Status aktif

**User Story:** Sebagai pemilik toko, saya ingin menyembunyikan kategori sementara tanpa menghapusnya, agar bisa disiapkan sebelum dibuka.

#### Acceptance Criteria
1. WHEN `active` bernilai salah, THE Category itu dan seluruh turunannya SHALL tidak muncul di API publik, walaupun turunannya sendiri `active` benar.
2. THE API admin SHALL selalu menampilkan semua Category beserta nilai `active` masing-masing.
3. THE `GET /categories/{slug}` untuk Category yang tidak aktif atau yang induknya tidak aktif SHALL menjawab 404 `NOT_FOUND`, sama persis dengan slug yang tidak ada.
4. WHEN `active` suatu induk diubah, THE nilai `active` anak-anaknya SHALL tidak ikut diubah.

### Requirement 7 — Penghapusan yang aman

**User Story:** Sebagai pemilik toko, saya ingin sistem mencegah saya tak sengaja menghapus kategori yang masih dipakai, agar produk tidak hilang dari toko.

#### Acceptance Criteria
1. THE penghapusan SHALL menghapus baris kategori secara permanen.
2. IF Category masih punya anak THEN sistem SHALL menolak dengan 409 `CATEGORY_NOT_EMPTY` dan pesan yang menyarankan memindahkan atau menghapus subkategori lebih dulu.
3. IF Category masih dipakai produk THEN sistem SHALL menolak dengan 409 `CATEGORY_NOT_EMPTY`; aturan ini ditegakkan oleh kunci asing `ON DELETE RESTRICT` yang ditambahkan SPEC-011, dan repositori SHALL memetakan pelanggarannya ke kode yang sama.
4. IF Category tidak ada THEN sistem SHALL menjawab 404 `NOT_FOUND`.
5. THE pesan penolakan SHALL menyarankan menonaktifkan kategori sebagai alternatif.

### Requirement 8 — API admin

**User Story:** Sebagai admin, saya ingin mengelola kategori lewat API yang jelas dan terlindungi, agar layar admin kelak tinggal memakainya.

#### Acceptance Criteria
1. THE API SHALL menyediakan, semuanya di bawah `/api/v1` dan didaftarkan lewat `admin_route`:
   - `GET /admin/categories` (izin `ProductsRead`): seluruh Category sebagai daftar datar terurut (induk lebih dulu, lalu urutan tampil), dengan `children_count`;
   - `GET /admin/categories/{id}` (izin `ProductsRead`);
   - `POST /admin/categories` (izin `ProductsWrite`): `name`, `slug?`, `description?`, `parent_id?`, `active?`;
   - `PATCH /admin/categories/{id}` (izin `ProductsWrite`): `name?`, `slug?`, `description?` (boleh `null` untuk mengosongkan), `parent_id?` (boleh `null` untuk menjadikan kategori utama), `active?`;
   - `PUT /admin/categories/order` (izin `ProductsWrite`): `parent_id` (boleh `null`) dan `ids` terurut;
   - `DELETE /admin/categories/{id}` (izin `ProductsWrite`).
2. THE badan masukan SHALL menolak kolom tak dikenal dan nilai berjenis salah dengan 422 lewat `ApiJson`, dan `PATCH` SHALL tidak mengubah kolom yang tidak disertakan.
3. THE respons pembuatan SHALL 201 dengan Category lengkap dan header `Location`; pembaruan 200 dengan Category lengkap; penghapusan 204.
4. THE peran Staf (hanya `ProductsRead`) SHALL dapat memanggil `GET` dan SHALL ditolak 403 `FORBIDDEN` pada operasi tulis; permintaan tanpa Session SHALL ditolak 401.
5. THE `id` pada jalur yang bukan UUID SHALL menghasilkan 422 (bukan 500) lewat `ApiPath`.
6. THE semua endpoint SHALL terdokumentasi di OpenAPI dengan contoh, `x-permission`, dan respons error, dan lolos Doc_Lint.

### Requirement 9 — API publik untuk toko

**User Story:** Sebagai pembeli, saya ingin menu kategori yang cepat dan benar, agar saya bisa menjelajah produk.

#### Acceptance Criteria
1. THE `GET /categories` (publik, `x-permission: public`) SHALL mengembalikan pohon Category aktif: kategori utama aktif terurut, masing-masing dengan `children` (subkategori aktif terurut), dalam satu respons tanpa paginasi.
2. THE Public_Category SHALL memuat hanya `id`, `name`, `slug`, `description`, dan `children`; SHALL tidak memuat `active`, `position`, `created_at`, atau data internal lain.
3. THE `GET /categories/{slug}` SHALL mengembalikan Public_Category beserta `ancestors` (induk, bila ada, untuk jejak navigasi) dan `children` aktif; slug tidak ada atau tidak tampil SHALL menjawab 404 `NOT_FOUND`.
4. THE slug pada jalur SHALL divalidasi sesuai pola Requirement 3.3; IF tidak sesuai THEN respons SHALL 404 (bukan 422), agar tidak membedakan "tidak valid" dan "tidak ada".
5. THE endpoint publik SHALL tidak memerlukan Session dan SHALL tidak menerima atau menulis cookie; header `Cache-Control` SHALL tetap bawaan API (`no-store`) dan penyimpanan sementara dilakukan oleh Next.js (SPEC-013).
6. THE respons SHALL tidak berubah urutannya antar-permintaan bila data tidak berubah.

### Requirement 10 — Event audit

**User Story:** Sebagai Pemilik, saya ingin perubahan kategori tercatat, agar saya tahu siapa mengubah apa.

#### Acceptance Criteria
1. WHEN sebuah Category dibuat, diubah, dipindah, diaktifkan atau dinonaktifkan, diurutkan ulang, atau dihapus, THE sistem SHALL menulis event `KategoriDiubah` (versi 1) ke outbox dalam transaksi yang sama dengan perubahan.
2. THE payload SHALL memuat `category_id`, `action` (`created`, `updated`, `moved`, `reordered`, `deleted`), dan `changes` berisi nilai sebelum dan sesudah untuk kolom yang berubah (`name`, `slug`, `description`, `parent_id`, `active`), dengan aktor berjenis admin.
3. THE pengaturan ulang urutan SHALL menghasilkan satu event `reordered` berisi `parent_id` dan urutan id baru, bukan satu event per kategori.
4. IF penulisan event gagal THEN seluruh perubahan SHALL dibatalkan.
5. THE operasi yang tidak mengubah apa pun (PATCH tanpa perubahan nilai) SHALL tidak menulis event.

### Requirement 11 — Migrasi dan konkurensi

**User Story:** Sebagai pengembang, saya ingin skema yang menjaga aturan di tingkat basis data dan aman terhadap permintaan serentak, agar data tidak rusak walau kode punya celah.

#### Acceptance Criteria
1. THE migrasi SHALL membuat tabel `catalog_categories` dengan batasan `CHECK` untuk panjang dan pola, kunci asing induk ke tabel yang sama (`ON DELETE RESTRICT`), indeks unik pada `slug`, dan indeks unik nama saudara tanpa membedakan huruf besar-kecil, dan SHALL lolos `gate-migrations`.
2. THE basis data SHALL menolak Category yang menjadi induk dirinya sendiri dan Category berinduk yang induknya juga berinduk lewat batasan atau pemicu, sebagai pengaman selain pemeriksaan aplikasi.
3. WHILE dua permintaan tulis kategori berjalan serentak, THE sistem SHALL menjalankannya berurutan dengan satu kunci penasihat transaksi (`pg_advisory_xact_lock`) per toko untuk semua operasi tulis kategori, sehingga hasil akhirnya sama dengan salah satu urutan serial dan tidak ada deadlock; operasi baca SHALL tidak terhalang.
4. IF dua permintaan serentak membuat slug atau nama saudara yang sama THEN tepat satu SHALL berhasil dan yang lain SHALL menerima 409 (bukan 500).
5. THE seluruh operasi tulis SHALL berjalan dalam satu transaksi.

### Requirement 12 — Kualitas

**User Story:** Sebagai Neppo, saya ingin aturan hierarki dan slug terbukti benar, agar fondasi katalog tidak menimbulkan kejutan saat produk ditambahkan.

#### Acceptance Criteria
1. THE aturan murni (slug, hierarki, urutan) SHALL diuji dengan `proptest` terhadap model referensi sederhana, dan operasi basis data SHALL diuji dengan PostgreSQL sungguhan (`#[sqlx::test]`) memakai `ManualClock`.
2. THE cakupan baris `domain-catalog` SHALL tidak kurang dari 90 % dan skor mutasi modul `domain/` (slug, hierarki, urutan) SHALL tidak kurang dari 80 %.
3. THE `backend/openapi.json` dan klien TypeScript SHALL diregenerasi dan lolos `gate-openapi`.
4. THE uji otorisasi per peran (SPEC-006 TC-085) SHALL mencakup semua rute `/admin/categories` secara otomatis.
5. THE uji arsitektur SHALL lolos: `domain-catalog` hanya memakai tabel `catalog_` dan hanya bergantung pada crate yang diizinkan.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-21 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-21 | Disetujui Neppo | Neppo |
