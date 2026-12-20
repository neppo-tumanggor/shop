# Domain Map — Platform Toko Online v1.0

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Draf |

> Pendekatan: Domain-Driven Design (DDD). Rujukan: `prd.md`, `../01-visi-bisnis.md` (aturan bisnis BR), `../02-srs.md` (FR), `../04-arsitektur.md` (modul backend).
>
> Tujuan: membagi sistem ke dalam konteks yang jelas batasnya, agar kode Rust tersusun per domain, aturan bisnis punya satu "pemilik", dan AI agent tahu di mana sebuah perubahan harus ditulis.

## 1. Subdomain

| Subdomain | Jenis | Alasan |
|-----------|-------|--------|
| Penjualan (pesanan, checkout) | **Inti (core)** | Inti nilai produk: pembeli bisa memesan dengan cepat dan benar |
| Katalog | **Inti** | Menentukan pengalaman belanja dan kinerja halaman |
| Inventori (stok) | **Inti** | Kebenaran stok adalah risiko bisnis utama (TR-01) |
| Pembayaran | Pendukung | Manual dulu, tetapi harus bisa diganti plugin |
| Pengiriman (ongkir, resi) | Pendukung | Tarif per wilayah dan resi |
| Pelanggan | Pendukung | Akun pembeli, alamat, privasi data |
| Promosi (kupon) | Pendukung | Fitur "Sebaiknya" |
| Ulasan | Pendukung | Fitur "Opsional" (1.x) |
| Toko (pengaturan, tampilan) | Pendukung | Konfigurasi per klien |
| Akses admin (identitas, peran, 2FA) | Generik | Pola umum, tetapi wajib aman |
| Notifikasi (email) | Generik | Kirim email via SMTP |
| Audit | Generik | Log aksi admin |
| Pelaporan | Pendukung | Membaca data penjualan |
| Operasi platform (pasang, perbarui, backup) | Generik | Di luar aplikasi; skrip dan pekerja latar |

## 2. Bounded context

| Konteks | Tanggung jawab | Agregat utama | FR terkait |
|---------|----------------|---------------|------------|
| **Katalog** | Produk, kategori, varian, harga, gambar, pencarian | `Produk`, `Kategori` | FR-001 sampai FR-004, FR-030 |
| **Inventori** | Jumlah stok per varian, reservasi, pengurangan, pengembalian | `StokVarian` | FR-031 |
| **Keranjang** | Isi keranjang tamu/pelanggan sebelum checkout | `Keranjang` | FR-005 |
| **Penjualan** | Checkout, pesanan, siklus status, batas waktu bayar | `Pesanan` | FR-006, FR-026, FR-032 |
| **Pembayaran** | Instruksi bayar, bukti transfer, konfirmasi, antarmuka plugin | `Pembayaran` | FR-020 sampai FR-023 |
| **Pengiriman** | Tabel tarif per wilayah, hitung ongkir, ongkir manual, resi | `TarifWilayah`, `Pengiriman` | FR-024, FR-025, FR-027 |
| **Pelanggan** | Akun pembeli, alamat, persetujuan privasi, ekspor/hapus data | `Pelanggan` | FR-007, FR-008, FR-043, FR-044 |
| **Promosi** | Kupon dan validasinya | `Kupon` | FR-009, FR-036 |
| **Ulasan** | Ulasan dan rating produk | `Ulasan` | FR-010 |
| **Toko** | Info toko, tampilan, rekening, SMTP, pengaturan umum | `PengaturanToko` | FR-034, FR-040 |
| **Akses admin** | Pengguna admin, peran, izin, 2FA, sesi | `PenggunaAdmin`, `Peran` | FR-035, FR-038 |
| **Audit** | Catatan aksi admin yang tidak bisa diubah | `EntriAudit` | FR-039 |
| **Notifikasi** | Antrean dan pengiriman email dari event domain | `Email` (antrean) | FR-041, FR-042 |
| **Pelaporan** | Ringkasan penjualan, ekspor CSV (hanya baca) | Model baca (read model) | FR-033 |

## 3. Peta konteks (context map)

> Versi rinci (kontrak, katalog event, aturan dependensi crate): `context-map.md`.

