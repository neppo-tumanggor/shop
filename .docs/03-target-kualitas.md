# Target Kualitas Produk

> Acuan: ISO/IEC 25010:2023 (Model Kualitas Produk), ISO/IEC 25019:2023 (Kualitas Penggunaan), ISO/IEC 25023 (Pengukuran Kualitas Produk)

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.3 | 2026-12-20 | Neppo | Draf (angka 0.2 disetujui) |

## 1. Karakteristik kualitas dan target

Target tingkat tinggi untuk satu toko di VPS 2 vCPU, 2 GB RAM. Diukur dengan katalog uji 10.000 produk dan 100.000 pesanan.

| ID | Karakteristik | Sub-karakteristik | Metrik | Target | Cara ukur |
|----|---------------|-------------------|--------|--------|-----------|
| Q-01 | Kesesuaian fungsional | Kelengkapan, kebenaran | FR "Wajib" lulus uji penerimaan; perhitungan total pesanan benar | 100%; 0 selisih | Uji penerimaan, uji berbasis properti |
| Q-02 | Efisiensi kinerja | Waktu respons API | p95 / p99 waktu respons API (di server) | < 20 ms / < 50 ms | Uji beban k6 |
| Q-03 | Efisiensi kinerja | Waktu muat halaman | LCP median 3 pengukuran di ponsel pada profil "4G" (RTT 70 ms, 9 Mbps, CPU 4× lebih lambat); angka profil slow 4G bawaan dilaporkan | < 1,2 detik | `gate-lighthouse-bundle` (`tools/perf/lighthouse.mjs`), PageSpeed |
| Q-04 | Efisiensi kinerja | Waktu muat halaman | TTFB halaman toko | < 150 ms | Uji beban, RUM |
| Q-05 | Efisiensi kinerja | Responsivitas | INP / CLS | < 100 ms / < 0,05 | Lighthouse, RUM |
| Q-06 | Efisiensi kinerja | Ukuran unduhan | JavaScript awal per halaman (gzip, tanpa skrip `noModule`) | ≤ 170 KB (kerangka Next.js dan React sudah ± 129 KB; batas 120 KB tidak tercapai oleh fitur apa pun, disetujui Neppo di SPEC-013) | `gate-lighthouse-bundle` (`tools/report-js-size.mjs`) |
| Q-07 | Efisiensi kinerja | Kapasitas | Throughput API baca tanpa error; pengguna bersamaan | >= 3.000 req/detik; >= 1.000 pengguna | Uji beban |
| Q-08 | Efisiensi kinerja | Pemakaian sumber daya | RAM backend Rust saat diam / saat beban puncak | < 30 MB / < 80 MB | Monitoring |
| Q-09 | Efisiensi kinerja | Pemakaian sumber daya | RAM total (backend + Next.js + PostgreSQL + Caddy) saat beban puncak | < 700 MB | Monitoring |
| Q-10 | Efisiensi kinerja | Pemakaian sumber daya | CPU rata-rata saat beban normal | < 20% | Monitoring |
| Q-11 | Kompatibilitas | Interoperabilitas | Antarmuka plugin pembayaran terdokumentasi dan berversi; API terdokumentasi OpenAPI | 100% endpoint | Tinjauan desain, CI |
| Q-12 | Kemudahan interaksi | Kemudahan belajar | Admin baru menambah produk dengan varian tanpa bantuan | < 3 menit | Uji pengguna |
| Q-13 | Kemudahan interaksi | Aksesibilitas | Lighthouse Accessibility; kepatuhan WCAG | >= 95; WCAG 2.2 AA | Lighthouse, axe |
| Q-14 | Kemudahan interaksi | Kualitas web | Lighthouse Performance, Best Practices, SEO (ponsel) | >= 95 semuanya | Lighthouse |
| Q-15 | Keandalan | Ketersediaan | Uptime bulanan | >= 99,9% (maks. ~43 menit henti/bulan) | Monitoring uptime |
| Q-16 | Keandalan | Toleransi kesalahan | Tingkat error HTTP 5xx | < 0,1% permintaan | Log, monitoring |
| Q-17 | Keandalan | Kemampuan pulih | Kehilangan data maksimum (RPO) / waktu pulih (RTO) | <= 15 menit / <= 30 menit | Backup berkala + arsip WAL, uji pemulihan bulanan |
| Q-18 | Keamanan | Kerahasiaan, integritas | Temuan keamanan kritis, tinggi, atau sedang | 0 sebelum rilis | cargo audit, cargo deny, npm audit, OWASP ZAP |
| Q-19 | Keamanan | Standar verifikasi | Kepatuhan OWASP ASVS | Level 2 | Daftar periksa ASVS |
| Q-20 | Keamanan | Autentikasi, kerahasiaan | Argon2id, HTTPS dengan TLS 1.3, HSTS, header keamanan (CSP), batas laju login, 2FA untuk admin | Semua diterapkan; SSL Labs A+ | Tinjauan kode, SSL Labs, securityheaders.com |
| Q-21 | Kemudahan pemeliharaan | Kemudahan uji | Cakupan uji backend / frontend | >= 90% / >= 75% | Laporan CI |
| Q-22 | Kemudahan pemeliharaan | Modularitas, analisabilitas | Lint tanpa peringatan (clippy pedantic, ESLint strict, TypeScript strict); 0 `unsafe` di kode sendiri | 100% | CI |
| Q-23 | Kemudahan pemeliharaan | Kemudahan modifikasi | Waktu CI penuh (build, uji, lint) | < 10 menit | CI |
| Q-24 | Portabilitas | Kemudahan instalasi | Waktu pasang toko baru di VPS kosong dengan skrip | < 10 menit | Uji instalasi |
| Q-25 | Portabilitas | Kemudahan pembaruan | Pembaruan versi tanpa kehilangan data; waktu henti | 0 kehilangan data; < 10 detik | Uji pembaruan |

