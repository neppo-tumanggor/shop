# Product Requirements Document (PRD) — Platform Toko Online v1.0

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.3 | 2026-12-20 | Neppo | Draf |

> PRD ini adalah ringkasan produk untuk pengembangan sehari-hari. Rincian resmi ada di dokumen ISO di `.docs` (01 sampai 07). Jika ada perbedaan, dokumen ISO yang berlaku, dan PRD diperbarui.

## 1. Ringkasan

Platform toko online siap pakai yang dipasang untuk setiap pemilik bisnis di VPS dan domain miliknya sendiri. Pedagang punya toko sendiri, tanpa potongan marketplace, dengan kinerja tinggi dan pemakaian server yang hemat. Rujukan: `01` bagian 1 sampai 3.

## 2. Masalah

- Marketplace memotong setiap transaksi dan menguasai data pelanggan.
- Membangun toko sendiri dari nol mahal dan lama bagi pemilik bisnis.
- Platform toko yang ada sering berat dan butuh server besar.

## 3. Tujuan dan bukan tujuan

### Tujuan v1.0
| ID | Tujuan | Rujukan |
|----|--------|---------|
| G-1 | Pemilik bisnis punya toko online sendiri yang bisa langsung dipakai berjualan | BG-001, SR-001 |
| G-2 | Kualitas tinggi yang terukur: cepat, aman, dan andal | BG-002, `03` |
| G-3 | Toko demo siap ditunjukkan ke calon klien | BG-002, M7 |
| G-4 | Pemilik platform bisa memasang dan merawat banyak toko dengan mudah | SR-005 |

### Bukan tujuan v1.0
- Payment gateway otomatis (antarmuka plugin sudah disiapkan)
- Integrasi API kurir dan ongkir otomatis
- Marketplace dengan banyak penjual dalam satu toko
- Aplikasi ponsel native
- Docker dan Valkey
- Bahasa selain Indonesia, mata uang selain rupiah

## 4. Persona

| Persona | Gambaran | Kebutuhan utama | Hambatan |
|---------|----------|-----------------|----------|
| **Bu Sari, pemilik toko** | Pemilik usaha fesyen kecil, sebelumnya berjualan di marketplace. Memakai ponsel dan laptop seperlunya. | Toko dengan nama dan domain sendiri, mudah mengelola produk dan pesanan, tanpa potongan | Tidak paham teknis, waktu terbatas |
| **Dimas, staf toko** | Membantu memproses pesanan dan mengemas barang | Daftar pesanan yang jelas, cepat mengonfirmasi pembayaran dan memasukkan resi | Tidak boleh mengubah pengaturan toko |
| **Rina, pembeli** | Belanja lewat ponsel, sering memakai jaringan seluler | Halaman cepat, checkout singkat, tahu status pesanannya | Ragu dengan toko baru; butuh rasa aman |
| **Neppo, pemilik platform** | Memasang, memperbarui, dan merawat toko klien | Pemasangan cepat dan bisa diulang, pembaruan aman, pemantauan | Satu orang untuk banyak klien |

## 5. User story

Format: _Sebagai <persona>, saya ingin <kebutuhan>, agar <manfaat>._ Prioritas mengikuti SRS.

### Pembeli
| ID | User story | Kebutuhan (SRS) | Prioritas |
|----|------------|-----------------|-----------|
| US-01 | Sebagai pembeli, saya ingin menjelajah produk per kategori dan mencari dengan kata kunci, agar cepat menemukan barang | FR-001, FR-002 | Wajib |
| US-02 | Sebagai pembeli, saya ingin melihat foto, deskripsi, harga, dan stok varian, agar yakin sebelum membeli | FR-003, FR-004 | Wajib |
| US-03 | Sebagai pembeli, saya ingin checkout tanpa harus membuat akun, agar cepat | FR-005, FR-006 | Wajib |
| US-04 | Sebagai pembeli, saya ingin mendapat instruksi transfer dan mengunggah bukti bayar, agar pesanan diproses | FR-020, FR-021 | Wajib |
| US-05 | Sebagai pembeli, saya ingin menerima email setiap kali status pesanan berubah, agar tahu perkembangannya | FR-041, FR-025 | Wajib |
| US-06 | Sebagai pembeli terdaftar, saya ingin melihat riwayat pesanan dan menyimpan alamat, agar belanja berikutnya lebih cepat | FR-007, FR-008 | Wajib |
| US-07 | Sebagai pembeli, saya ingin memakai kode kupon, agar mendapat potongan | FR-009 | Sebaiknya |
| US-08 | Sebagai pembeli, saya ingin mengunduh atau menghapus data pribadi saya, agar privasi saya terjaga | FR-043, FR-044 | Wajib |
| US-09 | Sebagai pembeli, saya ingin memberi ulasan produk, agar membantu pembeli lain | FR-010 | Opsional |

