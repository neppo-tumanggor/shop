# Requirements Document — SPEC-013 Etalase Toko

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-25 | Neppo | Disetujui |

## Introduction

Spec ini membuat halaman toko yang pertama kali dilihat pembeli: **beranda**, **daftar kategori**, **halaman kategori** dengan urutan dan filter harga, **pencarian** dengan saran saat mengetik, dan **detail produk** dengan galeri, pilihan varian, harga, dan stok. Data produk, kategori, dan stok sudah tersedia dari SPEC-010 sampai SPEC-012; yang ditambah di backend hanya filter harga, pencarian, saran, dan daftar slug untuk peta situs.

Spec ini juga menyelesaikan tiga titipan spec sebelumnya: penyegaran cache toko saat produk, kategori, atau stok berubah (`../../sad.md` 8.8, SPEC-011 R13.6), kebijakan CSP halaman toko (SPEC-007 keputusan 4), serta gerbang CI `gate-lighthouse-bundle` dan `gate-k6`.

Rujukan: FR-001 sampai FR-004 · US-01, US-02 · Q-02 sampai Q-06, Q-13, Q-14 · TC-001, TC-002, TC-023 (tiga halaman pertama) · `../../ui-ux-design.md` 2, 3, 4.1, 5.1, 6 sampai 10 · `../../sad.md` 6.1, 8.8 · `../../module-map.md` 2.3, 3 · `../SPEC-007-frontend-foundation/` (UI_Kit, `apiGet`, Shell toko) · `../SPEC-010-categories/`, `../SPEC-011-products/`, `../SPEC-012-inventory/` (API publik) · `../SPEC-004-outbox/` (Consumer).

**Bergantung pada:** SPEC-004, SPEC-005, SPEC-007, SPEC-010, SPEC-011, SPEC-012. Semuanya sudah selesai.

**Di luar ruang lingkup:** keranjang, tombol "+ Keranjang", dan "Beli sekarang" (SPEC-020, SPEC-022); nama toko, banner, tema, dan produk unggulan dari pengaturan (SPEC-033); layar admin produk (SPEC-014); ulasan (SPEC-050); toleransi salah ketik, sinonim, dan pencarian di deskripsi; filter menurut atribut varian atau ketersediaan; jumlah total hasil; zum gambar layar penuh; analitik pengunjung; mode gelap; pemasangan Caddy (SPEC-040); batas laju per IP untuk rute publik (SPEC-043).

## Glossary

- **Storefront**: halaman toko Next.js di `app/(store)`, dirender di server.
- **Catalog_API**: rute publik katalog di `app-api` (`/products`, `/categories`, `/search`, `/sitemap`).
- **Product_Card**: kartu produk di daftar: gambar, nama, harga, dan tanda "Habis".
- **Listing**: grid Product_Card dengan urutan, filter, dan navigasi halaman (kategori atau hasil pencarian).
- **List_Params**: keadaan Listing yang tersimpan di alamat: `q`, `urut`, `min`, `max`, `lanjut`.
- **Search_Query**: kata kunci setelah dinormalisasi (Requirement 5.2).
- **Variant_Picker**: komponen klien pemilih varian di halaman detail.
- **Selected_Variant**: varian yang sedang dipilih; menentukan harga dan stok yang tampil.
- **Storefront_Cache**: cache halaman dan data Next.js untuk toko, bertanda (*tag*) `catalog`.
- **Cache_Refresher**: Consumer outbox di `app-worker` yang mengosongkan Storefront_Cache saat katalog berubah.
- **Visible_Product**: produk yang boleh tampil di toko (SPEC-011).

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci dalam bahasa Inggris, isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Beranda dan daftar kategori

**User Story:** Sebagai pembeli, saya ingin langsung melihat kategori dan produk terbaru, agar cepat mulai menjelajah (US-01).

#### Acceptance Criteria
1. THE beranda (`/`) SHALL menampilkan nama toko sebagai `h1`, kategori utama aktif menurut urutan admin, dan paling banyak 10 produk terbaru.
2. IF belum ada Visible_Product THEN beranda SHALL menampilkan keadaan kosong "Toko sedang disiapkan" dari SPEC-007, bukan kesalahan.
3. THE halaman `/kategori` SHALL menampilkan seluruh kategori aktif beserta subkategorinya sebagai tautan ke `/c/{slug}`.
4. WHILE lebar layar ≥ 1024 px, THE header SHALL menampilkan menu kategori yang bisa dipakai dengan keyboard; WHILE lebih sempit, kategori SHALL dapat dibuka dari laci (tablet) atau bilah bawah (ponsel).
5. THE navigasi SHALL hanya menampilkan tautan yang halamannya sudah ada; Keranjang dan Akun SHALL disembunyikan sampai SPEC-020 dan SPEC-030 menyalakannya.