```
                        ┌───────────────┐
                        │  Akses admin  │ (dipakai semua aksi admin)
                        └───────┬───────┘
                                │ izin
 ┌──────────┐  harga, varian  ┌─▼──────────┐   event      ┌──────────────┐
 │ Katalog  ├────────────────►│ Penjualan  ├─────────────►│  Notifikasi  │
 └────┬─────┘                 │ (Pesanan)  │              └──────▲───────┘
      │ varian                └─┬──┬──┬──┬─┘                     │ event
 ┌────▼─────┐  reservasi/kurangi │  │  │  │                        │
 │Inventori │◄──────────────────┘  │  │  └──────────┐       ┌─────┴──────┐
 └──────────┘                      │  │             │       │   Audit    │◄── event aksi admin
               ┌───────────────────┘  │             │       └────────────┘
               │ ongkir               │ total       │ diskon
        ┌──────▼──────┐        ┌──────▼──────┐  ┌───▼─────┐
        │ Pengiriman  │        │ Pembayaran  │  │ Promosi │
        └─────────────┘        └──────┬──────┘  └─────────┘
                                      │ antarmuka plugin (ACL)
                               ┌──────▼──────────────┐
                               │ Penyedia pembayaran │ (luar, 1.x)
                               └─────────────────────┘

 Keranjang ──► Penjualan (saat checkout)     Pelanggan ──► Penjualan (data pembeli, alamat)
 Toko ──► semua konteks (pengaturan)         Penjualan, Katalog ──► Pelaporan (baca)
```

### 3.1 Jenis hubungan
| Hulu (upstream) | Hilir (downstream) | Pola | Keterangan |
|-----------------|--------------------|------|------------|
| Katalog | Penjualan | Customer–Supplier | Penjualan mengambil nama, varian, dan harga saat checkout, lalu menyalinnya ke item pesanan (snapshot), sehingga perubahan produk tidak mengubah pesanan lama |
| Inventori | Penjualan | Customer–Supplier | Penjualan meminta reservasi/pengurangan stok lewat perintah, bukan mengubah tabel stok langsung |
| Pengiriman | Penjualan | Customer–Supplier | Penjualan meminta ongkir untuk alamat tujuan |
| Promosi | Penjualan | Customer–Supplier | Penjualan meminta validasi kupon dan nilai diskon |
| Penjualan | Pembayaran | Customer–Supplier | Pesanan membuat tagihan pembayaran; Pembayaran memberi tahu hasilnya lewat event |
| Penyedia pembayaran luar | Pembayaran | **Anticorruption Layer** | Trait `PaymentProvider` menerjemahkan model penyedia ke model internal (ADR-005) |
| Semua konteks | Notifikasi, Audit | **Published Language** (event domain) | Notifikasi dan Audit hanya mendengarkan event, tidak memanggil balik |
| Penjualan, Katalog | Pelaporan | Conformist (model baca) | Pelaporan mengikuti model data sumber, hanya baca |
| Akses admin | Semua aksi admin | Open Host Service | Satu pemeriksaan izin yang sama untuk semua endpoint admin |

### 3.2 Aturan antar-konteks
- Satu konteks **tidak menulis** ke tabel milik konteks lain. Komunikasi lewat fungsi layanan publik modul atau event.
- Perubahan yang harus atomik (konfirmasi pembayaran + pengurangan stok + perubahan status) dijalankan dalam satu transaksi PostgreSQL yang dikoordinasikan oleh layanan aplikasi Penjualan (`04` bagian 3.3a).
- Event ditulis ke tabel outbox dalam transaksi yang sama, lalu diproses pekerja latar (Notifikasi, Audit). Ini menjamin email dan log tidak hilang dan tidak dikirim untuk transaksi yang gagal.

## 4. Agregat dan invarian

