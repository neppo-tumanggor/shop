# Software Architecture Document (SAD) — Platform Toko Online v1.0

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.8 | 2026-12-21 | Neppo | Draf |

> Struktur: **arc42** dengan diagram gaya **C4**.
>
> Pembagian dokumen arsitektur:
> - `../04-arsitektur.md` — deskripsi arsitektur resmi (ISO 42010): pemangku kepentingan, sudut pandang, keputusan (ADR). **Sumber kebenaran untuk keputusan.**
> - `sad.md` (dokumen ini) — panduan teknis untuk developer: cara sistem bekerja saat berjalan, konsep lintas modul, dan detail deployment.
> - `domain-map.md`, `context-map.md`, `module-map.md` — rincian domain, hubungan, dan modul. SAD merujuk ke sana, tidak menyalinnya.

## 1. Pendahuluan dan tujuan

### 1.1 Gambaran kebutuhan
Platform toko online single-tenant untuk pemilik bisnis, dengan pembayaran manual, ongkir tarif per wilayah, dan panel admin. Rincian: `prd.md`, `../02-srs.md`.

### 1.2 Tujuan kualitas utama
| Prioritas | Tujuan | Target utama (`03`) |
|-----------|--------|---------------------|
| 1 | Keamanan | 0 celah sedang ke atas, ASVS L2, 2FA admin |
| 2 | Kinerja dan efisiensi | API p95 < 20 ms, LCP < 1,2 s, RAM total < 700 MB |
| 3 | Keandalan | Uptime 99,9 %, RPO 15 menit, RTO 30 menit |
| 4 | Kemudahan pemeliharaan dan pemasangan | Cakupan uji 90 %, pasang < 10 menit |
| 5 | Kemudahan pakai | Lighthouse ≥ 95, checkout < 90 detik |

### 1.3 Pemangku kepentingan
Lihat `../04-arsitektur.md` bagian 1.

## 2. Batasan

| Jenis | Batasan | Sumber |
|-------|---------|--------|
| Teknis | Versi acuan di `engineering-standards.md` bagian 1a. Backend Rust + Axum, PostgreSQL + SQLx, frontend Next.js, Base UI, Tailwind CSS, Lucide, Plus Jakarta Sans | `02` 2.4 |
| Teknis | Satu VPS per klien (2 vCPU / 2 GB acuan), Linux, tanpa Docker dan Valkey di v1.0 | ADR-001, ADR-007, ADR-008 |
| Organisasi | Satu pengembang + AI agent; semua perubahan lewat PR dan CI | `07` bagian 4 |
| Hukum | UU No. 27/2022 (PDP) | `06` |
| Konvensi | SemVer, Conventional Commits, OpenAPI 3, bahasa UI Indonesia | `07` bagian 5 |

## 3. Konteks dan ruang lingkup (C4 level 1)

```
   [Pembeli]          [Admin toko]          [Pemilik platform]
       │ HTTPS             │ HTTPS                │ SSH
       ▼                   ▼                      ▼
 ┌────────────────────────────────────────────────────────┐
 │        Sistem Toko Online (satu instalasi/klien)       │
 └──┬──────────────┬───────────────┬──────────────┬───────┘
    │ SMTP/TLS     │ DNS           │ HTTPS (1.x)  │ HTTPS
    ▼              ▼               ▼              ▼
 [Server SMTP]  [DNS domain]  [Penyedia       [Lokasi backup
  klien          klien]        pembayaran]     di luar VPS]
```

| Mitra | Antarmuka | Data |
|-------|-----------|------|
| Pembeli, admin | Peramban, HTTPS | Halaman, API JSON |
| Pemilik platform | SSH (kunci), skrip `deploy/`, `app-cli` | Pemasangan, pembaruan |
| Server SMTP | SMTP dengan STARTTLS/TLS | Email transaksi |
| Penyedia pembayaran (1.x) | HTTPS + webhook | Status pembayaran |
| Lokasi backup | HTTPS / S3 API (belum diputuskan) | Backup terenkripsi, arsip WAL |

## 4. Strategi solusi

