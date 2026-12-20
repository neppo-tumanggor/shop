# Rencana Proyek dan Rilis

> Acuan: ISO/IEC/IEEE 12207:2017 (Proses Siklus Hidup Perangkat Lunak) dan ISO/IEC/IEEE 16326:2019 (isi Rencana Manajemen Proyek)

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.3 | 2026-12-20 | Neppo | Draf |

## 1. Ringkasan proyek

Membangun platform toko online berkualitas tinggi (Rust/Axum, PostgreSQL + SQLx, Next.js) yang dipasang per klien di VPS dengan domain sendiri. Target pertama: versi 1.0 yang siap didemokan ke calon klien. Lihat `01` sampai `06`.

### 1.1 Referensi
`01` sampai `06`; ISO/IEC/IEEE 12207:2017; ISO/IEC/IEEE 16326:2019.

## 1a. Pemetaan proses ISO/IEC/IEEE 12207

| Kelompok proses | Proses | Penerapan di proyek ini |
|-----------------|--------|-------------------------|
| Perjanjian | Akuisisi | Pemakaian layanan VPS, GitHub, SMTP (lihat `06` 5.19) |
| | Pasokan | Kontrak dengan klien: instalasi, VPS, maintenance |
| Pemampu organisasi | Manajemen model siklus hidup | Bagian 2 |
| | Manajemen infrastruktur | Bagian 2a |
| | Manajemen portofolio | Satu produk; prioritas di `01` |
| | Manajemen sumber daya manusia | Bagian 4 |
| | Manajemen kualitas | `03`, bagian 8a |
| | Manajemen pengetahuan | `.docs`, `.docs-master`, ADR |
| Manajemen teknis | Perencanaan proyek | Dokumen ini |
| | Penilaian dan kendali proyek | Bagian 8b |
| | Manajemen keputusan | ADR di `04`, keputusan terbuka |
| | Manajemen risiko | Bagian 8c, `06`, `05` 2a |
| | Manajemen konfigurasi | Bagian 5 |
| | Manajemen informasi | Bagian 8d |
| | Pengukuran | `03` bagian 1c, `05` 3.4 |
| | Penjaminan kualitas | Bagian 8a |
| Teknis | Analisis misi bisnis, kebutuhan pemangku kepentingan | `01` |
| | Definisi dan analisis kebutuhan sistem | `02` |
| | Definisi arsitektur, definisi desain | `04` |
| | Analisis sistem | `04` bagian 5a dan 5b |
| | Implementasi, integrasi | M1 sampai M5 |
| | Verifikasi | `05`, `02` bagian 8 |
| | Transisi | Bagian 6a (penyerahan ke klien) |
| | Validasi | UAT dan uji dengan calon klien (M6, M7) |
| | Operasi, pemeliharaan | Bagian 8 |
| | Penghentian (disposal) | Bagian 9 |

## 2. Model siklus hidup

- Iteratif dengan siklus (sprint) 1 minggu.
- Dikerjakan oleh satu orang (Neppo) dibantu AI agent sebagai pelaksana pengkodean.
- Setiap siklus: pilih kebutuhan dari SRS → AI agent mengerjakan di branch terpisah → CI menjalankan uji, lint, dan audit → Neppo meninjau dan menggabungkan.

## 2a. Infrastruktur, metode, dan alat

| Kebutuhan | Alat |
|-----------|------|
| Repositori dan pull request | GitHub (privat) |
| CI | GitHub Actions |
| Pelacakan pekerjaan dan cacat | GitHub Issues dan Projects |
| Pengembangan | Rust 1.100 (edisi 2024), Node.js 26 LTS, PostgreSQL 18, AI agent (versi lengkap: `docs-dev/engineering-standards.md` bagian 1a) |
| Staging | VPS 2 vCPU / 2 GB |
| Uji | lihat `05` bagian 3 |
| Dokumentasi | `.docs` (Markdown, berversi di repositori) |

## 2b. Kriteria penerimaan produk

Versi 1.0 diterima jika kriteria keluar di `05` bagian 5 terpenuhi dan Neppo menyetujui laporan penyelesaian uji.

## 3. Tahapan dan tonggak

Durasi dalam minggu adalah perkiraan; tanggal ditetapkan setelah target demo diputuskan.

