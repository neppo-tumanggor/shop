# Visi Bisnis dan Kebutuhan Pemangku Kepentingan

> Acuan: ISO/IEC/IEEE 29148 (Business / Stakeholder Requirements)

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.5 | 2026-12-20 | Neppo | Draf |

## 1. Latar belakang dan masalah

Pedagang yang berjualan di marketplace seperti Tokopedia dan Shopee dikenai potongan (biaya admin dan komisi) pada setiap transaksi. Mereka juga tidak memiliki toko dan data pelanggan sendiri, karena semuanya berada di bawah merek marketplace.

## 2. Visi produk

Menyediakan platform toko online siap pakai yang dibangun dengan kode sendiri, sehingga berbagai jenis pemilik bisnis dapat memiliki toko online milik sendiri tanpa potongan marketplace.

## 3. Model bisnis

- Model: bisnis ke bisnis (B2B). Pemilik bisnis meminta dibuatkan toko online, lalu memakai platform yang sudah tersedia.
- Produk yang dijual di toko: bebas, untuk berbagai jenis bisnis.
- Pengelola toko sehari-hari: pemilik bisnis (klien) sendiri.
- Cara penyediaan: setiap klien mendapat instalasi terpisah di VPS dengan domain milik klien sendiri.
- Proyek berkelanjutan: platform terus dikembangkan dan dirawat setelah klien memakai.
- Sumber pendapatan dari klien:
  - Biaya instalasi (pemasangan toko di VPS dan domain klien)
  - Biaya VPS (server tempat toko berjalan)
  - Biaya maintenance (perawatan, pembaruan, dukungan)
- Tidak ada komisi per transaksi.

## 4. Tujuan bisnis dan indikator keberhasilan

| ID | Tujuan | Indikator (KPI) | Target |
|----|--------|-----------------|--------|
| BG-001 | Pedagang bisa berjualan tanpa potongan marketplace | Komisi per transaksi | 0% |
| BG-002 | Membangun platform toko online berkualitas tinggi yang siap ditawarkan ke calon klien | Target kualitas di dokumen 03 terpenuhi | Siap demo ke calon klien |
| BG-003 | Mendapatkan klien pertama | Jumlah toko klien aktif | Belum ada target angka; saat ini belum ada klien |

## 5. Pemangku kepentingan

| Peran | Kepentingan | Pengaruh |
|-------|-------------|----------|
| Pemilik platform (Neppo) | Menjual, memasang, dan merawat platform | Tinggi |
| Pemilik bisnis (klien) | Punya toko online sendiri, mengelola produk dan pesanan | Tinggi |
| Pembeli akhir | Berbelanja dengan mudah dan aman di toko klien | Sedang |

## 6. Ruang lingkup

### Termasuk (versi awal)
- Toko online yang dapat dipasang untuk banyak pemilik bisnis, masing-masing di VPS dan domainnya sendiri
- Proses instalasi dan pembaruan yang mudah diulang untuk tiap klien
- Pengelolaan toko oleh klien (produk, pesanan)
- Pembayaran manual (misalnya transfer bank dengan konfirmasi)

### Tidak termasuk (versi awal)
- Payment gateway otomatis (direncanakan untuk tahap berikutnya)

## 7. Asumsi dan batasan

- Dibangun dengan kode sendiri, bukan platform jadi.
- Pembayaran manual pada tahap awal.
- Satu instalasi per klien (single-tenant), bukan satu sistem bersama.
- Domain disediakan oleh klien.
- Anggaran dan target waktu peluncuran: _belum ditentukan_.

## 8. Kebutuhan pemangku kepentingan tingkat tinggi

| ID | Kebutuhan | Prioritas |
|----|-----------|-----------|
| SR-001 | Pemilik bisnis dapat memiliki toko online sendiri di VPS dan domainnya sendiri | Wajib |
| SR-002 | Pemilik bisnis dapat mengelola produk dan pesanan tokonya sendiri | Wajib |
| SR-003 | Pembeli dapat memesan dan membayar secara manual | Wajib |
| SR-004 | Toko dapat menjual jenis produk apa pun | Wajib |
| SR-005 | Pemilik platform dapat memasang, memperbarui, dan merawat toko klien dengan mudah | Wajib |

## 9. Lingkungan informasi bisnis

- Toko klien berdiri sendiri, tidak terhubung dengan marketplace pada versi awal.
- Data yang dipertukarkan: email (SMTP klien), DNS domain klien, rekening bank klien untuk transfer manual.
- Sistem lain yang mungkin dipakai klien kemudian: penyedia pembayaran, kurir, akuntansi (melalui plugin atau ekspor CSV).

## 10. Kebijakan dan aturan operasional bisnis

