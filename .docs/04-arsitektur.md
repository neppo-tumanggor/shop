# Deskripsi Arsitektur

> Acuan: ISO/IEC/IEEE 42010:2022 (Deskripsi Arsitektur)

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.12 | 2026-12-21 | Neppo | Draf |

## 0. Identifikasi dan gambaran deskripsi arsitektur

- **Entitas yang dideskripsikan:** platform toko online single-tenant (satu instalasi per klien).
- **Tujuan dokumen:** menjadi acuan desain, pengembangan oleh AI agent, peninjauan, dan perawatan.
- **Ruang lingkup:** perangkat lunak (backend, frontend, basis data), lingkungan deployment di VPS, dan antarmuka ke sistem luar. Tidak mencakup infrastruktur milik penyedia VPS.
- **Referensi:** `01`, `02`, `03`, `05`, `06`; ISO/IEC/IEEE 42010:2022.
- **Dokumen pendukung untuk developer:** `docs-dev/sad.md` (arc42/C4: runtime, deployment, konsep lintas modul), `docs-dev/domain-map.md`, `docs-dev/context-map.md`, `docs-dev/module-map.md`. Keputusan resmi tetap dicatat di dokumen ini.

## 1. Pemangku kepentingan dan kepentingannya

| Pemangku kepentingan | Peran menurut 42010 | Kepentingan (concern) |
|----------------------|---------------------|-----------------------|
| Pemilik platform (Neppo) | Pemilik, pemasok, pengembang, operator, perawat | C-01, C-02, C-03, C-05, C-06, C-07 |
| Pemilik bisnis (klien) | Pengakuisisi, pengguna (admin) | C-01, C-04, C-05, C-08 |
| Pembeli | Pengguna | C-01, C-04, C-08 |
| AI agent | Pembangun | C-06, C-07 |
| Regulator (UU PDP) | Pihak berkepentingan | C-05, C-08 |

### 1.1 Daftar kepentingan

| ID | Kepentingan |
|----|-------------|
| C-01 | Kinerja dan efisiensi sumber daya VPS (`03` Q-02 sampai Q-10) |
| C-02 | Kemudahan pemasangan dan pembaruan untuk banyak klien |
| C-03 | Keandalan, backup, dan pemulihan |
| C-04 | Kemudahan pakai di ponsel dan desktop |
| C-05 | Keamanan dan pelindungan data pribadi |
| C-06 | Kemudahan pemeliharaan, modularitas, dan pengujian |
| C-07 | Kemampuan menambah penyedia pembayaran dan fitur tanpa mengubah inti |
| C-08 | Kebenaran data pesanan, stok, dan pembayaran |

## 1a. Spesifikasi sudut pandang (viewpoint)

| Sudut pandang | Kepentingan yang dijawab | Jenis model | Notasi |
|---------------|--------------------------|-------------|--------|
| VP-01 Konteks | C-02, C-05 | Diagram konteks | Diagram kotak-panah (gaya C4 level 1) |
| VP-02 Komponen | C-06, C-07 | Diagram komponen, tabel tanggung jawab | Gaya C4 level 2 dan 3 |
| VP-03 Informasi | C-05, C-08 | Model entitas-relasi, aturan data | Daftar entitas dan relasi |
| VP-04 Perilaku | C-01, C-08 | Diagram urutan alur utama | Urutan langkah bernomor |
| VP-05 Deployment | C-01, C-02, C-03 | Diagram deployment, tabel layanan | Diagram kotak, tabel |
| VP-06 Keamanan | C-05 | Batas kepercayaan, daftar kontrol | Tabel, rujukan ke `06` |

Aturan: setiap tampilan di bagian 3 mengikuti satu sudut pandang di atas.

## 2. Gambaran sistem dan konteks

Satu instalasi melayani satu toko (single-tenant) di VPS milik/disewa untuk klien.

```
Pembeli / Admin (peramban)
        │ HTTPS (domain klien)
        ▼
   Reverse proxy (Caddy atau Nginx, TLS otomatis)
        │
        ├──► Frontend Next.js  (halaman toko + panel admin)
        │          │ REST API (JSON)
        └──────────┴──► Backend Rust (Axum)
                              │
                              ├──► PostgreSQL (data)
                              ├──► Penyimpanan file (gambar produk, bukti transfer)
                              └──► Server SMTP (email)
```