| Tujuan / masalah | Pendekatan |
|------------------|------------|
| Kinerja tinggi di VPS kecil | Backend Rust kompilasi native, Axum async (Tokio), koneksi DB dipool; halaman toko SSR dengan cache singkat; JS klien minimal |
| Kebenaran pesanan dan stok | Logika di agregat domain; transaksi PostgreSQL dengan kunci baris; reservasi stok (`domain-map` bagian 4) |
| Modular dan mudah diuji | Crate per bounded context, lapisan domain murni, aturan dependensi diperiksa CI (`context-map` bagian 5) |
| Efek samping andal (email, audit) | Transactional outbox + pekerja latar dengan coba ulang |
| Bisa ditambah penyedia pembayaran | Trait `PaymentProvider` sebagai ACL |
| Pasang dan perbarui banyak klien | Binary tunggal + build Next.js standalone, skrip idempoten, migrasi berversi |
| Keamanan | Pertahanan berlapis: Caddy (TLS, header, batas laju) → middleware Axum (auth, CSRF, izin) → validasi domain → SQL terparametrisasi |

## 5. Tampilan blok bangunan (building block view)

### 5.1 Level 2: kontainer (C4)

```
                     Internet (HTTPS 443)
                            │
                  ┌─────────▼─────────┐
                  │   Caddy (proxy)   │  TLS otomatis, header keamanan, batas laju, kompresi
                  └───┬───────────┬───┘
          /api/*      │           │   /* (halaman)
                ┌─────▼────┐  ┌───▼────────────┐
                │ app-api  │◄─┤ Next.js (web)  │  SSR toko, panel admin
                │ (Rust)   │  └────────────────┘   memanggil API lewat localhost
                └─────┬────┘
                      │ SQLx (pool)
   ┌──────────────┐   │    ┌──────────────────┐
   │ app-worker   ├───┼───►│   PostgreSQL     │  data + outbox + sesi
   │ (Rust)       │   │    └──────────────────┘
   └──────┬───────┘   │
          │ SMTP      │ file
          ▼           ▼
     [Server SMTP]  [/var/lib/shop/files]  gambar produk, bukti transfer
```

| Kontainer | Teknologi | Tanggung jawab | Port (localhost) |
|-----------|-----------|----------------|------------------|
| Caddy | Caddy 2 | Gerbang HTTPS, file statis `_next/static`, gambar publik | 80, 443 (publik) |
| web | Next.js 16 (Node.js 26 LTS, standalone) — proses terpisah, dimulai ulang systemd | Render halaman toko dan admin | 3000 |
| app-api | Rust, Axum | Semua API dan logika bisnis | 8080 |
| app-worker | Rust, Tokio | Outbox, job terjadwal, email | — |
| PostgreSQL | PostgreSQL 18 | Penyimpanan data | 5432 (hanya localhost) |
| Penyimpanan file | Sistem berkas lokal | Gambar dan bukti transfer | — |

### 5.2 Level 3: komponen
Crate, modul, rute API, dan pekerjaan latar: lihat `module-map.md` bagian 2. Hubungan antarkomponen: `context-map.md`.

## 6. Tampilan saat berjalan (runtime view)

### 6.1 Membuka halaman produk (SSR)
1. Peramban → Caddy → Next.js `GET /p/{slug}`.
2. Next.js (server) memanggil `GET /api/v1/products/{slug}` dan `GET /api/v1/store` ke app-api (localhost, < 5 ms).
3. Next.js merender HTML, di-cache 60 detik per slug (revalidasi saat `ProdukDiubah`).
4. Gambar dilayani `next/image` dalam format WebP/AVIF sesuai ukuran layar.

### 6.2 Checkout (`PlaceOrder`)
```
Pembeli → web → POST /api/v1/orders
app-api: middleware (CSRF, batas laju) → PlaceOrder
  BEGIN
    Cart.take_items
    Catalog.get_variants_for_checkout          (snapshot harga)
    Shipping.quote(alamat)                     (Fixed | NeedsManual)
    Promotion.validate + redeem (bila ada kupon)
    Inventory.reserve (FOR UPDATE, urut id)    → gagal: InsufficientStock → ROLLBACK, 409
    Order::place → status Menunggu pembayaran | Menunggu ongkir
    Payment.create_payment
    Cart.clear
    outbox.write(PesananDibuat | PesananMenungguOngkir)
  COMMIT
← 201 { order_token, instruksi bayar }
app-worker (asinkron): kirim email ke pembeli dan admin
```

