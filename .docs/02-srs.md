# Spesifikasi Kebutuhan Perangkat Lunak (SRS)

> Acuan: ISO/IEC/IEEE 29148

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.9 | 2026-12-20 | Neppo | Draf |

## 1. Pendahuluan

### 1.1 Tujuan dokumen
Menjelaskan kebutuhan fungsional dan non-fungsional platform toko online yang dipasang per klien.

### 1.2 Ruang lingkup produk
Platform toko online dengan fitur standar, dipasang terpisah di VPS dan domain milik tiap klien (lihat `01-visi-bisnis.md`).

### 1.3 Definisi dan singkatan
- **Klien / pemilik toko:** pemilik bisnis yang memakai platform.
- **Admin toko:** pengguna di sisi klien yang mengelola toko.
- **Pembeli:** pengunjung yang berbelanja di toko klien.
- **Pemilik platform:** pihak yang memasang dan merawat platform.
- **SMTP:** protokol pengiriman email.

### 1.4 Referensi
- `01-visi-bisnis.md`, `03-target-kualitas.md`, `04-arsitektur.md`, `05-rencana-uji.md`, `06-risiko-keamanan.md`
- ISO/IEC/IEEE 29148:2018

## 2. Gambaran umum

### 2.1 Perspektif produk
Aplikasi web mandiri. Satu instalasi melayani satu toko (single-tenant).

### 2.1a Fungsi produk (ringkasan)
- Katalog produk dengan kategori, varian, pencarian, dan filter
- Keranjang dan checkout (tamu atau akun)
- Pembayaran manual melalui plugin pembayaran
- Pengelolaan pesanan, ongkir tarif tetap per wilayah (manual sebagai cadangan), dan resi
- Panel admin dengan peran, log audit, laporan, kupon, dan pengaturan tampilan
- Email transaksi melalui SMTP
- Pemasangan, pembaruan, dan backup per klien

### 2.2 Kelompok pengguna
| Pengguna | Deskripsi |
|----------|-----------|
| Pembeli (tamu) | Melihat dan membeli tanpa akun |
| Pembeli terdaftar | Punya akun, riwayat pesanan, alamat tersimpan |
| Admin toko | Mengelola produk, pesanan, dan pengaturan, dengan peran berbeda |
| Pemilik platform | Memasang, memperbarui, dan merawat instalasi |

### 2.2a Karakteristik pengguna
| Pengguna | Keahlian teknis | Frekuensi | Kebutuhan khusus |
|----------|-----------------|-----------|------------------|
| Pembeli | Rendah sampai sedang, mayoritas memakai ponsel | Sesekali | Alur singkat, tampilan jelas, cepat di jaringan seluler |
| Admin toko | Rendah sampai sedang (pemilik usaha, staf) | Harian | Bahasa sederhana, sedikit langkah, bantuan di layar |
| Pemilik platform | Tinggi | Saat pasang, perbarui, dan insiden | Skrip yang bisa diulang, log yang jelas |

### 2.3 Lingkungan operasi
- Server: VPS Linux.
- Klien: peramban modern di desktop dan ponsel.

### 2.4 Batasan desain dan implementasi
- Dibangun dengan kode sendiri. Backend: Rust, dipilih untuk kinerja tinggi dan pemakaian sumber daya VPS yang hemat. Tumpukan teknologi:
  - Backend (API): Rust dengan framework Axum
  - Basis data: PostgreSQL, diakses lewat SQLx (query diperiksa saat kompilasi)
  - Frontend: Next.js, berkomunikasi dengan backend melalui API
  - Komponen UI: Base UI (komponen headless)
  - Styling: Tailwind CSS
  - Ikon: Lucide
  - Font: Plus Jakarta Sans, dimuat lewat next/font (di-host sendiri, tanpa permintaan ke Google Fonts saat runtime)
  - Next.js tidak mengakses basis data secara langsung; semua logika bisnis berada di backend Rust.
- Pembayaran manual pada versi awal. Arsitektur harus menyediakan sistem plugin agar penyedia pembayaran bisa diintegrasikan kemudian.
- Ongkir dari tarif tetap per wilayah yang diatur admin; pengisian manual sebagai cadangan. Tanpa integrasi API kurir di v1.0.
- Email dikirim melalui SMTP yang dapat diatur di platform.