| ID | Aturan |
|----|--------|
| BR-001 | Pesanan baru berstatus "Menunggu pembayaran" sampai admin mengonfirmasi bukti transfer. |
| BR-002 | Pesanan yang tidak dibayar dalam batas waktu yang diatur admin (bawaan 24 jam) dibatalkan otomatis dan reservasi stok dilepas. |
| BR-003 | Stok direservasi (ditahan) saat pesanan dibuat, dikurangi permanen saat pembayaran dikonfirmasi, dan dilepas bila pesanan dibatalkan. Stok tersedia tidak boleh negatif; pesanan ditolak bila stok tersedia tidak cukup. |
| BR-009 | Pesanan berstatus "Dikirim" otomatis menjadi "Selesai" 7 hari setelah dikirim (dapat diatur), kecuali admin menandainya lebih dulu. |
| BR-004 | Harga disimpan dan dihitung dalam rupiah bulat; total = subtotal - diskon + ongkir. |
| BR-005 | Hanya admin dengan peran yang berwenang yang boleh mengonfirmasi pembayaran; setiap konfirmasi dicatat. |
| BR-006 | Data pribadi pembeli hanya dipakai untuk memproses pesanan dan layanan toko, sesuai kebijakan privasi klien. |
| BR-007 | Pemilik platform tidak mengambil komisi dari transaksi toko klien. |
| BR-008 | Ongkir ditentukan dari tarif tetap per wilayah tujuan. Jika wilayah tidak punya tarif, pesanan berstatus "Menunggu ongkir" dan pembeli membayar setelah admin mengisi ongkir. |

## 11. Batasan operasional bisnis

- Satu instalasi untuk satu toko; tidak ada fitur banyak penjual (multi-vendor) dalam satu toko.
- Pembayaran manual pada versi awal; tidak ada pengembalian dana otomatis.
- Ongkir dihitung otomatis dari tarif tetap per wilayah saat checkout; admin dapat mengisi manual bila wilayah belum ada tarifnya.
- Bahasa antarmuka awal: Indonesia. Mata uang: rupiah.
- Harus mematuhi UU No. 27 Tahun 2022 (PDP) dan aturan perdagangan elektronik yang berlaku di Indonesia.

## 12. Mode operasional bisnis

| Mode | Keterangan |
|------|------------|
| Normal | Toko buka, pembeli bisa memesan. |
| Pemeliharaan | Toko menampilkan halaman pemeliharaan saat pembaruan; panel admin tetap bisa diakses Pemilik. |
| Toko tutup sementara | Admin menutup penerimaan pesanan (mis. libur), katalog tetap bisa dilihat. |
| Pemulihan | Setelah insiden, toko dipulihkan dari backup (lihat `06`). |

## 13. Kualitas operasional bisnis

Toko harus cepat, aman, dan selalu tersedia, karena itu pembeda utama dibanding membangun toko sendiri dari awal. Target terukur ada di `03-target-kualitas.md`.

## 14. Struktur bisnis

```
Pemilik platform (Neppo)
  ├── memasang, memperbarui, merawat
  ▼
Klien 1 (VPS + domain sendiri) ── admin toko ── pembeli
Klien 2 (VPS + domain sendiri) ── admin toko ── pembeli
...
```

## 15. Konsep operasional tingkat tinggi dan skenario

### 15.1 Konsep operasional
Calon klien melihat toko demo → sepakat paket → pemilik platform menyiapkan VPS dan memasang toko di domain klien → klien mengisi produk dan pengaturan → toko dibuka → pemilik platform merawat secara berkala sesuai paket maintenance.

### 15.2 Skenario operasional
| ID | Skenario | Pelaku | Alur singkat |
|----|----------|--------|--------------|
| OS-001 | Pemasangan toko baru | Pemilik platform | Siapkan VPS → arahkan DNS → jalankan skrip pasang → buat akun Pemilik toko → serahkan ke klien |
| OS-002 | Belanja dan bayar manual | Pembeli | Cari produk → keranjang → checkout → transfer → unggah bukti → terima email konfirmasi |
| OS-003 | Memproses pesanan | Admin toko | Terima email pesanan → cek mutasi rekening → konfirmasi → isi resi → kirim (isi ongkir hanya bila wilayah belum punya tarif) |
| OS-004 | Pembaruan versi | Pemilik platform | Backup otomatis → jalankan skrip pembaruan → verifikasi → selesai |
| OS-005 | Pemulihan insiden | Pemilik platform | Deteksi → tahan → pulihkan dari backup → beri tahu klien (lihat `06`) |

## 16. Batasan proyek

- Dikerjakan satu orang dibantu AI agent (lihat `07`).
- Anggaran dan target waktu: _belum ditentukan_.
- Kode di GitHub.

## 17. Glosarium dan referensi

- Glosarium: lihat `02-srs.md` bagian 1.3.
- Referensi: ISO/IEC/IEEE 29148:2018 (bagian BRS dan StRS), UU No. 27 Tahun 2022.

## 18. Persetujuan

| Peran | Nama | Tanggal | Tanda tangan |
|-------|------|---------|--------------|
| Pemilik produk | Neppo | | |

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Draf awal dari diskusi | Neppo, Claude |
| 0.2 | 2026-12-20 | Model bisnis, pendapatan, dan tujuan | Neppo, Claude |
| 0.3 | 2026-12-20 | Lengkapi isi BRS/StRS sesuai ISO 29148 (aturan bisnis, mode, skenario, batasan) | Neppo, Claude |
| 0.4 | 2026-12-20 | Ongkir: tarif tetap per wilayah otomatis saat checkout, manual sebagai cadangan | Neppo, Claude |
| 0.5 | 2026-12-20 | Reservasi stok saat pesanan dibuat; status Selesai otomatis 7 hari setelah dikirim | Neppo, Claude |