## 3. Sudut pandang dan tampilan

### 3.1 Tampilan konteks
- Sistem eksternal: server SMTP klien, penyedia pembayaran (melalui plugin, tahap berikutnya).
- Domain dan DNS dikelola klien, diarahkan ke VPS.

### 3.2 Tampilan komponen
| Komponen | Tanggung jawab |
|----------|----------------|
| Frontend Next.js | Render halaman toko (SSR untuk SEO dan kecepatan), panel admin. Base UI + Tailwind CSS + Lucide. Tidak mengakses basis data. |
| Backend Axum | REST API, autentikasi, otorisasi per peran, seluruh logika bisnis |
| Modul katalog | Produk, kategori, varian, stok |
| Modul pesanan | Keranjang, checkout, status pesanan, tarif ongkir per wilayah, ongkir manual cadangan, resi |
| Modul pembayaran | Antarmuka plugin pembayaran; plugin pertama: transfer manual + bukti |
| Modul notifikasi | Antrean email dan pengiriman via SMTP |
| Modul admin | Pengguna admin, peran, pengaturan toko, laporan |
| Pekerja latar (background job) | Kirim email, bersihkan sesi, backup terjadwal |

### 3.3 Tampilan data
- PostgreSQL diakses lewat SQLx; perubahan skema memakai migrasi SQLx yang berversi.
- Entitas utama: produk, kategori, varian, pelanggan, alamat, pesanan, item pesanan, pembayaran, pengiriman, kupon, ulasan, admin, peran, pengaturan.
- Uang disimpan sebagai bilangan bulat (rupiah), bukan pecahan.
- Kredensial SMTP disimpan terenkripsi.

Model entitas-relasi (ringkas):

```
Kategori 1─* Produk 1─* Varian
Pelanggan 1─* Alamat
Pelanggan 1─* Pesanan 1─* ItemPesanan *─1 Varian
Pesanan 1─1 Pembayaran 1─* BuktiTransfer
Pesanan 1─1 Pengiriman
Pesanan *─0..1 Kupon
Produk 1─* Ulasan *─1 Pelanggan
Admin *─1 Peran ; Admin 1─* LogAudit
```

### 3.3a Tampilan perilaku (VP-04)

**Checkout dan pembayaran manual**
1. Pembeli mengirim keranjang ke `POST /orders` (Next.js → Axum).
2. Backend memvalidasi harga dan stok dari basis data (bukan dari peramban), menghitung total, lalu dalam satu transaksi dengan kunci baris: mereservasi stok dan menyimpan pesanan berstatus "Menunggu pembayaran" (atau "Menunggu ongkir").
3. Modul notifikasi memasukkan email ke antrean; pekerja latar mengirim via SMTP.
4. Pembeli mengunggah bukti ke `POST /orders/{id}/payment-proofs`; file divalidasi dan disimpan.
5. Admin mengonfirmasi `POST /orders/{id}/payment/confirm`; dalam satu transaksi dengan kunci baris: ubah reservasi menjadi pengurangan stok permanen, ubah status "Dibayar", tulis log audit dan event ke outbox.
6. Jika lewat batas waktu tanpa pembayaran, pekerja latar membatalkan pesanan dan melepas reservasi stok (BR-002).
7. Pekerja latar mengubah pesanan "Dikirim" menjadi "Selesai" setelah 7 hari (BR-009).

**Antarmuka plugin pembayaran (ADR-005)**
- Trait Rust `PaymentProvider` dengan operasi: `create_payment`, `handle_callback`, `get_status`, `refund` (opsional).
- Plugin pertama: `ManualTransfer`. Plugin baru dikompilasi ke dalam binary dan diaktifkan lewat konfigurasi.
- Antarmuka diberi versi; perubahan yang merusak menaikkan versi MAJOR.

### 3.4 Tampilan deployment
- Satu VPS per klien, Linux.
- Paket layanan: backend Rust (binary tunggal), Next.js (Node.js, mode standalone), PostgreSQL, reverse proxy dengan TLS otomatis.
- Tahap awal: dipasang langsung di VPS. Backend Rust dan Next.js dijalankan sebagai layanan systemd, PostgreSQL dan Caddy dipasang dari paket sistem. Langkah pemasangan didokumentasikan dan dibuat skrip agar bisa diulang.
- Sesi pengguna disimpan di PostgreSQL.
- Tahap berikutnya: Docker Compose untuk pemasangan yang seragam di semua klien, dan Valkey untuk cache serta sesi bila beban meningkat.
- Backup harian basis data dan folder file ke lokasi di luar VPS.