### 2.5 Asumsi dan ketergantungan
- Klien menyediakan domain dan akses DNS.
- Klien menyediakan akun SMTP yang berfungsi (atau memakai layanan SMTP pihak ketiga).
- VPS memakai distribusi Linux yang didukung (mis. Ubuntu LTS atau Debian stabil).
- Peramban pembeli adalah versi modern (dua versi terakhir Chrome, Safari, Firefox, Edge).

### 2.6 Pembagian kebutuhan ke rilis (apportioning)
- Versi 1.0: semua kebutuhan berprioritas "Wajib".
- Versi 1.x: kebutuhan "Sebaiknya" dan "Opsional" yang belum selesai, plugin penyedia pembayaran, Docker, Valkey.

### 2.7 Atribut kebutuhan
Setiap kebutuhan memiliki: ID unik, pernyataan ("Sistem harus ..."), sumber (SR/BR/RISK), prioritas (Wajib/Sebaiknya/Opsional), kriteria penerimaan, dan metode verifikasi (lihat bagian 8). Kebutuhan ditulis agar jelas, dapat diverifikasi, tidak ambigu, dan dapat dilacak, sesuai ISO/IEC/IEEE 29148.

## 3. Kebutuhan fungsional

### 3.1 Katalog dan belanja (pembeli)
| ID | Kebutuhan | Sumber | Prioritas | Kriteria penerimaan |
|----|-----------|--------|-----------|---------------------|
| FR-001 | Sistem harus menampilkan daftar produk dengan kategori | SR-004 | Wajib | Produk tampil per kategori dengan gambar, nama, harga |
| FR-002 | Sistem harus menyediakan pencarian dan filter produk (kategori, harga) | SR-004 | Wajib | Hasil sesuai kata kunci dan filter |
| FR-003 | Sistem harus menampilkan halaman detail produk dengan galeri gambar, deskripsi, harga, dan stok | SR-004 | Wajib | |
| FR-004 | Sistem harus mendukung varian produk (mis. ukuran, warna) dengan harga dan stok per varian | SR-004 | Wajib | |
| FR-005 | Pembeli dapat menambah, mengubah jumlah, dan menghapus item di keranjang | SR-003 | Wajib | |
| FR-006 | Pembeli dapat checkout sebagai tamu atau dengan akun | SR-003 | Wajib | |
| FR-007 | Pembeli dapat mendaftar, masuk, dan mengatur ulang kata sandi | SR-003 | Wajib | Email reset terkirim via SMTP |
| FR-008 | Pembeli terdaftar dapat melihat riwayat dan status pesanan serta menyimpan alamat | SR-003 | Wajib | |
| FR-009 | Pembeli dapat memakai kode kupon diskon saat checkout | SR-003 | Sebaiknya | |
| FR-010 | Pembeli dapat memberi ulasan dan rating produk yang sudah dibeli | SR-004 | Opsional | |

### 3.2 Pembayaran dan pengiriman
| ID | Kebutuhan | Sumber | Prioritas | Kriteria penerimaan |
|----|-----------|--------|-----------|---------------------|
| FR-020 | Sistem harus menampilkan instruksi pembayaran manual (rekening tujuan) setelah checkout | SR-003 | Wajib | |
| FR-021 | Pembeli dapat mengunggah bukti transfer | SR-003 | Wajib | |
| FR-022 | Admin dapat mengonfirmasi atau menolak pembayaran | SR-002 | Wajib | Status pesanan berubah |
| FR-023 | Sistem harus menyediakan antarmuka plugin pembayaran untuk integrasi penyedia pembayaran di masa depan | SR-005 | Wajib (antarmuka) | Metode manual berjalan sebagai plugin pertama |
| FR-024 | Admin dapat mengatur tarif ongkir tetap per wilayah (provinsi/kota), dan sistem menghitung ongkir otomatis saat checkout berdasarkan alamat tujuan | SR-002, BR-008 | Wajib | Ongkir dan total tampil sebelum pesanan dibuat |
| FR-027 | Jika wilayah tujuan belum punya tarif, pesanan berstatus "Menunggu ongkir"; admin mengisi ongkir manual, lalu pembeli menerima email berisi total dan instruksi bayar | BR-008 | Wajib | Pembeli tidak bisa mengunggah bukti sebelum ongkir diisi |
| FR-025 | Admin dapat memasukkan nomor resi dan kurir | SR-002 | Wajib | Pembeli menerima email berisi resi |
| FR-026 | Sistem membatalkan otomatis pesanan yang tidak dibayar melewati batas waktu (bawaan 24 jam, dapat diatur) dan mengembalikan stok | BR-002 | Wajib | Status "Dibatalkan", pembeli mendapat email |