### Pemilik dan staf toko
| ID | User story | Kebutuhan (SRS) | Prioritas |
|----|------------|-----------------|-----------|
| US-20 | Sebagai pemilik toko, saya ingin menambah produk dengan varian dan foto dalam beberapa menit, agar toko cepat terisi | FR-030, Q-12 | Wajib |
| US-21 | Sebagai pemilik toko, saya ingin stok langsung ditahan saat pesanan dibuat dan dilepas bila batal, agar barang tidak terjual dobel | FR-031 | Wajib |
| US-31 | Sebagai pemilik toko, saya ingin pesanan yang sudah dikirim otomatis selesai setelah 7 hari, agar daftar pesanan tetap rapi | FR-028 | Wajib |
| US-22 | Sebagai staf, saya ingin mendapat email saat ada pesanan atau bukti transfer baru, agar cepat memproses | FR-042 | Wajib |
| US-23 | Sebagai staf, saya ingin mengonfirmasi pembayaran dan memasukkan resi (serta mengisi ongkir bila wilayah belum punya tarif) dari satu halaman pesanan, agar pekerjaan cepat | FR-022, FR-025, FR-027, FR-032 | Wajib |
| US-30 | Sebagai pemilik toko, saya ingin mengatur tarif ongkir per wilayah sekali saja, agar pembeli langsung tahu total dan bisa langsung bayar | FR-024 | Wajib |
| US-24 | Sebagai pemilik toko, saya ingin pesanan yang tidak dibayar batal otomatis, agar stok tidak tertahan | FR-026 | Wajib |
| US-25 | Sebagai pemilik toko, saya ingin mengatur logo, warna, dan banner, agar toko sesuai merek saya | FR-034 | Wajib |
| US-26 | Sebagai pemilik toko, saya ingin memberi akses terbatas ke staf, agar pengaturan penting aman | FR-035, FR-038, FR-039 | Wajib |
| US-27 | Sebagai pemilik toko, saya ingin melihat laporan penjualan dan mengekspornya, agar bisa memantau usaha | FR-033 | Wajib |
| US-28 | Sebagai pemilik toko, saya ingin mengatur SMTP dan mengirim email uji, agar email toko memakai alamat saya | FR-040 | Wajib |
| US-29 | Sebagai pemilik toko, saya ingin membuat kupon diskon, agar bisa berpromosi | FR-036 | Sebaiknya |

### Pemilik platform
| ID | User story | Kebutuhan (SRS) | Prioritas |
|----|------------|-----------------|-----------|
| US-40 | Sebagai pemilik platform, saya ingin memasang toko baru di VPS kosong dengan satu skrip dalam waktu kurang dari 10 menit | FR-050, Q-24 | Wajib |
| US-41 | Sebagai pemilik platform, saya ingin memperbarui toko klien tanpa kehilangan data dan hampir tanpa waktu henti | FR-051, Q-25 | Wajib |
| US-42 | Sebagai pemilik platform, saya ingin backup otomatis dan cara pemulihan yang teruji | FR-052, Q-17 | Wajib |

## 6. Alur utama pengguna