### Requirement 2 — Halaman kategori

**User Story:** Sebagai pembeli, saya ingin melihat produk dalam satu kategori, agar pilihan saya terfokus (US-01, FR-001).

#### Acceptance Criteria
1. THE halaman `/c/{slug}` SHALL menampilkan nama dan deskripsi kategori, jejak navigasi, tautan subkategori aktif, dan Listing yang mencakup produk subkategori aktifnya.
2. IF slug tidak ada atau kategorinya tidak tampil THEN Storefront SHALL menjawab status 404 dengan halaman "tidak ditemukan".
3. THE Product_Card SHALL memuat gambar utama rasio 1:1, nama paling banyak 2 baris, harga (`Rp 50.000`, atau `Rp 50.000 – Rp 60.000` bila `price_min` dan `price_max` berbeda), dan SHALL seluruhnya menjadi satu tautan ke `/p/{slug}`.
4. IF `in_stock` salah THEN Product_Card SHALL menampilkan teks "Habis" dan tetap bisa dibuka; IF produk tidak punya gambar THEN gambar pengganti SHALL ditampilkan dengan ukuran sama.
5. THE grid SHALL berisi 2, 3, 4, dan 5 kolom pada ponsel, tablet, laptop, dan desktop.
6. IF kategori tidak punya produk THEN Listing SHALL menampilkan keadaan kosong dengan satu tautan ke halaman lain yang berguna.

### Requirement 3 — Urutan, filter harga, dan navigasi halaman

**User Story:** Sebagai pembeli, saya ingin mengurutkan dan menyaring menurut harga, agar menemukan barang sesuai anggaran (FR-002).

#### Acceptance Criteria
1. THE Listing SHALL menyediakan urutan Terbaru (bawaan kategori), Termurah, dan Termahal, serta filter harga terendah dan tertinggi.
2. THE seluruh List_Params SHALL tersimpan di alamat, sehingga alamat yang dibagikan, dimuat ulang, atau dibuka dengan tombol Kembali menghasilkan tampilan yang sama.
3. THE urutan, filter, pencarian, dan navigasi halaman SHALL tetap berfungsi tanpa JavaScript, kecuali pembungkus laci filter di ponsel yang menampilkan formulirnya langsung di halaman.
4. WHEN List_Params di alamat tidak sah (nilai bukan angka, negatif, urutan tidak dikenal), THE Storefront SHALL mengabaikan nilai itu; IF harga terendah lebih besar dari tertinggi THEN keduanya SHALL ditukar; Storefront SHALL tidak pernah menampilkan halaman kesalahan karena isi alamat.
5. THE Listing SHALL menampilkan 24 produk per halaman dengan tautan "Halaman berikutnya" bila masih ada, dan "Ke halaman pertama" bila bukan halaman pertama; IF kursor ditolak Catalog_API THEN Storefront SHALL mengalihkan ke halaman pertama dengan filter yang sama.
6. WHEN urutan atau filter diubah, THE Listing SHALL kembali ke halaman pertama.
7. IF filter tidak menghasilkan produk THEN Listing SHALL menampilkan "Tidak ada produk yang cocok" dengan tautan **Hapus filter**.

### Requirement 4 — Filter harga di Catalog_API

**User Story:** Sebagai pengembang toko, saya ingin API menyaring harga dengan benar untuk produk bervarian, agar hasilnya tidak menyesatkan.

#### Acceptance Criteria
1. THE `GET /products` SHALL menerima `price_min` dan `price_max` (rupiah bulat ≥ 0, keduanya opsional dan inklusif) dan hanya mengembalikan produk yang punya **sedikitnya satu varian aktif** dengan harga dalam rentang itu.
2. IF nilai bukan bilangan bulat, negatif, atau `price_min > price_max` THEN Catalog_API SHALL menjawab 422 pada kolom terkait.
3. THE paginasi kursor SHALL tetap tanpa duplikat dan tanpa celah pada setiap kombinasi filter dan urutan; tanpa filter harga, perilaku lama SHALL tidak berubah.

### Requirement 5 — Pencarian

**User Story:** Sebagai pembeli, saya ingin mencari dengan kata kunci, agar cepat menemukan barang yang sudah saya pikirkan (US-01, FR-002).