### 6.3 Konfirmasi pembayaran (`ConfirmPayment`)
Admin → `POST /api/v1/admin/orders/{id}/payment/confirm` → authenticate + authorize(`OrdersConfirmPayment`) → satu transaksi: `Payment::confirm`, `Order::mark_paid`, `Inventory.commit_reservation`, outbox `PembayaranDikonfirmasi` → COMMIT → worker: email pembeli + entri audit. Konfirmasi ganda (klik dua kali) aman karena operasi idempoten dan status sudah "Dibayar".

### 6.4 Pesanan kedaluwarsa (`ExpireUnpaidOrders`)
Job tiap 5 menit memilih pesanan "Menunggu pembayaran" yang melewati batas waktu (`FOR UPDATE SKIP LOCKED`, per kelompok 100) → `Order::cancel(timeout)` + `Inventory.release_reservation` + `Promotion.revert` + outbox `PesananDibatalkan`.

### 6.5 Pemrosesan outbox
Worker mengambil event belum diproses (`FOR UPDATE SKIP LOCKED`, urut `occurred_at`) → kirim ke konsumen (Notifikasi, Audit) → tandai `processed_at`. Gagal → `attempts + 1`, jadwal ulang dengan jeda bertambah. Konsumen idempoten berdasarkan `event.id`. Dibangunkan segera oleh `LISTEN/NOTIFY`, dengan polling 1 detik sebagai cadangan.

### 6.6 Login admin dengan 2FA
`POST /admin/auth/login` (email + kata sandi, Argon2id, batas laju per IP dan per akun) → token sementara → `POST /admin/auth/totp` (kode TOTP, toleransi ±1 langkah) → sesi dibuat (cookie `HttpOnly; Secure; SameSite=Strict`, kedaluwarsa 8 jam tidak aktif) → event `AdminMasuk`. Gagal berulang → kunci sementara + `AdminGagalMasuk`.

### 6.7 Pembaruan versi (`update.sh`)
Backup → unduh rilis + verifikasi checksum/tanda tangan → hentikan worker → migrasi (hanya menambah/kompatibel mundur) → ganti binary API (systemd restart, < 2 detik) → ganti build web → nyalakan worker → pemeriksaan `/ready`. Gagal → kembalikan binary lama (migrasi bersifat kompatibel mundur sehingga tidak perlu dibalik).

## 7. Tampilan deployment

### 7.1 Satu VPS per klien
| Item | Nilai |
|------|-------|
| OS yang didukung | Ubuntu 26.04 LTS (utama, PostgreSQL 18 bawaan), Ubuntu 24.04 LTS (PostgreSQL 18 dari repo PGDG) |
| Pengguna sistem | `shop` (tanpa login shell) untuk api, worker, web; `postgres` untuk basis data |
| Direktori | `/opt/shop/releases/<versi>/` (binary + build web), `/opt/shop/current` (symlink), `/etc/shop/shop.env` (izin 600), `/var/lib/shop/files/`, `/var/log/shop/` |
| Layanan systemd | `shop-api`, `shop-worker`, `shop-web`, `caddy`, `postgresql`, timer `shop-backup` |
| Port publik | 22 (SSH, kunci saja), 80, 443 |
| Backup | Harian penuh + arsip WAL tiap ≤ 15 menit ke lokasi luar (belum diputuskan) |

### 7.2 Anggaran sumber daya (VPS 2 vCPU / 2 GB)
| Komponen | RAM target | Catatan |
|----------|-----------|---------|
| app-api | 30–80 MB | Pool DB 10 koneksi |
| app-worker | 20–40 MB | |
| Next.js | 150–250 MB | `NODE_OPTIONS=--max-old-space-size=256` |
| PostgreSQL | 200–300 MB | `shared_buffers=256MB`, `max_connections=30` |
| Caddy | 20–40 MB | |
| **Total** | **< 700 MB** | Sisa untuk cache OS (Q-09) |