### 6.1 Belanja sampai pesanan selesai (pembeli dan staf)
```
Beranda / cari → Detail produk → Pilih varian → Keranjang → Checkout (data + alamat, ongkir dihitung otomatis)
  → Instruksi transfer → Unggah bukti → [Staf] cek mutasi + konfirmasi
  → [Staf] isi resi → Email "Dikirim" → Selesai
Jika wilayah belum punya tarif → "Menunggu ongkir" → [Staf] isi ongkir → Email total → pembeli bayar
Stok ditahan sejak pesanan dibuat. "Dikirim" otomatis "Selesai" setelah 7 hari.
Jika tidak dibayar sampai batas waktu → Dibatalkan otomatis, stok yang ditahan dilepas
```
Status pesanan: Menunggu pembayaran → Dibayar → Dikirim → Selesai, atau Dibatalkan.

### 6.2 Menyiapkan toko pertama kali (pemilik toko)
```
Login pertama + aktifkan 2FA → Isi info toko, logo, warna → Atur rekening transfer → Atur tarif ongkir per wilayah
  → Atur SMTP + email uji → Buat kategori → Tambah produk → Undang staf → Buka toko
```

### 6.3 Pemasangan toko baru (pemilik platform)
```
Siapkan VPS → Arahkan DNS domain klien → Jalankan skrip pasang
  → Buat akun Pemilik toko → Serahkan panduan admin → Jadwalkan maintenance
```
Rincian skenario: `01` bagian 15. Rincian teknis: `04` bagian 3.4 dan 3.3a.

## 7. Ruang lingkup v1.0

| Area | Masuk v1.0 | Nanti (1.x) |
|------|------------|-------------|
| Katalog | Kategori, varian, pencarian, filter, galeri gambar | Ulasan produk |
| Pembelian | Keranjang, checkout tamu/akun, akun pembeli | Wishlist |
| Pembayaran | Transfer manual + bukti, antarmuka plugin | Plugin payment gateway |
| Pengiriman | Tarif tetap per wilayah (otomatis), manual sebagai cadangan, resi | API kurir, ongkir otomatis |
| Admin | Produk, stok, pesanan, peran, 2FA, log audit, laporan, tampilan, SMTP | Kupon bila belum selesai |
| Privasi | Persetujuan, unduh dan hapus data | |
| Operasional | Skrip pasang, perbarui, backup, monitoring | Docker, Valkey |

## 8. Ukuran keberhasilan

| Ukuran | Target | Rujukan |
|--------|--------|---------|
| Semua user story "Wajib" selesai dan lolos uji penerimaan | 100% | `05` |
| Waktu muat halaman ponsel (LCP) | < 1,2 detik | Q-03 |
| Waktu respons API p95 | < 20 ms | Q-02 |
| Skor Lighthouse semua kategori | >= 95 | Q-13, Q-14 |
| Pembeli uji menyelesaikan checkout tanpa bantuan | >= 95%, < 90 detik | `03` bagian 1b |
| Admin baru menambah produk dengan varian | < 3 menit | Q-12 |
| Skor kepuasan admin (SUS) | >= 80 | `03` bagian 1b |
| Pemasangan toko baru | < 10 menit | Q-24 |
| Celah keamanan sedang ke atas saat rilis | 0 | Q-18 |
| Calon klien yang melihat demo dan tertarik melanjutkan | _ditentukan setelah demo_ | BG-003 |

## 9. Kriteria rilis v1.0

Mengikuti kriteria keluar di `05` bagian 5 dan rencana rilis di `07` bagian 6.

## 10. Pertanyaan terbuka

- Target tanggal demo dan jam kerja per minggu (`07`)
- Lokasi backup (`06`)
- Anggaran (`01`)

## 11. Referensi

`01-visi-bisnis.md`, `02-srs.md`, `03-target-kualitas.md`, `04-arsitektur.md`, `05-rencana-uji.md`, `06-risiko-keamanan.md`, `07-rencana-proyek-rilis.md`

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Ongkir: tarif tetap per wilayah otomatis saat checkout, manual sebagai cadangan | Neppo, Claude |
| 0.3 | 2026-12-20 | Reservasi stok saat pesanan dibuat; status Selesai otomatis 7 hari setelah dikirim | Neppo, Claude |