### 3.3 Administrasi toko
| ID | Kebutuhan | Sumber | Prioritas | Kriteria penerimaan |
|----|-----------|--------|-----------|---------------------|
| FR-030 | Admin dapat menambah, mengubah, dan menghapus produk, kategori, dan varian | SR-002 | Wajib | |
| FR-031 | Admin dapat mengelola stok. Sistem mereservasi stok saat pesanan dibuat, mengurangi stok permanen saat pembayaran dikonfirmasi, dan melepas reservasi saat pesanan dibatalkan | SR-002, BR-003 | Wajib | Stok tersedia = stok − reservasi; tidak pernah negatif; checkout ditolak bila stok tersedia kurang |
| FR-032 | Admin dapat melihat dan memproses pesanan (menunggu ongkir, menunggu pembayaran, dibayar, dikirim, selesai, dibatalkan) | SR-002 | Wajib | |
| FR-028 | Sistem otomatis mengubah pesanan "Dikirim" menjadi "Selesai" setelah 7 hari (dapat diatur admin), kecuali sudah ditandai lebih dulu | BR-009 | Wajib | Status berubah tepat waktu, tercatat di riwayat pesanan |
| FR-033 | Admin dapat melihat laporan penjualan per periode dan mengekspornya | SR-002 | Wajib | Ekspor CSV |
| FR-034 | Admin dapat mengatur tampilan toko (logo, warna, banner, informasi toko) | SR-001 | Wajib | |
| FR-035 | Sistem mendukung banyak akun admin dengan peran dan hak akses berbeda | SR-002 | Wajib | Minimal peran Pemilik, Admin, Staf |
| FR-036 | Admin dapat mengelola kupon diskon | SR-002 | Sebaiknya | |
| FR-037 | Admin dapat melihat daftar pelanggan | SR-002 | Wajib | |
| FR-038 | Akun admin wajib memakai autentikasi dua faktor (TOTP) | SR-002 | Wajib | Login admin tanpa kode 2FA ditolak |
| FR-039 | Sistem mencatat log audit aksi admin (login, ubah harga, konfirmasi pembayaran) | SR-002 | Wajib | Log dapat dilihat Pemilik |
| FR-043 | Pembeli dapat mengunduh dan meminta penghapusan data pribadinya (UU PDP) | SR-003 | Wajib | Data terhapus atau dianonimkan |
| FR-044 | Pembeli memberi persetujuan kebijakan privasi saat mendaftar atau checkout | SR-003 | Wajib | Persetujuan tercatat |

### 3.4 Notifikasi
| ID | Kebutuhan | Sumber | Prioritas | Kriteria penerimaan |
|----|-----------|--------|-----------|---------------------|
| FR-040 | Admin dapat mengatur SMTP (host, port, akun, enkripsi) dan mengirim email uji | SR-001 | Wajib | Email uji terkirim |
| FR-041 | Sistem mengirim email ke pembeli saat pesanan dibuat, pembayaran dikonfirmasi, dan pesanan dikirim | SR-003 | Wajib | |
| FR-042 | Sistem mengirim email ke admin saat ada pesanan baru atau bukti transfer diunggah | SR-002 | Wajib | |

### 3.5 Pengelolaan platform
| ID | Kebutuhan | Sumber | Prioritas | Kriteria penerimaan |
|----|-----------|--------|-----------|---------------------|
| FR-050 | Pemilik platform dapat memasang toko baru di VPS dengan langkah yang terdokumentasi dan dapat diulang | SR-005 | Wajib | |
| FR-051 | Pemilik platform dapat memperbarui versi platform tanpa kehilangan data klien | SR-005 | Wajib | |
| FR-052 | Sistem menyediakan cadangan (backup) basis data dan file, serta cara memulihkannya | SR-005 | Wajib | |

## 4. Kebutuhan antarmuka