### 7.3 Lingkungan
Lokal (pengembang) → CI (GitHub Actions, PostgreSQL service) → staging (VPS identik) → produksi per klien. Konfigurasi hanya berbeda lewat `shop.env`.

## 8. Konsep lintas modul (cross-cutting)

### 8.1 Model domain dan uang
- Uang: `Rupiah(i64)`, tanpa pecahan; operasi aritmetika dicek overflow.
- ID: UUID v7 (urut waktu, baik untuk indeks), bertipe per entitas; dibuat di aplikasi atau dengan `uuidv7()` bawaan PostgreSQL 18.
- Waktu: disimpan UTC (`timestamptz`), ditampilkan Asia/Jakarta (atau zona toko). `Clock` disuntikkan agar bisa disimulasikan di uji.

### 8.2 Transaksi dan konkurensi
- Satu use case = satu transaksi. Isolasi `READ COMMITTED` + kunci baris eksplisit untuk stok dan pesanan.
- Kunci diambil dalam urutan tetap (urut ID) untuk mencegah deadlock.
- Job latar memakai `FOR UPDATE SKIP LOCKED`, sehingga aman dijalankan paralel.
- Idempotensi: endpoint yang mengubah uang/stok menerima header `Idempotency-Key`; aksi admin dicek terhadap status saat ini.

### 8.3 Penanganan error
- Domain mengembalikan error bertipe (`thiserror`), tanpa `panic` di jalur normal.
- `app-api` memetakan ke HTTP: validasi 422, tidak ditemukan 404, konflik/stok habis 409, tidak berizin 401/403, batas laju 429, lainnya 500.
- Format: `{ "code", "message" (bahasa Indonesia untuk pengguna), "details" }`. Error 500 tidak membocorkan detail internal; detail masuk log dengan `request_id`.

### 8.4 Keamanan
| Aspek | Penerapan |
|-------|-----------|
| Autentikasi pembeli | Kata sandi Argon2id, sesi cookie, reset lewat email bertoken sekali pakai |
| Autentikasi admin | Kata sandi + TOTP wajib, sesi terpisah dari pembeli |
| Otorisasi | `Permission` per rute admin; cek kepemilikan objek untuk pembeli (pesanan lewat token acak 128-bit) |
| CSRF | Cookie `SameSite` + token CSRF ganda untuk aksi yang mengubah data |
| Header | CSP ketat (nonce untuk skrip Next.js), HSTS, `X-Content-Type-Options`, `Referrer-Policy`, `Permissions-Policy` |
| Input | Validasi di batas API (serde + trait `Validate` dari SPEC-005) dan di domain; SQL selalu terparametrisasi (SQLx) |
| Unggahan | Batas ukuran (5 MB), cek tipe dari isi file, gambar diproses ulang (hapus metadata), disimpan dengan nama acak di luar folder web; bukti transfer hanya bisa diakses admin |
| Rahasia | `shop.env` izin 600; kredensial SMTP terenkripsi AES-256-GCM dengan kunci dari `shop.env` |
| Dependensi | `cargo audit`, `cargo deny`, `npm audit` di CI |

Rincian risiko dan kontrol: `../06-risiko-keamanan.md`.

### 8.5 Validasi
Aturan validasi formulir didefinisikan sekali di backend dan diekspos lewat OpenAPI; frontend memakai skema yang sama untuk validasi instan. Backend tetap memvalidasi ulang.

### 8.6 Logging, metrik, dan pemantauan
- Log JSON terstruktur (`tracing`), dengan `request_id` dari Caddy diteruskan ke API.
- Data pribadi tidak ditulis ke log (email dan ponsel disamarkan).
- Metrik dasar: latensi per rute, jumlah error, panjang antrean outbox, ukuran pool DB; diekspos di endpoint internal.
- Pemantauan uptime eksternal ke `/health` dan peringatan bila outbox menumpuk atau disk > 80 %.