## 1a. Cakupan sub-karakteristik ISO/IEC 25010:2023

Setiap sub-karakteristik dinilai relevansinya. Yang relevan memiliki target terukur atau kontrol.

| Karakteristik | Sub-karakteristik | Relevan | Dipenuhi oleh |
|---------------|-------------------|---------|---------------|
| Kesesuaian fungsional | Kelengkapan | Ya | Q-01 |
| | Kebenaran | Ya | Q-01 (perhitungan total, uji berbasis properti) |
| | Ketepatan | Ya | Uji pengguna admin dan pembeli (UAT) |
| Efisiensi kinerja | Perilaku waktu | Ya | Q-02 sampai Q-05 |
| | Pemakaian sumber daya | Ya | Q-06, Q-08 sampai Q-10 |
| | Kapasitas | Ya | Q-07 |
| Kompatibilitas | Koeksistensi | Ya | Q-09 (semua layanan berbagi satu VPS tanpa saling mengganggu) |
| | Interoperabilitas | Ya | Q-11 |
| Kemampuan interaksi | Mudah dikenali kesesuaiannya | Ya | Halaman demo dan deskripsi fitur |
| | Kemudahan belajar | Ya | Q-12 |
| | Kemudahan operasi | Ya | Q-12, Q-14 |
| | Perlindungan dari kesalahan pengguna | Ya | NFR-012 (validasi, konfirmasi sebelum hapus) |
| | Keterlibatan pengguna | Ya | Q-14, tampilan toko yang dapat disesuaikan |
| | Inklusivitas | Ya | Q-13 (WCAG 2.2 AA) |
| | Bantuan pengguna | Ya | Bantuan di layar admin, panduan admin |
| | Deskripsi diri | Ya | Label dan status yang jelas di antarmuka |
| Keandalan | Bebas kesalahan | Ya | Q-16, Q-21 |
| | Ketersediaan | Ya | Q-15 |
| | Toleransi kesalahan | Ya | Q-16; email masuk antrean dan dicoba ulang bila SMTP gagal |
| | Kemampuan pulih | Ya | Q-17 |
| Keamanan | Kerahasiaan | Ya | Q-18, Q-20 |
| | Integritas | Ya | Q-18, transaksi atomik (NFR-023) |
| | Nirsangkal | Ya | Log audit (FR-039) |
| | Akuntabilitas | Ya | Log audit per pengguna admin |
| | Keaslian | Ya | Q-20 (2FA admin) |
| | Ketahanan | Ya | Q-19, batas laju (RISK-013) |
| Kemudahan pemeliharaan | Modularitas | Ya | Q-22, modul terpisah (`04`) |
| | Ketergunaan ulang | Ya | Satu kode dasar untuk semua klien |
| | Kemudahan analisis | Ya | Log terstruktur, Q-22 |
| | Kemudahan modifikasi | Ya | Q-23, sistem plugin |
| | Kemudahan uji | Ya | Q-21 |
| Fleksibilitas | Kemampuan adaptasi | Ya | Tema per klien, plugin pembayaran |
| | Skalabilitas | Ya | Q-07; naik ke VPS lebih besar tanpa ubah kode |
| | Kemudahan instalasi | Ya | Q-24 |
| | Kemampuan penggantian | Ya | Q-25, migrasi berversi |
| Keselamatan | Batasan operasional, identifikasi risiko, gagal aman, peringatan bahaya, integrasi aman | Terbatas | Bukan sistem keselamatan jiwa. Gagal aman diterapkan: bila pembayaran atau stok tidak pasti, pesanan tidak dikonfirmasi otomatis. |