### 4.1 Antarmuka pengguna
- Tampilan responsif untuk ponsel dan desktop.
- Bahasa antarmuka: Indonesia (bahasa lain: _belum ditentukan_).

### 4.2 Antarmuka sistem / API
- REST API (JSON) antara frontend Next.js dan backend Rust.
- Server SMTP milik klien atau pihak ketiga.
- Antarmuka plugin pembayaran (FR-023).

## 5. Kebutuhan non-fungsional

Angka target lengkap ada di `03-target-kualitas.md` (ID Q-xx). Kebutuhan di bawah merujuk ke sana.

### 5.1 Kinerja
| ID | Kebutuhan | Target |
|----|-----------|--------|
| NFR-001 | Waktu respons API | Q-02 |
| NFR-002 | Waktu muat dan responsivitas halaman | Q-03 sampai Q-06 |
| NFR-003 | Kapasitas dan pemakaian sumber daya | Q-07 sampai Q-10 |

### 5.2 Kemudahan interaksi
| ID | Kebutuhan | Target |
|----|-----------|--------|
| NFR-010 | Antarmuka admin dapat dipakai tanpa pelatihan teknis | Q-12 |
| NFR-011 | Aksesibilitas WCAG 2.2 AA dan responsif | Q-09, Q-13, Q-14 |
| NFR-012 | Pesan kesalahan jelas, dalam bahasa Indonesia, dan mencegah salah input (mis. konfirmasi sebelum hapus) | Uji pengguna |

### 5.3 Keandalan
| ID | Kebutuhan | Target |
|----|-----------|--------|
| NFR-020 | Ketersediaan | Q-15 |
| NFR-021 | Tingkat error | Q-16 |
| NFR-022 | Backup dan pemulihan | Q-17 |
| NFR-023 | Transaksi basis data atomik untuk checkout (termasuk reservasi stok), konfirmasi pembayaran, dan pembatalan | TC-009 |

### 5.4 Keamanan
| ID | Kebutuhan | Target |
|----|-----------|--------|
| NFR-030 | Tidak ada celah sedang ke atas | Q-18 |
| NFR-031 | Memenuhi OWASP ASVS Level 2 | Q-19 |
| NFR-032 | Kriptografi, autentikasi, dan header keamanan | Q-20 |
| NFR-033 | Kontrol dari register risiko diterapkan | `06` bagian 4 |

### 5.5 Kemudahan pemeliharaan
| ID | Kebutuhan | Target |
|----|-----------|--------|
| NFR-040 | Cakupan uji dan kualitas kode | Q-21, Q-22 |
| NFR-041 | API terdokumentasi OpenAPI | Q-11 |
| NFR-042 | Waktu CI | Q-23 |

### 5.6 Portabilitas dan fleksibilitas
| ID | Kebutuhan | Target |
|----|-----------|--------|
| NFR-050 | Waktu pemasangan | Q-24 |
| NFR-051 | Pembaruan tanpa kehilangan data | Q-25 |
| NFR-052 | Penyedia pembayaran dapat ditambah tanpa mengubah inti | FR-023, Q-11 |

### 5.7 Kepatuhan pada standar dan regulasi
- UU No. 27 Tahun 2022 (PDP): FR-043, FR-044, `06`.
- OWASP ASVS 4.0 Level 2, WCAG 2.2 AA.
- Semantic Versioning, OpenAPI 3.

## 6. Kebutuhan data logis
- Produk, kategori, varian, stok
- Pelanggan dan alamat
- Pesanan, item pesanan, pembayaran, bukti transfer, pengiriman
- Kupon, ulasan
- Pengguna admin dan peran
- Pengaturan toko dan SMTP (kredensial disimpan terenkripsi)

Aturan data:
- Semua tabel memakai kunci utama UUID dan kolom waktu dibuat/diubah.
- Nilai uang disimpan sebagai bilangan bulat rupiah.
- Pesanan menyimpan salinan nama produk dan harga saat transaksi, agar laporan tidak berubah bila produk diubah.
- Data pribadi yang dihapus atas permintaan pembeli dianonimkan, sedangkan data pesanan tetap ada untuk laporan.
- Retensi: log audit disimpan minimal 1 tahun; bukti transfer disimpan sesuai kebijakan klien (bawaan 1 tahun).

## 7. Matriks keterlacakan