### 8.7 Konfigurasi
- Konfigurasi instalasi (DB, kunci, domain) di `shop.env`; divalidasi saat start (`app-cli check-config`), gagal cepat bila salah.
- Pengaturan toko (tema, rekening, SMTP, batas waktu) di basis data (`domain-store`), diubah lewat admin.

### 8.8 Cache
- Next.js: satu tag cache `catalog`; halaman pertama tanpa filter di-cache 60 detik, pencarian dan filter tidak di-cache. Konsumen outbox `Cache_Refresher` di worker memanggil `POST /internal/revalidate` (Bearer `REVALIDATE_SECRET`) saat `ProdukDiubah`, `KategoriDiubah`, `StokDiubah`, `StokMenipis` sehingga perubahan tampil dalam hitungan detik; kegagalan API dilempar sehingga halaman galat tidak ikut tersimpan. `PengaturanDiubah` ditambahkan SPEC-033.
- app-api: pengaturan toko di memori, disegarkan saat berubah.
- Tanpa cache terdistribusi di v1.0 (Valkey ditunda, ADR-008).

### 8.9 Migrasi basis data
- `sqlx migrate`, satu folder berurutan. Setiap migrasi harus kompatibel mundur dengan versi sebelumnya (expand → migrate → contract dalam dua rilis), agar pembaruan tanpa downtime dan rollback binary aman.
- Awalan tabel per konteks (`catalog_`, `sales_`, ...).

### 8.10 API
- REST/JSON di `/api/v1`, OpenAPI dihasilkan dari kode (`utoipa`), klien TypeScript dihasilkan otomatis.
- Paginasi berbasis kursor untuk daftar besar (pesanan, produk admin).
- Kompresi dan ETag ditangani Caddy/Axum.

### 8.11 Internasionalisasi dan format
Bahasa Indonesia di v1.0; teks UI dikumpulkan dalam satu berkas pesan agar bahasa lain bisa ditambah. Format `Rp 125.000` dan tanggal `20 Des 2026`.

### 8.12 Pengujian
Strategi lengkap di `../05-rencana-uji.md`. Secara arsitektur: domain diuji murni (unit + properti), application dengan repositori palsu, infrastructure dengan PostgreSQL sungguhan (`sqlx::test`), alur penuh dengan Playwright, aturan dependensi dengan uji arsitektur.

### 8.13 Isolasi kegagalan ala Erlang/OTP (ADR-014)

Prinsip dari Erlang/OTP: **"let it crash"**. Kegagalan dibiarkan terjadi pada unit kecil, dibatasi agar tidak menyebar, lalu unit itu dimulai ulang dalam keadaan bersih oleh supervisor. Di Rust prinsip ini diterapkan dalam empat lapis:

| Lapis | Unit yang gagal | Pembatas | Pemulihan | Padanan di Erlang |
|-------|-----------------|----------|-----------|-------------------|
| 0. Klien | Satu toko | VPS terpisah per klien (ADR-001) | — | Node terpisah |
| 1. Permintaan | Satu permintaan HTTP | `CatchPanicLayer` (tower-http) mengubah panic menjadi respons 500; batas waktu per permintaan; batas konkurensi; `statement_timeout` PostgreSQL | Transaksi permintaan itu di-rollback; permintaan lain tetap jalan | Satu proses per permintaan |
| 2. Pekerjaan latar | Satu job (outbox, kedaluwarsa, selesai otomatis, ...) | Setiap job adalah task Tokio terpisah di bawah **supervisor** | Dimulai ulang dengan jeda bertambah (100 ms → maks. 30 s); jika gagal > 5 kali dalam 60 s, job ditandai rusak, peringatan dikirim, job lain tetap jalan | Supervisor `one_for_one` dengan intensitas restart |
| 3. Proses | app-api, app-worker, web | Proses OS terpisah; batas memori systemd (`MemoryMax`) | systemd `Restart=always`, `RestartSec=1`, watchdog (`WatchdogSec`) | Supervisor tingkat aplikasi / heart |