### 3.5 Tampilan keamanan
- HTTPS wajib; cookie sesi HttpOnly, Secure, SameSite.
- Kata sandi di-hash dengan Argon2; batas percobaan login.
- Validasi input di backend; query terparametrisasi melalui SQLx.
- Perlindungan CSRF untuk aksi yang mengubah data.
- Detail risiko dan kontrol di `06-risiko-keamanan.md`.

### 3.6 Aturan kesesuaian antar-tampilan (correspondence)

- Setiap komponen di VP-02 dipasang di salah satu layanan VP-05.
- Setiap entitas VP-03 dimiliki tepat satu modul backend VP-02.
- Setiap alur VP-04 hanya memakai komponen yang ada di VP-02.
- Setiap batas kepercayaan VP-06 (internet → Caddy → Next.js/Axum → PostgreSQL) memiliki kontrol di `06`.

## 4. Teknologi yang dipakai

| Lapisan | Teknologi | Alasan |
|---------|-----------|--------|
| Backend | Rust + Axum | Kinerja tinggi, hemat memori di VPS |
| Akses data | SQLx | Query SQL diperiksa saat kompilasi, ringan |
| Basis data | PostgreSQL | Andal, transaksi kuat, umum dipakai |
| Frontend | Next.js | SSR untuk SEO, ekosistem React |
| Komponen UI | Base UI | Komponen headless yang aksesibel |
| Styling | Tailwind CSS | Cepat dan konsisten; tema per klien lewat variabel |
| Ikon | Lucide | Ringan dan konsisten |
| Font | Plus Jakarta Sans (next/font) | Modern, dirancang di Indonesia, gratis (OFL); di-host sendiri agar cepat |
| Reverse proxy | Caddy atau Nginx | TLS otomatis untuk domain klien |

## 5. Keputusan arsitektur (ADR)