| Kebutuhan | Sumber | Desain (`04`) | Kasus uji (`05`) |
|-----------|--------|---------------|------------------|
| FR-001, FR-002 | SR-004 | Modul katalog, frontend | TC-001 |
| FR-003, FR-004 | SR-004 | Modul katalog | TC-002 |
| FR-005, FR-006 | SR-003 | Modul pesanan | TC-003 |
| FR-007, FR-008 | SR-003 | Backend autentikasi | TC-004 |
| FR-009, FR-036 | SR-003 | Modul pesanan, admin | TC-005 |
| FR-010 | SR-004 | Modul katalog | _ditambah di 1.x_ |
| FR-020, FR-021, FR-023 | SR-003, SR-005 | Modul pembayaran (ADR-005) | TC-006, TC-007 |
| FR-022, FR-031 | SR-002, BR-003 | Modul pembayaran, inventori | TC-008, TC-009, TC-026 |
| FR-028 | BR-009 | Modul penjualan, pekerja latar | TC-028 |
| FR-024, FR-025, FR-027 | SR-002, BR-008 | Modul pesanan (ADR-006) | TC-010, TC-027 |
| FR-030 | SR-002 | Modul admin, katalog | TC-011 |
| FR-032, FR-033 | SR-002 | Modul admin | TC-012 |
| FR-034, FR-037 | SR-001, SR-002 | Modul admin | UAT |
| FR-035 | SR-002 | Otorisasi per peran | TC-013 |
| FR-038, FR-039 | RISK-001, RISK-016 | Backend autentikasi, log audit | TC-014, TC-016 |
| FR-040 sampai FR-042 | SR-001 sampai SR-003 | Modul notifikasi | TC-017 |
| FR-043, FR-044 | RISK-015 | Modul pelanggan | TC-018 |
| FR-050 sampai FR-052 | SR-005 | Deployment (ADR-007) | TC-019 sampai TC-021 |
| NFR-001 sampai NFR-003 | Q-02 sampai Q-10 | Backend Rust, SSR | TC-022 sampai TC-024 |
| NFR-030 sampai NFR-033 | Q-18 sampai Q-20 | Tampilan keamanan | TC-015, TC-025 |

## 8. Verifikasi

Metode: **I** = inspeksi, **A** = analisis, **D** = demonstrasi, **T** = uji.

| Kebutuhan | Metode | Keterangan |
|-----------|--------|------------|
| FR-001 sampai FR-044 | T | Uji otomatis dan UAT (`05`) |
| FR-050 sampai FR-052 | T, D | Uji pasang, perbarui, pulih di VPS uji |
| NFR kinerja | T | k6, Lighthouse |
| NFR kemudahan interaksi | T, D | Uji pengguna, axe, Lighthouse |
| NFR keamanan | T, I | Pemindaian, daftar periksa ASVS, tinjauan kode |
| NFR pemeliharaan | A, I | Laporan CI, tinjauan kode |
| Aturan data (bagian 6) | I, T | Tinjauan skema, uji integrasi |

## 9. Persetujuan

| Peran | Nama | Tanggal | Tanda tangan |
|-------|------|---------|--------------|
| Pemilik produk | Neppo | | |

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Draf awal dari diskusi | Neppo, Claude |
| 0.2 | 2026-12-20 | Backend Rust | Neppo, Claude |
| 0.3 | 2026-12-20 | Tumpukan teknologi: Axum, PostgreSQL + SQLx, Next.js | Neppo, Claude |
| 0.4 | 2026-12-20 | UI: Base UI, Tailwind CSS, ikon Lucide | Neppo, Claude |
| 0.5 | 2026-12-20 | Font Plus Jakarta Sans | Neppo, Claude |
| 0.6 | 2026-12-20 | Tambah 2FA admin, log audit, hak data pribadi (dari 06) | Neppo, Claude |
| 0.7 | 2026-12-20 | Lengkapi sesuai ISO 29148: karakteristik pengguna, asumsi, atribut, NFR rinci, data logis, keterlacakan, verifikasi | Neppo, Claude |
| 0.8 | 2026-12-20 | Ongkir: tarif tetap per wilayah otomatis saat checkout, manual sebagai cadangan | Neppo, Claude |
| 0.9 | 2026-12-20 | Reservasi stok saat pesanan dibuat; status Selesai otomatis 7 hari setelah dikirim | Neppo, Claude |