**Mengapa supervisor sendiri, bukan library actor (ractor/kameo):**
- Pekerjaan latar hanya sekitar 6 dan tidak saling berkirim pesan; statusnya sudah di PostgreSQL (outbox, `FOR UPDATE SKIP LOCKED`), jadi job yang dimulai ulang langsung melanjutkan pekerjaannya tanpa kehilangan data.
- Supervisor cukup ±200 baris di atas `tokio::task::JoinSet` dan `tokio_util::sync::CancellationToken`, mudah diuji, tanpa dependensi besar dan tanpa model pemrograman baru untuk dipelajari.
- Jika kelak dibutuhkan actor dengan state di memori (mis. pembaruan stok real-time per toko), library actor dapat ditambahkan lewat ADR baru tanpa mengubah lapis lainnya.

**Syarat agar isolasi bekerja:**
- `panic = "unwind"` di profil rilis (bukan `abort`), agar panic bisa ditangkap per permintaan dan per task.
- Tidak ada state bersama yang bisa rusak saat panic: state bersama hanya di PostgreSQL atau struktur tanpa kunci; kunci tidak dipegang melintasi `.await`.
- Setiap task latar dibuat lewat supervisor, tidak boleh `tokio::spawn` lepas tanpa pengawasan.
- Operasi idempoten (outbox, job) sehingga aman dijalankan ulang setelah restart.
- Pool koneksi DB dipisah: pool API dan pool worker, sehingga job yang macet tidak menghabiskan koneksi untuk pembeli (pola **bulkhead**).
- Panic dicatat dengan `request_id`/nama job dan dihitung di metrik; panic berulang adalah bug yang harus diperbaiki, bukan diabaikan.

**Batasan dibanding BEAM:** di Erlang setiap proses punya heap sendiri, sehingga hampir semua kegagalan terisolasi. Di Rust, kehabisan memori, stack overflow, atau `abort` menjatuhkan seluruh proses; karena itu lapis 3 (systemd) wajib, dan app-api dan app-worker sengaja dipisah menjadi dua proses.

## 9. Keputusan arsitektur

Keputusan resmi: ADR-001 sampai ADR-008 di `../04-arsitektur.md` bagian 5. Keputusan teknis tambahan dari SAD ini (diusulkan untuk dicatat sebagai ADR):

| ID | Keputusan | Alasan | Status |
|----|-----------|--------|--------|
| ADR-009 | Transactional outbox untuk email dan audit | Tidak ada efek samping yang hilang atau terkirim untuk transaksi gagal | **Diterima** (`04-arsitektur.md`) |
| ADR-010 | UUID v7 sebagai kunci utama | Urut waktu, indeks efisien, tidak bisa ditebak | **Diterima** (`04-arsitektur.md`) |
| ADR-011 | Migrasi wajib kompatibel mundur (expand/contract) | Pembaruan < 10 detik dan rollback aman (Q-25) | Diusulkan |
| ADR-012 | Next.js memanggil API lewat localhost, tidak lewat internet | Latensi rendah, API internal tidak perlu dibuka | **Diterima** (`04-arsitektur.md`) |
| ADR-013 | OpenAPI dihasilkan dari kode Rust, klien TS dihasilkan otomatis | Kontrak frontend–backend selalu sinkron | **Diterima** (`04-arsitektur.md`) |
| ADR-014 | Isolasi kegagalan berlapis ala Erlang/OTP dengan supervisor berbasis Tokio (bagian 8.13) | Satu kegagalan tidak mengganggu permintaan, job, atau proses lain | **Diterima** (dicatat di `04`) |
| ADR-015 | Enkripsi rahasia di crate `secret-box` (AES-256-GCM) | Satu implementasi untuk rahasia TOTP dan kredensial SMTP tanpa membebani `shared-kernel` | **Diterima** (`04-arsitektur.md`) |
| ADR-016 | Fondasi frontend: `openapi-fetch`, TanStack Query (admin), `zod`, CSP bernonce hanya `/admin/*` | Klien tipis dari OpenAPI, toko tetap statis dan dapat di-cache | **Diterima** (`04-arsitektur.md`) |

## 10. Kebutuhan kualitas