| ID | Keputusan | Alternatif | Alasan | Konsekuensi |
|----|-----------|------------|--------|-------------|
| ADR-001 | Satu instalasi per klien (single-tenant) | Multi-tenant satu sistem | Domain sendiri, data terpisah, sesuai model biaya VPS | Perlu otomasi pemasangan dan pembaruan |
| ADR-002 | Backend Rust + Axum | Node.js, Go, PHP | Kinerja dan efisiensi VPS | Kurva belajar lebih tinggi |
| ADR-003 | PostgreSQL + SQLx | SeaORM, Diesel | SQL eksplisit dan diperiksa saat kompilasi | Query ditulis manual |
| ADR-004 | Next.js hanya lewat API, tanpa akses basis data | Next.js mengakses DB langsung | Logika bisnis terpusat di Rust | Semua fitur butuh endpoint API |
| ADR-005 | Pembayaran sebagai plugin | Kode pembayaran tertanam | Penyedia pembayaran bisa ditambah tanpa ubah inti | Perlu antarmuka plugin yang stabil |
| ADR-006 | Ongkir dari tarif tetap per wilayah, manual sebagai cadangan | Integrasi API kurir; ongkir manual saja | Pembeli bisa langsung bayar (fastpath) tanpa ketergantungan API pihak ketiga | Admin perlu mengisi tabel tarif; tarif bisa kurang akurat dibanding API kurir |
| ADR-007 | Tahap awal tanpa Docker; pakai systemd dan skrip pemasangan | Docker Compose sejak awal | Lebih sederhana dan hemat RAM untuk mulai | Pemasangan bergantung pada versi OS VPS; Docker dipertimbangkan lagi nanti |
| ADR-014 | Isolasi kegagalan berlapis ala Erlang/OTP ("let it crash"): kegagalan satu permintaan, satu pekerjaan latar, atau satu proses tidak mengganggu yang lain; supervisor sendiri berbasis Tokio, tanpa library actor | Beralih ke Elixir/Erlang; library actor (ractor, kameo) | Mendapat ketahanan ala OTP dengan tetap memakai Rust; pekerjaan latar sedikit dan statusnya di PostgreSQL sehingga tidak butuh actor dan pesan | Isolasi tidak sekuat BEAM: panic pada thread runtime tertangkap, tetapi kehabisan memori atau abort menjatuhkan proses, sehingga lapis proses (systemd) tetap wajib. Rincian: `docs-dev/sad.md` bagian 8.13 |
| ADR-008 | Sesi disimpan di PostgreSQL, tanpa Valkey dulu | Valkey untuk sesi dan cache | Lebih sedikit layanan yang dirawat | Valkey ditambah jika kinerja membutuhkan |
| ADR-010 | Kunci utama UUID v7, ID bertipe per entitas di `shared-kernel` | `bigserial`; UUID v4 | Urut waktu sehingga indeks B-tree efisien, tidak bisa ditebak, bisa dibuat di aplikasi sebelum insert; `uuidv7()` bawaan PostgreSQL 18 | Kolom 16 byte; urutan waktu terlihat dari ID (diterima, bukan data rahasia) |
| ADR-009 | Transactional outbox: event ditulis di transaksi yang sama dengan perubahan data, diantar worker secara minimal-sekali dengan konsumen idempoten berdasarkan id event | Panggilan langsung ke email/audit dalam use case; antrean pesan eksternal (Valkey/Redis/RabbitMQ) | Tidak ada email atau log audit untuk transaksi yang gagal dan tidak ada yang hilang untuk yang berhasil, tanpa layanan tambahan (ADR-007, ADR-008) | Event bisa terkirim lebih dari sekali sehingga konsumen wajib idempoten; urutan antar-event tidak dijamin; tabel `outbox_events` perlu retensi |
| ADR-012 | Next.js memanggil API lewat localhost, bukan lewat internet; API terikat ke loopback secara bawaan | Next.js memanggil API lewat domain publik; API terbuka ke internet | Latensi rendah, satu hop lebih sedikit, dan jalur internal (`/internal/*`, `ready`) tidak perlu terbuka; jangkauan serangan lebih kecil | Next.js dan API harus berjalan di VPS yang sama; Caddy wajib menyaring jalur internal |
| ADR-013 | OpenAPI dihasilkan dari kode Rust (`utoipa`) dan klien TypeScript dihasilkan otomatis dari dokumennya | Dokumen ditulis tangan; klien ditulis tangan | Kontrak frontend dan backend tidak bisa berselisih; CI menggagalkan perubahan yang tidak sinkron (Q-11) | Setiap endpoint wajib dianotasi; ada langkah generate di CI dan pengembangan |
| ADR-015 | Enkripsi rahasia (kunci `APP_SECRET_KEY`, AES-256-GCM) berada di crate infrastruktur `secret-box` yang hanya bergantung pada `shared-kernel`, dipakai `domain-admin-access` (rahasia TOTP) dan `domain-store` (kredensial SMTP) | Menaruhnya di `shared-kernel`; menyalin kode di tiap domain | Satu implementasi yang diuji dan diaudit; `shared-kernel` tetap kecil dan tanpa dependensi kripto; arah dependensi domain tetap bersih | Satu crate tambahan; graf dependensi dan uji arsitektur harus diperbarui |
| ADR-016 | Fondasi frontend: klien API `openapi-typescript` + `openapi-fetch` (tipe di-commit, CI membandingkan hasil regenerasi); TanStack Query hanya untuk panel admin; validasi formulir `zod` dengan fixture bersama backend; CSP bernonce per permintaan hanya untuk `/admin/*` lewat `proxy.ts`, toko tetap statis; jalur peramban ke API lewat `/api/v1/*` pada origin yang sama (rewrites di pengembangan, Caddy di produksi); kode QR 2FA dengan `uqr` dimuat malas | `orval`/`@hey-api/openapi-ts`; fetch manual di `useEffect`; nonce di seluruh situs; rewrites Next.js di produksi | Kode hasil generate kecil dan kontrak tidak bisa berselisih (ADR-013); toko tetap bisa di-cache (Q-03); cookie sesi `__Host-` ikut terkirim karena satu origin | Panel admin selalu dinamis; CSP toko dipasang Caddy (SPEC-040); `style-src 'unsafe-inline'` dipertahankan karena Next.js dan Base UI menyisipkan gaya inline |
| ADR-017 | Penyimpanan berkas (gambar produk, kelak bukti transfer) berada di crate infrastruktur `file-store` yang hanya bergantung pada `shared-kernel`: antarmuka `FileStore` dengan adaptor sistem berkas lokal (`FILE_STORE_ROOT`, tulis atomik, izin `0640`, tanpa mengikuti tautan simbolik) dan adaptor memori untuk uji; dipakai `domain-catalog` (SPEC-011) dan kelak `domain-payment` (SPEC-024) | Menaruhnya di `domain-catalog`; basis data (`bytea`) atau objek S3 sejak awal | Dua konteks memakai kode yang sama tanpa saling bergantung (`context-map.md` 5); berkas di luar folder web dan di luar basis data menjaga ukuran backup dan RAM tetap kecil; antarmuka memungkinkan pindah ke penyimpanan objek tanpa mengubah domain | Satu crate tambahan; folder berkas harus ikut backup dan izin diatur (SPEC-040, SPEC-042); berkas dan baris basis data direkonsiliasi pembersihan berkala, bukan satu transaksi |