| Tahap | Isi | Keluaran | Perkiraan | Status |
|-------|-----|----------|-----------|--------|
| M0. Dokumen | Visi, SRS, kualitas, arsitektur, uji, risiko, rencana | `.docs` 01 sampai 07 | Selesai | Selesai |
| M1. Fondasi | Repositori, CI (uji, lint, audit, cakupan), kerangka Axum + Next.js, skema awal dan migrasi, autentikasi + 2FA admin | Aplikasi kosong yang bisa dipasang | 2 minggu | Belum |
| M2. Katalog | Produk, kategori, varian, stok, gambar, pencarian dan filter, panel admin produk | FR-001 sampai FR-004, FR-030, FR-031 | 2 minggu | Belum |
| M3. Pesanan dan pembayaran | Keranjang, checkout, antarmuka plugin pembayaran, transfer manual + bukti, tarif ongkir per wilayah + ongkir manual cadangan, resi | FR-005, FR-006, FR-020 sampai FR-027, FR-032 | 2 minggu | Belum |
| M4. Akun, email, dan admin | Akun pembeli, SMTP dan email, peran admin, log audit, laporan, kupon, tampilan toko, hak data pribadi | FR-007 sampai FR-009, FR-033 sampai FR-044 | 2 minggu | Belum |
| M5. Operasional | Skrip pasang dan pembaruan, backup + WAL, monitoring, pengerasan server | FR-050 sampai FR-052 | 1 minggu | Belum |
| M6. Kualitas dan rilis | Uji beban, Lighthouse, ZAP, ASVS L2, UAT, perbaikan | Laporan uji, versi 1.0.0 | 2 minggu | Belum |
| M7. Demo | Toko demo dengan data contoh untuk calon klien | Toko demo daring | 1 minggu | Belum |

Total perkiraan: sekitar 12 minggu kerja penuh setelah M0.

### 3.1 Perkiraan dan sumber daya
- Perkiraan upaya: sekitar 12 minggu kerja penuh (sekitar 480 jam) untuk M1 sampai M7, termasuk tinjauan kode oleh Neppo.
- Jam per minggu dan tanggal target: _ditunda_; jadwal kalender dihitung setelah diputuskan.
- Anggaran: _belum ditentukan_. Komponen biaya: VPS staging, langganan AI agent, domain demo, layanan SMTP, uji penetrasi pihak ketiga (opsional).

## 4. Tim dan tanggung jawab

| Peran | Nama | Tanggung jawab |
|-------|------|----------------|
| Pemilik produk dan pengembang utama | Neppo | Menentukan prioritas, meninjau dan menyetujui semua perubahan, menguji penerimaan, memasang ke klien |
| AI agent | - | Menulis kode, uji, dan dokumentasi berdasarkan `.docs`; tidak menggabungkan ke branch utama tanpa persetujuan Neppo |

Aturan kerja dengan AI agent:
- `.docs` adalah sumber kebenaran. AI agent wajib merujuk ID kebutuhan (FR, Q, RISK) di setiap perubahan.
- Setiap perubahan lewat pull request dan wajib lolos CI.
- Perubahan pada keamanan, pembayaran, dan migrasi basis data wajib ditinjau baris per baris oleh Neppo.
- Rahasia (kunci, kata sandi, akses VPS klien) tidak pernah diberikan ke AI agent.

## 5. Manajemen konfigurasi dan versi

- Repositori: GitHub (privat). CI memakai GitHub Actions.
- Branch: `main` selalu siap rilis; pekerjaan di branch `fitur/...` atau `perbaikan/...`; digabung lewat pull request.
- Penomoran versi: Semantic Versioning (`MAJOR.MINOR.PATCH`).
- Pesan commit: Conventional Commits (`feat:`, `fix:`, `docs:`, ...).
- Migrasi basis data berversi (SQLx) dan selalu bisa dijalankan maju dari versi mana pun yang didukung.
- Setiap rilis diberi tag, catatan rilis, checksum, dan laporan uji.

## 6. Rencana rilis

| Versi | Isi utama | Tanggal | Kriteria rilis |
|-------|-----------|---------|----------------|
| 0.1.0 | M1: fondasi yang bisa dipasang | _belum ditentukan_ | CI hijau, bisa dipasang di staging |
| 0.5.0 | M2 + M3: bisa berbelanja sampai pembayaran manual | _belum ditentukan_ | Kasus uji M2 dan M3 lulus |
| 1.0.0 | Semua FR Wajib, target kualitas tercapai | _belum ditentukan_ | Kriteria keluar di `05` terpenuhi |
| 1.x | Plugin penyedia pembayaran, Docker, Valkey | Setelah 1.0 | Per fitur |