## 1b. Kualitas penggunaan (ISO/IEC 25019:2023)

| Aspek | Target | Cara ukur |
|-------|--------|-----------|
| Efektivitas | >= 95% pembeli uji menyelesaikan checkout tanpa bantuan | Uji pengguna |
| Efisiensi | Checkout dari keranjang selesai < 90 detik | Uji pengguna |
| Kepuasan | Skor SUS (System Usability Scale) admin >= 80 | Kuesioner SUS |
| Bebas risiko | 0 insiden kebocoran data | Laporan insiden |
| Cakupan konteks | Berfungsi baik di ponsel kelas menengah dan jaringan 4G | Uji perangkat |

## 1c. Metode pengukuran

- Setiap metrik dihitung dengan fungsi pengukuran yang tetap (mis. p95 = persentil ke-95 dari semua waktu respons dalam jendela uji 10 menit), mengikuti pola ISO/IEC 25023.
- Kondisi pengukuran dicatat: spesifikasi VPS, versi perangkat lunak, data uji, alat, dan tanggal.
- Hasil di bawah target dicatat sebagai cacat (lihat `05` bagian 7).

## 2. Prioritas kualitas

1. Keamanan (Q-18 sampai Q-20), karena toko menyimpan data pelanggan dan pesanan
2. Efisiensi kinerja (Q-02 sampai Q-10), sebagai pembeda utama platform
3. Keandalan (Q-15 sampai Q-17)
4. Kemudahan pemeliharaan dan portabilitas (Q-21 sampai Q-25), karena platform dipasang dan dirawat untuk banyak klien
5. Kemudahan interaksi (Q-12 sampai Q-14)

## 3. Cara pemantauan dan pelaporan

- CI menjalankan uji, lint, cakupan uji, dan audit dependensi pada setiap perubahan.
- Uji beban dan Lighthouse dijalankan di CI dan sebelum setiap rilis; rilis gagal jika target tidak tercapai.
- Real User Monitoring (RUM) untuk LCP, INP, dan CLS di toko klien.
- Monitoring uptime dan sumber daya di setiap VPS klien.
- Hasil dicatat di laporan rilis (lihat 07).

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Draf awal dengan angka usulan | Neppo, Claude |
| 0.2 | 2026-12-20 | Target diperketat ke tingkat tinggi | Neppo, Claude |
| 0.3 | 2026-12-20 | Cakupan semua sub-karakteristik ISO 25010:2023, kualitas penggunaan, metode ukur | Neppo, Claude |
| 0.4 | 2026-12-25 | Q-03 dan Q-06 diukur oleh `gate-lighthouse-bundle`; Q-06 menjadi 170 KB (SPEC-013) | Claude |