## 5a. Alasan arsitektur (rationale)

- Rust + SSR Next.js dipilih untuk menjawab C-01 yang menjadi prioritas utama (`03` bagian 2).
- Single-tenant menjawab C-05 (data klien terpisah fisik) dan model bisnis per VPS, dengan biaya pada C-02 yang dijawab lewat skrip pemasangan.
- Logika bisnis terpusat di Rust menjawab C-08 dan C-06: satu tempat untuk aturan harga, stok, dan pembayaran.

## 5b. Isu dan ketidakkonsistenan yang diketahui

- Next.js menambah pemakaian RAM (sekitar 150 sampai 250 MB); target Q-09 sudah memperhitungkannya, tetapi perlu diverifikasi di M1.
- Tanpa Docker, pemasangan bergantung pada versi OS; dibatasi dengan mendukung satu atau dua distribusi saja.
- Lokasi backup belum ditentukan (lihat keputusan terbuka).

## Keputusan terbuka

- **Lokasi penyimpanan backup di luar VPS:** belum ditentukan (pilihan: object storage seperti Cloudflare R2 atau Backblaze B2, atau VPS kedua). Wajib diputuskan sebelum rilis pertama ke klien.

## 6. Keterkaitan dengan kebutuhan

| Kebutuhan | Komponen |
|-----------|----------|
| FR-001 sampai FR-010 | Frontend, modul katalog, modul pesanan |
| FR-020 sampai FR-025 | Modul pembayaran, modul pesanan |
| FR-030 sampai FR-037 | Modul admin, frontend panel admin |
| FR-040 sampai FR-042 | Modul notifikasi, pekerja latar |
| FR-050 sampai FR-052 | Deployment, pekerja latar |
| Q-02 sampai Q-06 | Backend Rust, SSR Next.js |

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Draf awal | Neppo, Claude |
| 0.2 | 2026-12-20 | Docker dan Valkey ditunda ke tahap berikutnya | Neppo, Claude |
| 0.3 | 2026-12-20 | Lengkapi sesuai ISO 42010: identifikasi, kepentingan, sudut pandang, perilaku, kesesuaian, alasan, isu | Neppo, Claude |
| 0.4 | 2026-12-20 | Ongkir: tarif tetap per wilayah otomatis saat checkout, manual sebagai cadangan | Neppo, Claude |
| 0.5 | 2026-12-20 | Reservasi stok saat pesanan dibuat; status Selesai otomatis 7 hari setelah dikirim | Neppo, Claude |
| 0.6 | 2026-12-20 | Isolasi kegagalan ala Erlang/OTP (ADR-014) | Neppo, Claude |
| 0.7 | 2026-12-20 | ADR-010 (UUID v7) diterima lewat SPEC-002 | Neppo, Claude |
| 0.8 | 2026-12-20 | ADR-009 (transactional outbox) diterima lewat SPEC-004 | Neppo, Claude |
| 0.9 | 2026-12-20 | ADR-012 dan ADR-013 diterima lewat SPEC-005 | Neppo, Claude |
| 0.10 | 2026-12-20 | ADR-015 (`secret-box`) diterima lewat SPEC-006 | Neppo, Claude |
| 0.11 | 2026-12-21 | ADR-016 (fondasi frontend) diterima lewat SPEC-007 | Neppo, Claude |
| 0.12 | 2026-12-21 | ADR-017 (`file-store`) diterima lewat SPEC-011 | Neppo, Claude |