#### Acceptance Criteria
1. THE `GET /search` SHALL mengembalikan Visible_Product yang cocok dengan `q`, dengan bentuk respons sama seperti `GET /products`, dan menerima `category`, `price_min`, `price_max`, `sort`, `limit`, dan `cursor`.
2. THE Search_Query SHALL dibentuk dengan normalisasi NFKC, pemangkasan, penggabungan spasi, dan pemisahan menjadi kata unik tanpa membedakan huruf besar; IF panjangnya di luar 2 sampai 80 titik kode, memuat karakter kontrol, atau lebih dari 8 kata THEN Catalog_API SHALL menjawab 422 pada kolom `q`.
3. THE produk SHALL dianggap cocok bila **setiap** kata muncul sebagai bagian teks pada gabungan nama produk, nama kategorinya, dan nama kategori induknya; karakter `%`, `_`, dan `\` SHALL diperlakukan sebagai huruf biasa.
4. THE urutan bawaan (`relevance`) SHALL mendahulukan produk yang namanya diawali kata kunci, lalu yang semua katanya ada di nama, lalu sisanya; di dalam kelompok yang sama yang terbaru lebih dulu. Urutan `newest`, `price_asc`, dan `price_desc` SHALL juga tersedia.
5. THE halaman `/cari` SHALL menampilkan kolom pencarian berisi kata kunci, Listing hasil, dan judul yang memuat kata kunci; IF kata kunci kosong atau terlalu pendek THEN halaman SHALL menampilkan kolom pencarian dengan petunjuk dan tautan kategori, tanpa memanggil pencarian.
6. IF tidak ada hasil THEN halaman SHALL menampilkan "Tidak ada hasil untuk '…'" dengan tautan kategori.
7. THE kata kunci SHALL tidak dicatat di log aplikasi, dan SHALL ditampilkan hanya sebagai teks (tanpa penafsiran HTML).

### Requirement 6 — Saran saat mengetik

**User Story:** Sebagai pembeli, saya ingin melihat saran saat mengetik, agar bisa langsung ke produk yang saya cari.

#### Acceptance Criteria
1. THE `GET /search/suggestions` SHALL mengembalikan paling banyak 6 produk (`name`, `slug`) dan 3 kategori aktif (`name`, `slug`) dengan aturan cocok dan urutan yang sama seperti Requirement 5.
2. WHEN pembeli mengetik minimal 2 huruf dan berhenti 250 ms, THE kolom pencarian SHALL meminta saran; permintaan sebelumnya yang belum selesai SHALL dibatalkan dan jawaban yang terlambat SHALL tidak menimpa saran terbaru.
3. THE daftar saran SHALL mengikuti pola combobox WAI-ARIA: panah memilih, Enter membuka, Esc menutup, dan jumlah saran diumumkan ke pembaca layar.
4. IF permintaan saran gagal THEN kolom pencarian SHALL tetap berfungsi seperti biasa tanpa menampilkan kesalahan.

### Requirement 7 — Detail produk

**User Story:** Sebagai pembeli, saya ingin melihat foto, deskripsi, harga, dan stok, agar yakin sebelum membeli (US-02, FR-003).

#### Acceptance Criteria
1. THE halaman `/p/{slug}` SHALL menampilkan jejak navigasi, galeri, nama sebagai `h1`, harga dan stok Selected_Variant, pilihan varian, dan deskripsi teks polos dengan baris baru dipertahankan.
2. THE galeri SHALL dapat digeser pada layar sentuh, dipindah lewat gambar kecil dan keyboard, serta memakai teks alternatif gambar atau nama produk bila kosong; galeri SHALL tidak menggeser tata letak saat gambar dimuat.
3. IF slug tidak ada atau bukan Visible_Product THEN Storefront SHALL menjawab 404 seperti Requirement 2.2.
4. THE stok SHALL ditampilkan sebagai "Habis" (0), "Sisa N" (1 sampai 5), atau "Stok: N" (lebih dari 5), selalu dengan teks dan bukan hanya warna.
5. WHILE lebar layar < 1024 px, THE harga dan stok Selected_Variant SHALL tetap terlihat di bilah lengket bawah yang tidak menutupi isi atau bilah navigasi; WHILE ≥ 1024 px galeri SHALL di kiri dan informasi di kanan.
6. THE halaman SHALL menyediakan tempat untuk tombol beli dan membagikan Selected_Variant kepada tombol itu, tetapi SHALL tidak menampilkan tombol yang belum berfungsi.

### Requirement 8 — Pemilihan varian

**User Story:** Sebagai pembeli, saya ingin memilih ukuran dan warna lalu melihat harga dan stoknya, agar tidak salah beli (FR-004, TC-002).

#### Acceptance Criteria
1. WHEN halaman dibuka, THE Selected_Variant SHALL varian pertama yang stoknya ada; IF semua habis THEN varian pertama.
2. THE Variant_Picker SHALL menampilkan setiap pilihan (mis. Ukuran, Warna) sebagai kelompok radio berlabel dengan nilai menurut urutan dari Catalog_API; IF produk hanya punya satu varian tanpa pilihan THEN Variant_Picker SHALL tidak ditampilkan.
3. WHEN pembeli memilih sebuah nilai, THE Selected_Variant SHALL menjadi varian yang memuat nilai itu: kombinasi dengan pilihan lain yang sedang aktif bila ada; bila tidak ada, varian yang mempertahankan pilihan lain sebanyak mungkin, dengan yang stoknya ada didahulukan.
4. THE nilai yang kombinasinya habis atau tidak tersedia dengan pilihan lain SHALL ditandai secara visual dan untuk pembaca layar, namun tetap bisa dipilih.
5. WHEN Selected_Variant berubah, THE harga dan stok SHALL berubah seketika tanpa memanggil server dan SHALL diumumkan ke pembaca layar.
6. WHILE JavaScript belum aktif, THE halaman SHALL sudah menampilkan harga dan stok Selected_Variant awal beserta rentang harga produk.

### Requirement 9 — Gambar

**User Story:** Sebagai pembeli dengan ponsel, saya ingin gambar muncul cepat dan hemat kuota.

#### Acceptance Criteria
1. THE Storefront SHALL menyajikan gambar produk lewat `next/image` dalam format WebP dengan ukuran sesuai layar, dan hanya mengoptimalkan jalur `/api/v1/media/images/*`; sumber lain SHALL ditolak 400.
2. THE gambar terbesar di layar pertama SHALL dimuat lebih awal; gambar di bawahnya SHALL dimuat malas.
3. THE pengoptimalan SHALL bekerja di produksi tanpa bergantung pada Caddy, dan alamat internal API SHALL tidak muncul di HTML.
4. THE cache gambar di disk SHALL dibatasi 500 MB.

### Requirement 10 — Kesegaran data dan ketahanan

**User Story:** Sebagai pemilik toko, saya ingin perubahan harga dan stok segera tampil, dan toko tetap bisa dibuka saat ada gangguan singkat.

#### Acceptance Criteria
1. THE Storefront_Cache SHALL menyimpan halaman detail, pohon kategori, beranda, dan halaman pertama kategori tanpa filter harga selama 60 detik; hasil pencarian, saran, filter harga, dan halaman lanjutan SHALL tidak disimpan.
2. WHEN event `ProdukDiubah`, `KategoriDiubah`, `StokDiubah`, atau `StokMenipis` diproses, THE Cache_Refresher SHALL mengosongkan Storefront_Cache sehingga kunjungan berikutnya memakai data baru, termasuk halaman yang sebelumnya 404; selang dari perubahan sampai tampil SHALL paling lama 5 detik pada keadaan normal.
3. THE titik masuk pengosongan cache SHALL hanya menerima permintaan dengan rahasia bersama yang benar (dibandingkan dalam waktu tetap), menjawab 401 untuk lainnya, dan SHALL tidak pernah menerima isi data.
4. IF Next.js sedang mati THEN Cache_Refresher SHALL menganggap event selesai (cache memori ikut hilang); IF Next.js menjawab kesalahan atau melewati 3 detik THEN event SHALL dicoba lagi menurut aturan outbox; kegagalan ini SHALL tidak mengganggu Consumer lain.
5. IF Catalog_API gagal saat menyegarkan halaman yang sudah tersimpan THEN Storefront SHALL tetap menyajikan versi terakhir; IF belum ada versi tersimpan THEN halaman kesalahan dengan tombol **Coba lagi** SHALL ditampilkan, dan keadaan gagal SHALL tidak pernah disimpan di cache.
6. THE cache halaman dan data SHALL berada di memori dengan batas 32 MB, sehingga pengunjung yang membuka banyak alamat acak tidak bisa memenuhi disk.
7. THE `pnpm build` SHALL berhasil tanpa API atau basis data yang berjalan.
8. THE stok dan harga yang tampil SHALL dianggap petunjuk; keputusan akhir tetap di checkout (SPEC-012 R12.5).

### Requirement 11 — Mesin pencari dan pratinjau tautan

**User Story:** Sebagai pemilik toko, saya ingin produk saya ditemukan di Google dan tampil rapi saat dibagikan.

#### Acceptance Criteria
1. THE setiap halaman toko SHALL memiliki judul, deskripsi, dan tautan kanonis yang memakai `PUBLIC_ORIGIN`; halaman produk SHALL memuat data Open Graph dengan gambar utama.
2. THE halaman produk SHALL memuat data terstruktur schema.org `Product` (harga IDR dan ketersediaan) dan `BreadcrumbList`; teks dari admin SHALL di-escape sehingga tidak bisa keluar dari elemen data.
3. THE hasil pencarian dan Listing dengan filter, urutan, atau halaman lanjutan SHALL bertanda `noindex, follow`.
4. THE `/sitemap.xml` SHALL memuat beranda, semua kategori aktif, dan semua Visible_Product (paling banyak 45.000), dan `/robots.txt` SHALL merujuknya serta melarang `/admin`, `/api`, dan `/internal`.
5. THE `GET /sitemap` SHALL hanya mengembalikan slug kategori dan produk yang tampil.

### Requirement 12 — Keamanan halaman toko

**User Story:** Sebagai pemilik toko, saya ingin halaman toko aman dari penyisipan skrip dan tidak membocorkan data internal.

#### Acceptance Criteria
1. THE respons halaman toko SHALL membawa CSP yang melarang sumber skrip dari luar, objek, dan pembingkaian, serta `X-Content-Type-Options`, `Referrer-Policy`, dan `Permissions-Policy`; CSP admin bernonce dari SPEC-007 SHALL tidak berubah.
2. THE semua teks dari Catalog_API SHALL dirender sebagai teks; Storefront SHALL tidak memakai `dangerouslySetInnerHTML` kecuali untuk data terstruktur lewat satu fungsi yang diuji.
3. THE rute publik baru SHALL tanpa Session dan cookie, dan responsnya SHALL tidak memuat SKU, berat, `on_hand`, `reserved`, tanggal, atau status aktif.
4. THE halaman toko SHALL tidak memuat cookie atau skrip pihak ketiga.

### Requirement 13 — Aksesibilitas dan responsif

**User Story:** Sebagai pembeli dengan perangkat atau kebutuhan apa pun, saya ingin semua fungsi bisa dipakai.

#### Acceptance Criteria
1. THE setiap halaman SHALL lolos axe tanpa pelanggaran dan tanpa gulir horizontal pada lebar 360, 390, 768, 1024, 1366, dan 1920 px.
2. THE seluruh alur menjelajah, menyaring, mencari, dan memilih varian SHALL dapat diselesaikan hanya dengan keyboard, dengan target sentuh minimal 44 × 44 px.
3. THE setiap halaman SHALL punya keadaan memuat, kosong, dan kesalahan sesuai `ui-ux-design.md` 7, dan semua teks antarmuka SHALL berasal dari `messages`.

### Requirement 14 — Kinerja dan gerbang CI

**User Story:** Sebagai pemilik toko, saya ingin toko terasa cepat di ponsel, dan tetap cepat setelah perubahan berikutnya.

#### Acceptance Criteria
1. THE `gate-lighthouse-bundle` SHALL aktif dan menjadi bagian `ci-ok`: beranda, kategori, dan detail produk dengan data contoh SHALL mendapat skor median dari 3 pengukuran ≥ 95 untuk Performance, Accessibility, Best Practices, dan SEO, dengan CLS < 0,05.
2. THE LCP median ketiga halaman SHALL < 1,2 detik pada profil "4G" di `design.md` C11; angka pada profil bawaan Lighthouse ("slow 4G") SHALL dicatat sebagai laporan.
3. THE JavaScript awal setiap halaman toko SHALL ≤ 170 KB gzip (tanpa polyfill `noModule`) dan gerbang SHALL gagal bila terlampaui.
4. THE `gate-k6` SHALL aktif dan menjadi bagian `ci-ok`: 50 permintaan per detik selama 30 detik ke API publik (daftar, detail, kategori, pencarian, saran) dengan katalog uji 10.000 produk SHALL menghasilkan p95 < 20 ms dan 0 kesalahan.
5. THE kueri pencarian terburuk (kata yang cocok dengan semua dari 10.000 produk, dengan filter harga) SHALL selesai < 50 ms, juga setelah lebih dari 10 kali eksekusi pada koneksi yang sama.
6. THE cakupan uji SHALL tidak turun dari baseline, `domain/` SHALL tetap ≥ 95 %, dan `features/catalog` SHALL ≥ 85 %.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-25 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-25 | Disetujui Neppo | Neppo |