| Agregat | Isi | Invarian (aturan yang selalu benar) |
|---------|-----|-------------------------------------|
| `Produk` | Produk + varian + gambar | Minimal satu varian; harga varian > 0; SKU unik di toko; produk nonaktif tidak tampil di toko |
| `Kategori` | Nama, slug, urutan, induk | Slug unik; tidak boleh menjadi induk dirinya sendiri |
| `StokVarian` | Jumlah stok, jumlah direservasi | Tersedia = stok − reservasi ≥ 0; reservasi saat pesanan dibuat, dikurangi permanen saat dibayar, dilepas saat batal; memakai kunci baris (BR-003) |
| `Keranjang` | Item (varian, jumlah) | Jumlah ≥ 1; tidak melebihi stok tersedia saat ditampilkan |
| `Pesanan` | Item (snapshot), alamat, subtotal, diskon, ongkir, total, status | Total = subtotal − diskon + ongkir (BR-004); hanya transisi status yang sah (bagian 6); item tidak berubah setelah dibuat |
| `Pembayaran` | Metode, nominal, bukti, status, dikonfirmasi oleh | Nominal = total pesanan; bukti hanya bisa diunggah jika status pesanan "Menunggu pembayaran"; konfirmasi hanya oleh peran yang berwenang (BR-005) |
| `TarifWilayah` | Wilayah (provinsi/kota), tarif | Satu tarif per wilayah; tarif ≥ 0 |
| `Pengiriman` | Kurir, resi, ongkir manual | Resi hanya bisa diisi setelah pesanan "Dibayar" |
| `Pelanggan` | Profil, alamat, persetujuan | Email unik; data pribadi dianonimkan saat dihapus, pesanan tetap ada |
| `Kupon` | Kode, jenis, nilai, kuota, masa berlaku | Kode unik; diskon tidak melebihi subtotal; kuota tidak negatif |
| `PenggunaAdmin` | Akun, peran, 2FA | 2FA wajib aktif untuk login (FR-038); minimal satu Pemilik aktif |
| `PengaturanToko` | Info, tampilan, rekening, SMTP, batas waktu bayar | Kredensial SMTP terenkripsi; minimal satu rekening sebelum toko dibuka |
| `EntriAudit` | Pelaku, aksi, objek, waktu, data sebelum/sesudah | Hanya bisa ditambah, tidak bisa diubah atau dihapus |

## 5. Event domain

| Event | Dipicu oleh | Didengar oleh | Akibat |
|-------|-------------|---------------|--------|
| `PesananDibuat` | Penjualan | Notifikasi, Inventori | Email ke pembeli dan admin; reservasi stok |
| `PesananMenungguOngkir` | Penjualan | Notifikasi | Email ke admin untuk mengisi ongkir |
| `OngkirDiisi` | Pengiriman | Penjualan, Notifikasi | Total diperbarui; email total + instruksi bayar ke pembeli |
| `BuktiPembayaranDiunggah` | Pembayaran | Notifikasi | Email ke admin |
| `PembayaranDikonfirmasi` | Pembayaran | Penjualan, Inventori, Notifikasi, Audit | Status "Dibayar"; stok dikurangi; email ke pembeli; log |
| `PembayaranDitolak` | Pembayaran | Notifikasi, Audit | Email ke pembeli dengan alasan; log |
| `PesananDikirim` | Pengiriman | Penjualan, Notifikasi | Status "Dikirim"; email berisi resi |
| `PesananSelesai` | Penjualan | Pelaporan | Masuk laporan penjualan |
| `PesananDibatalkan` | Penjualan (otomatis atau admin) | Inventori, Notifikasi, Audit | Reservasi dilepas / stok dikembalikan; email; log |
| `StokMenipis` | Inventori | Notifikasi | Email peringatan ke admin |
| `ProdukDiubah` | Katalog | Audit | Log (terutama perubahan harga) |
| `PelangganMemintaHapusData` | Pelanggan | Audit | Anonimisasi; log |
| `AdminMasuk`, `AdminGagalMasuk` | Akses admin | Audit | Log; batas laju |
| `PengaturanDiubah` | Toko | Audit | Log |

## 6. Siklus status pesanan

```
                ┌──────────────────────┐
  (checkout) ──►│ Menunggu ongkir      │── OngkirDiisi ──┐
                └──────────┬───────────┘                 │
                           │ batal                       ▼
  (checkout, wilayah    ┌──▼───────────────────────────────────┐
   punya tarif) ───────►│ Menunggu pembayaran                  │── lewat batas waktu ──┐
                        └──┬───────────────────────────────────┘                       │
                           │ PembayaranDikonfirmasi                                    │
                        ┌──▼───────┐  PesananDikirim  ┌─────────┐  selesai  ┌─────────┐ │
                        │ Dibayar  ├─────────────────►│ Dikirim ├──────────►│ Selesai │ │
                        └──┬───────┘                  └─────────┘           └─────────┘ │
                           │ batal (admin, stok dikembalikan)                           │
                        ┌──▼─────────┐◄─────────────────────────────────────────────────┘
                        │ Dibatalkan │
                        └────────────┘
```