## 7. Manajemen perubahan

- Perubahan kebutuhan dicatat dulu di `.docs` (naikkan versi dokumen dan isi riwayat perubahan), baru dikerjakan.
- Perubahan besar (arsitektur, teknologi) dicatat sebagai ADR baru di `04`.
- Pembaruan ke klien memakai skrip pembaruan, dengan backup otomatis sebelum pembaruan.

## 6a. Penyerahan produk ke klien (transisi)

1. Siapkan VPS dan DNS klien (OS-001 di `01`).
2. Jalankan skrip pasang, buat akun Pemilik toko, aktifkan 2FA.
3. Atur SMTP dan rekening transfer bersama klien.
4. Serahkan panduan admin dan tanda tangani perjanjian layanan serta perjanjian pemrosesan data.
5. Catat versi terpasang dan jadwal maintenance.

## 8. Pemeliharaan dan dukungan pascarilis

- Pembaruan keamanan dirilis secepatnya (versi PATCH).
- Pembaruan fitur dirilis berkala (versi MINOR).
- Setiap klien dipantau uptime dan sumber dayanya.
- Layanan maintenance mencakup pembaruan, backup, pemantauan, dan dukungan sesuai paket yang disepakati dengan klien.

## 8a. Penjaminan kualitas
- Setiap PR: CI hijau (uji, lint, audit, cakupan) dan tinjauan Neppo.
- Setiap akhir tahap: tinjauan apakah keluaran tahap sesuai `02` dan `03`.
- Sebelum rilis: kriteria keluar di `05` dan daftar periksa ASVS.

## 8b. Penilaian dan kendali proyek
- Tinjauan mingguan di akhir sprint: kebutuhan selesai, cacat terbuka, status target kualitas, risiko.
- Indikator: jumlah FR "Wajib" selesai dibanding rencana, cacat terbuka per tingkat, hasil CI.
- Jika tahap terlambat lebih dari 1 minggu, ruang lingkup tahap ditinjau ulang (pindahkan kebutuhan "Sebaiknya" ke 1.x).

## 8c. Risiko proyek
| ID | Risiko | K | D | Penanganan |
|----|--------|---|---|------------|
| PR-01 | Waktu satu orang terbatas | 4 | 4 | Prioritaskan FR "Wajib"; otomasi maksimal |
| PR-02 | Kode AI agent tidak sesuai atau tidak aman | 3 | 5 | Aturan kerja AI agent (bagian 4), CI ketat, tinjauan baris per baris area berisiko |
| PR-03 | Target kualitas terlalu tinggi untuk waktu yang ada | 3 | 3 | Ukur sejak M1; sesuaikan target lewat perubahan dokumen yang tercatat |
| PR-04 | Kurva belajar Rust | 3 | 3 | Mulai dari pola sederhana (Axum + SQLx), contoh di repositori |
| PR-05 | Belum ada klien untuk validasi | 3 | 4 | Toko demo (M7), wawancara calon klien sebelum 1.0 |

## 8d. Manajemen informasi dan dokumentasi
- `.docs` disimpan di repositori dan berversi bersama kode.
- Setiap dokumen punya blok versi, status, riwayat perubahan, dan persetujuan.
- Dokumen yang dihasilkan selama proyek: catatan rilis, laporan uji, panduan pasang, panduan admin, laporan insiden.

## 9. Penutupan dan penghentian (disposal)
- **Penutupan proyek 1.0:** setelah M7, tulis evaluasi singkat (apa yang berhasil, apa yang diperbaiki) dan perbarui `.docs-master`.
- **Penghentian layanan klien:** ekspor data untuk klien, hapus aman VPS dan backup setelah masa retensi, cabut akses (`06` 7.14 dan 8.10).

## Keputusan terbuka

- Jam kerja per minggu dan target tanggal demo 1.0 (ditunda).
- Lokasi backup (lihat `06`).

## Persetujuan

| Peran | Nama | Tanggal | Tanda tangan |
|-------|------|---------|--------------|
| Pemilik proyek | Neppo | | |

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Draf awal | Neppo, Claude |
| 0.2 | 2026-12-20 | Repositori di GitHub | Neppo, Claude |
| 0.3 | 2026-12-20 | Lengkapi sesuai ISO 12207 dan 16326: pemetaan proses, infrastruktur, perkiraan, transisi, QA, kendali, risiko proyek, informasi, penutupan | Neppo, Claude |