### 10.1 Pohon kualitas
```
Kualitas
├── Keamanan ─────── Q-18, Q-19, Q-20
├── Kinerja ──────── Q-02 … Q-10
├── Keandalan ────── Q-15, Q-16, Q-17
├── Pemeliharaan ─── Q-21, Q-22, Q-23
├── Portabilitas ─── Q-24, Q-25
└── Interaksi ────── Q-12, Q-13, Q-14
```

### 10.2 Skenario kualitas
| ID | Rangsangan | Respons yang diharapkan | Ukuran |
|----|------------|-------------------------|--------|
| QS-1 | 1.000 pengguna membuka katalog bersamaan | Halaman tetap cepat, tanpa error | p95 API < 20 ms, error < 0,1 % |
| QS-2 | Dua pembeli checkout stok terakhir pada detik yang sama | Tepat satu berhasil, lainnya mendapat pesan stok habis | Stok tidak negatif (TC-009) |
| QS-3 | Server SMTP mati 2 jam | Pesanan tetap berjalan; email terkirim setelah SMTP pulih | 0 email hilang |
| QS-4 | Penyerang mencoba 1.000 kata sandi admin | Diblokir oleh batas laju dan kunci akun; tercatat | 0 login berhasil |
| QS-5 | VPS rusak total | Toko dipulihkan di VPS baru | RTO ≤ 30 menit, RPO ≤ 15 menit |
| QS-6 | Pengembang menambah penyedia pembayaran | Hanya crate plugin baru + konfigurasi | 0 perubahan di `domain-sales` |
| QS-8 | Satu handler panic karena bug, atau job outbox panic berulang | Hanya permintaan itu yang gagal (500); job dimulai ulang; pembeli lain dan job lain tidak terganggu | 0 dampak ke permintaan lain; job pulih < 1 s |
| QS-9 | Proses app-api mati (OOM/kill) | systemd menyalakan ulang; worker dan web tetap hidup | Pulih < 5 s |
| QS-7 | Pembaruan versi saat toko ramai | Pembeli hampir tidak merasakan | Henti < 10 detik |

## 11. Risiko teknis dan utang teknis

| ID | Risiko / utang | Dampak | Penanganan |
|----|----------------|--------|------------|
| TD-1 | Next.js memakan RAM paling banyak | Q-09 terancam | Ukur sejak M1; opsi pindah sebagian halaman ke render Rust bila perlu |
| TD-2 | Tanpa Docker, pemasangan bergantung versi OS | Pemasangan gagal di OS lain | Batasi ke OS yang didukung; uji di CI dengan image OS yang sama |
| TD-3 | Satu VPS = satu titik gagal | Uptime 99,9 % sulit saat insiden VPS | Pemantauan, backup + WAL, prosedur pulih teruji |
| TD-4 | Penyimpanan file lokal | Hilang bila disk rusak | Ikut backup; adaptor `FileStore` siap diganti object storage |
| TD-5 | Lokasi backup belum diputuskan | RPO/RTO belum bisa diuji | Putuskan sebelum M5 |
| TD-6 | Kode dari AI agent | Kualitas tidak merata | Aturan kerja `07`, uji mutasi modul berisiko, tinjauan |

## 12. Glosarium
Lihat `domain-map.md` bagian 7 (bahasa bersama) dan `../02-srs.md` bagian 1.3.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Selaraskan versi: Next 16 / Node 26, PostgreSQL 18, Ubuntu 26.04 LTS | Neppo, Claude |
| 0.3 | 2026-12-20 | Isolasi kegagalan ala Erlang/OTP (ADR-014) | Neppo, Claude |
| 0.4 | 2026-12-20 | ADR-010 diterima (SPEC-002) | Neppo, Claude |
| 0.5 | 2026-12-20 | ADR-009 diterima (SPEC-004) | Neppo, Claude |
| 0.6 | 2026-12-20 | ADR-012 dan ADR-013 diterima; validasi tanpa crate validator (SPEC-005) | Neppo, Claude |
| 0.7 | 2026-12-20 | ADR-015 diterima (SPEC-006) | Neppo, Claude |
| 0.8 | 2026-12-21 | ADR-016 diterima (SPEC-007) | Neppo, Claude |
| 0.9 | 2026-12-25 | SPEC-013: 8.8 cache bertag dan Cache_Refresher | Claude |