Transisi yang tidak tergambar di atas ditolak oleh agregat `Pesanan`. "Selesai" ditetapkan oleh admin atau otomatis 7 hari setelah "Dikirim" (dapat diatur, BR-009).

## 7. Bahasa bersama (ubiquitous language)

| Istilah | Arti | Nama di kode |
|---------|------|--------------|
| Produk | Barang yang dijual, punya satu atau lebih varian | `Product` |
| Varian | Kombinasi pilihan produk (mis. Ukuran M, Hitam) dengan harga, SKU, dan stok sendiri | `Variant` |
| Stok tersedia | Jumlah yang masih bisa dibeli | `available` |
| Reservasi | Stok yang ditahan untuk pesanan yang belum dibayar | `reserved` |
| Keranjang | Daftar varian yang ingin dibeli sebelum checkout | `Cart` |
| Pesanan | Permintaan pembelian yang sudah dibuat | `Order` |
| Item pesanan | Salinan varian, nama, dan harga saat pesanan dibuat | `OrderItem` |
| Pembayaran | Tagihan dan buktinya untuk satu pesanan | `Payment` |
| Bukti transfer | Gambar bukti yang diunggah pembeli | `PaymentProof` |
| Tarif wilayah | Ongkir tetap untuk satu provinsi/kota | `ShippingRate` |
| Ongkir manual | Ongkir yang diisi admin untuk wilayah tanpa tarif | `manual_shipping_fee` |
| Resi | Nomor pelacakan pengiriman | `tracking_number` |
| Pelanggan | Pembeli yang punya akun | `Customer` |
| Tamu | Pembeli tanpa akun | `Guest` |
| Admin | Pengguna panel admin dengan peran Pemilik, Admin, atau Staf | `AdminUser`, `Role` |
| Kupon | Kode diskon | `Coupon` |
| Penyedia pembayaran | Plugin yang menangani metode bayar | `PaymentProvider` |

Istilah ini dipakai sama di UI, dokumen, dan kode (nama kode dalam bahasa Inggris).

## 8. Pemetaan ke kode

> Daftar lengkap dan final (termasuk crate `outbox` dan `app-cli`) ada di `module-map.md`.

Backend Rust disusun per konteks. Setiap konteks punya lapisan domain (agregat, aturan, tanpa ketergantungan basis data), aplikasi (use case, transaksi), dan infrastruktur (SQLx, HTTP Axum).

```
backend/
  crates/
    domain-catalog/       # Katalog
    domain-inventory/     # Inventori
    domain-cart/          # Keranjang
    domain-sales/         # Penjualan (Pesanan, siklus status)
    domain-payment/       # Pembayaran + trait PaymentProvider
    payment-manual/       # Plugin transfer manual
    domain-shipping/      # Pengiriman
    domain-customer/      # Pelanggan
    domain-promotion/     # Promosi
    domain-review/        # Ulasan (1.x)
    domain-store/         # Toko
    domain-admin-access/  # Akses admin
    domain-audit/         # Audit
    notification/         # Notifikasi (pekerja outbox + SMTP)
    reporting/            # Pelaporan (model baca)
    shared-kernel/        # Uang (Rupiah), ID, waktu, error umum
    app-api/              # Binary Axum: rute HTTP, autentikasi, komposisi
    app-worker/           # Pekerja latar: outbox, batas waktu bayar, backup
```

- `shared-kernel` hanya berisi tipe yang benar-benar dipakai bersama (mis. `Rupiah` sebagai bilangan bulat, `OrderId`), agar konteks tidak saling bergantung.
- Frontend Next.js mengikuti pembagian yang sama di folder fitur (`features/catalog`, `features/checkout`, `features/admin/orders`, ...).

## 9. Keputusan terbuka

- Diputuskan: reservasi stok saat pesanan dibuat (BR-003) dan "Selesai" otomatis 7 hari (BR-009).
- Apakah Inventori dan Katalog digabung menjadi satu crate pada awal pengembangan untuk menyederhanakan (usulan: tetap terpisah karena risiko stok).

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Reservasi stok saat pesanan dibuat; status Selesai otomatis 7 hari setelah dikirim | Neppo, Claude |
