# Analisis Risiko Keamanan Informasi

> Acuan: ISO/IEC 27001:2022 dan ISO/IEC 27005. Memperhatikan UU No. 27 Tahun 2022 tentang Pelindungan Data Pribadi (UU PDP).

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Draf |

## 1. Ruang lingkup

Platform toko online (backend Rust/Axum, frontend Next.js, PostgreSQL, Caddy) yang dipasang per klien di VPS, beserta proses pengembangan, pemasangan, pembaruan, dan perawatan oleh pemilik platform.

Pembagian peran data pribadi (UU PDP):
- Klien (pemilik toko) adalah **pengendali data** pelanggannya.
- Pemilik platform adalah **prosesor data** saat memasang dan merawat toko. Perlu perjanjian pemrosesan data dengan tiap klien.

### 1.1 Konteks organisasi (klausul 4)
- **Isu internal:** satu orang pengelola; pengembangan dibantu AI agent; banyak VPS klien yang harus dirawat.
- **Isu eksternal:** UU PDP, ancaman serangan otomatis ke toko online, ketergantungan pada penyedia VPS, DNS, dan SMTP.
- **Pihak berkepentingan dan kebutuhannya:** klien (toko aman dan tersedia), pembeli (data pribadi aman), regulator (kepatuhan UU PDP), penyedia VPS (kepatuhan syarat layanan).
- **Ruang lingkup SMKI (ISMS):** pengembangan, pemasangan, dan perawatan platform toko online oleh pemilik platform, termasuk VPS klien yang dirawat, repositori GitHub, dan laptop kerja pemilik platform.

### 1.2 Kebijakan keamanan informasi (klausul 5.2)
Pemilik platform berkomitmen menjaga kerahasiaan, integritas, dan ketersediaan data klien dan pembeli; memenuhi UU PDP dan persyaratan kontrak; menerapkan kontrol berbasis risiko; serta terus memperbaiki keamanan. Kebijakan ini ditinjau setiap tahun.

### 1.3 Sasaran keamanan informasi (klausul 6.2)
| ID | Sasaran | Ukuran |
|----|---------|--------|
| SO-01 | Tidak ada kebocoran data pribadi | 0 insiden per tahun |
| SO-02 | Tidak ada celah sedang ke atas saat rilis | Q-18 |
| SO-03 | Celah kritis di dependensi ditambal cepat | <= 72 jam sejak diumumkan |
| SO-04 | Backup dapat dipulihkan | 100% uji pemulihan bulanan berhasil |

## 2. Daftar aset informasi

| ID | Aset | Pemilik | Klasifikasi |
|----|------|---------|-------------|
| AST-001 | Data pribadi pelanggan (nama, email, telepon, alamat) | Klien | Rahasia |
| AST-002 | Kata sandi dan sesi pengguna | Klien | Rahasia |
| AST-003 | Data pesanan dan bukti transfer | Klien | Rahasia |
| AST-004 | Akun admin toko | Klien | Rahasia |
| AST-005 | Kredensial SMTP, kunci enkripsi, rahasia aplikasi | Pemilik platform | Rahasia |
| AST-006 | Akses root/SSH ke VPS klien | Pemilik platform | Rahasia |
| AST-007 | Kode sumber platform | Pemilik platform | Internal |
| AST-008 | File backup | Pemilik platform | Rahasia |
| AST-009 | Katalog produk dan konten toko | Klien | Publik |
| AST-010 | Domain dan sertifikat TLS | Klien | Internal |

## 3. Metode penilaian risiko

Skor risiko = Kemungkinan (1-5) x Dampak (1-5).

| Skor | Tingkat | Tindakan |
|------|---------|----------|
| 15-25 | Tinggi | Wajib ditangani sebelum rilis |
| 8-14 | Sedang | Wajib ditangani sebelum rilis (sesuai Q-18) |
| 1-7 | Rendah | Diterima atau ditangani bertahap |

K = kemungkinan, D = dampak, skor awal sebelum kontrol. Skor sisa adalah perkiraan setelah kontrol diterapkan.

| Nilai | Kemungkinan | Dampak |
|-------|-------------|--------|
| 1 | Hampir tidak mungkin (< 1x per 5 tahun) | Tidak berarti, tanpa data pribadi |
| 2 | Jarang (1x per 2-5 tahun) | Gangguan kecil, pulih < 1 jam |
| 3 | Mungkin (1x per tahun) | Toko terganggu beberapa jam atau data internal terpapar |
| 4 | Sering (beberapa kali per tahun) | Data pribadi sebagian terpapar, kerugian finansial klien |
| 5 | Hampir pasti (bulanan atau lebih) | Kebocoran data besar, pelanggaran UU PDP, toko mati berhari-hari |

**Kriteria penerimaan risiko:** risiko sisa dengan skor <= 7 dapat diterima. Risiko sisa di atas 7 harus ditangani lagi atau diterima secara tertulis oleh pemilik risiko.

**Pemilik risiko:** Neppo untuk semua risiko di register ini, kecuali RISK-007 yang dimiliki bersama klien (prosedur admin toko).

## 4. Register risiko

| ID | Aset | Ancaman | Kerentanan | K | D | Skor | Penanganan | Kontrol (Annex A 2022) | Sisa |
|----|------|---------|------------|---|---|------|------------|------------------------|------|
| RISK-001 | AST-004 | Pengambilalihan akun admin | Kata sandi lemah atau bocor, tanpa 2FA | 4 | 5 | 20 | Kurangi | 5.17, 8.5: 2FA wajib untuk admin, Argon2id, batas laju login, kunci akun sementara | 4 |
| RISK-002 | AST-001, AST-003 | Injeksi SQL | Query disusun dari input | 2 | 5 | 10 | Kurangi | 8.28: query terparametrisasi SQLx, validasi input | 2 |
| RISK-003 | AST-002 | XSS mencuri sesi | Konten pengguna (ulasan, deskripsi) tidak di-escape | 3 | 4 | 12 | Kurangi | 8.28: escaping bawaan React, sanitasi HTML, CSP ketat, cookie HttpOnly | 3 |
| RISK-004 | AST-003 | CSRF mengubah pesanan atau pengaturan | Aksi tanpa token | 3 | 4 | 12 | Kurangi | 8.28: SameSite=Strict/Lax, token CSRF | 2 |
| RISK-005 | AST-003 | Akses pesanan orang lain (IDOR) | Otorisasi per objek kurang | 3 | 5 | 15 | Kurangi | 5.15, 8.3: cek kepemilikan di setiap endpoint, ID acak (UUID), uji otorisasi otomatis | 3 |
| RISK-006 | AST-003 | Unggahan file berbahaya | Bukti transfer atau gambar tidak divalidasi | 3 | 4 | 12 | Kurangi | 8.7: batasi tipe dan ukuran, periksa isi file, proses ulang gambar, simpan di luar folder eksekusi | 3 |
| RISK-007 | AST-003 | Bukti transfer palsu | Admin tidak mencocokkan dengan mutasi rekening | 4 | 3 | 12 | Kurangi | Prosedur: admin wajib cek mutasi sebelum konfirmasi; log siapa yang mengonfirmasi | 6 |
| RISK-008 | AST-006 | Server diretas lewat SSH | Login kata sandi, port terbuka | 3 | 5 | 15 | Kurangi | 8.20, 8.9: SSH hanya kunci, nonaktifkan root login, firewall, fail2ban, pembaruan otomatis keamanan | 3 |
| RISK-009 | Semua | Celah di dependensi (crate/npm) | Library usang | 4 | 4 | 16 | Kurangi | 8.8: cargo audit, cargo deny, npm audit di CI; pembaruan rutin | 4 |
| RISK-010 | AST-005 | Rahasia bocor | Rahasia tertulis di kode atau repositori | 3 | 5 | 15 | Kurangi | 8.24, 8.4: rahasia di file env berizin terbatas, pemindai rahasia di CI, kredensial SMTP dienkripsi | 3 |
| RISK-011 | AST-008 | Backup dicuri atau hilang | Backup tidak terenkripsi atau satu lokasi | 2 | 5 | 10 | Kurangi | 8.13, 8.24: backup terenkripsi, disimpan di luar VPS, uji pemulihan bulanan | 2 |
| RISK-012 | Semua | Kehilangan data | VPS rusak, salah hapus | 2 | 5 | 10 | Kurangi | 8.13, 8.14: backup + arsip WAL (RPO 15 menit), prosedur pemulihan (RTO 30 menit) | 2 |
| RISK-013 | Layanan | Serangan banjir (DoS) atau bot | Tanpa batas laju | 3 | 3 | 9 | Kurangi | 8.6, 8.20: batas laju di Caddy dan Axum, batas ukuran permintaan; opsi CDN/WAF | 4 |
| RISK-014 | AST-002 | Pencurian sesi di jaringan | HTTP tanpa enkripsi | 2 | 4 | 8 | Kurangi | 8.24: HTTPS wajib, TLS 1.3, HSTS | 1 |
| RISK-015 | AST-001 | Pelanggaran UU PDP | Tidak ada persetujuan, retensi, atau hak hapus data | 3 | 5 | 15 | Kurangi | 5.34: kebijakan privasi, persetujuan saat daftar, fitur ekspor dan hapus data pelanggan, perjanjian pemrosesan data dengan klien | 4 |
| RISK-016 | AST-001 | Insiden tidak terdeteksi | Log kurang | 3 | 4 | 12 | Kurangi | 8.15, 8.16: log audit admin dan login, monitoring, peringatan | 3 |
| RISK-017 | AST-007 | Kode berbahaya masuk ke rilis | Build tidak terkontrol | 2 | 5 | 10 | Kurangi | 8.25, 8.32: tinjauan kode, CI terkontrol, rilis bertanda tangan dengan checksum | 2 |
| RISK-018 | AST-010 | Domain atau sertifikat kedaluwarsa | Klien lupa memperpanjang | 3 | 3 | 9 | Kurangi | Pengingat perpanjangan domain; TLS otomatis oleh Caddy | 3 |

## 4a. Rencana penanganan risiko (klausul 6.1.3)

| Risiko | Tindakan | Penanggung jawab | Target |
|--------|----------|------------------|--------|
| RISK-001, RISK-005, RISK-016 | Implementasi 2FA, otorisasi per objek, log audit | Neppo / AI agent | M1 sampai M4 |
| RISK-002 sampai RISK-004, RISK-006 | Praktik kode aman dan uji keamanan | AI agent, ditinjau Neppo | Sepanjang M1 sampai M6 |
| RISK-008, RISK-013, RISK-014, RISK-018 | Skrip pengerasan VPS dan konfigurasi Caddy | Neppo | M5 |
| RISK-009, RISK-010, RISK-017 | CI: audit dependensi, pemindai rahasia, rilis bertanda tangan | Neppo | M1 |
| RISK-011, RISK-012 | Backup terenkripsi + WAL, uji pemulihan | Neppo | M5 (butuh keputusan lokasi backup) |
| RISK-015 | Kebijakan privasi, fitur ekspor/hapus, templat perjanjian pemrosesan data | Neppo | M4, sebelum klien pertama |
| RISK-007 | Panduan admin untuk cek mutasi rekening | Neppo | M7 |

Risiko sisa dan rencana ini disetujui oleh pemilik risiko (lihat bagian Persetujuan).

## 5. Kontrol keamanan utama

- **Kontrol akses:** peran Pemilik, Admin, dan Staf dengan hak minimum; 2FA untuk admin; log audit aksi admin.
- **Kriptografi:** HTTPS dengan TLS 1.3 dan HSTS; Argon2id untuk kata sandi; enkripsi kredensial SMTP dan backup.
- **Pengembangan aman:** mengikuti OWASP ASVS Level 2 (Q-19); tinjauan kode; tanpa `unsafe`; uji keamanan otomatis di CI.
- **Pengelolaan kerentanan:** audit dependensi di CI; pembaruan keamanan OS otomatis; pemindaian OWASP ZAP sebelum rilis.
- **Pengerasan server:** SSH hanya dengan kunci, firewall hanya membuka port 22, 80, dan 443; PostgreSQL hanya bisa diakses dari localhost.
- **Backup dan pemulihan:** backup terenkripsi di luar VPS, arsip WAL, uji pemulihan bulanan.
- **Pelindungan data pribadi:** kebijakan privasi, persetujuan, ekspor dan hapus data, retensi data, perjanjian pemrosesan data dengan klien.
- **Header keamanan:** CSP, X-Content-Type-Options, Referrer-Policy, Permissions-Policy.

## 6. Rencana penanganan insiden

1. **Deteksi:** peringatan dari monitoring atau laporan klien.
2. **Penahanan:** isolasi layanan, cabut sesi dan kredensial yang terdampak.
3. **Pemberantasan dan pemulihan:** tambal celah, pulihkan dari backup bila perlu.
4. **Pemberitahuan:** beri tahu klien secepatnya. Klien sebagai pengendali data wajib memberi tahu subjek data dan lembaga terkait paling lambat 3 x 24 jam sesuai UU PDP.
5. **Evaluasi:** tulis laporan pascainsiden dan perbarui register risiko.

## Keputusan terbuka

- **Lokasi penyimpanan backup di luar VPS:** belum ditentukan (pilihan: object storage seperti Cloudflare R2 atau Backblaze B2, atau VPS kedua). Wajib diputuskan sebelum rilis pertama ke klien.

## 7. Jadwal tinjauan risiko

- Ditinjau setiap rilis besar, setiap 6 bulan, dan setelah setiap insiden.

## 8. Pernyataan Keberlakuan (Statement of Applicability, SoA)

Daftar 93 kontrol Annex A ISO/IEC 27001:2022. Status: **Ya** = diterapkan / direncanakan, **Tidak** = tidak berlaku, dengan alasan.

### 8.1 Kontrol organisasi (5.1 sampai 5.37)
| Kontrol | Nama | Berlaku | Alasan / penerapan |
|---------|------|---------|--------------------|
| 5.1 | Kebijakan keamanan informasi | Ya | Bagian 1.2 |
| 5.2 | Peran dan tanggung jawab keamanan | Ya | Neppo sebagai penanggung jawab; peran AI agent di `07` |
| 5.3 | Pemisahan tugas | Ya, terbatas | Satu orang; dikompensasi dengan CI wajib dan log audit |
| 5.4 | Tanggung jawab manajemen | Ya | Neppo menyetujui kebijakan dan risiko |
| 5.5 | Kontak dengan otoritas | Ya | Kontak lembaga PDP dan aparat untuk pelaporan insiden |
| 5.6 | Kontak dengan kelompok minat khusus | Ya | Mengikuti RustSec, GitHub Security Advisories, komunitas Next.js |
| 5.7 | Intelijen ancaman | Ya | Langganan advisori keamanan dependensi dan OS |
| 5.8 | Keamanan dalam manajemen proyek | Ya | Kebutuhan keamanan di SRS dan tonggak `07` |
| 5.9 | Inventaris aset | Ya | Bagian 2; daftar VPS klien |
| 5.10 | Penggunaan aset yang dapat diterima | Ya | Aturan kerja AI agent di `07` |
| 5.11 | Pengembalian aset | Ya | Serah terima akses dan data saat kontrak klien berakhir |
| 5.12 | Klasifikasi informasi | Ya | Bagian 2 |
| 5.13 | Pelabelan informasi | Ya | Label klasifikasi di dokumen dan konfigurasi |
| 5.14 | Transfer informasi | Ya | HTTPS, SSH; rahasia tidak dikirim lewat chat atau email biasa |
| 5.15 | Kontrol akses | Ya | Peran admin, hak minimum |
| 5.16 | Manajemen identitas | Ya | Akun admin per orang, tanpa akun bersama |
| 5.17 | Informasi autentikasi | Ya | Argon2id, 2FA, kunci SSH |
| 5.18 | Hak akses | Ya | Tinjauan hak admin dan akses VPS tiap 6 bulan |
| 5.19 | Keamanan hubungan pemasok | Ya | Penilaian penyedia VPS, SMTP, GitHub |
| 5.20 | Keamanan dalam perjanjian pemasok | Ya | Syarat layanan pemasok; perjanjian pemrosesan data dengan klien |
| 5.21 | Rantai pasok TIK | Ya | cargo deny, npm audit, versi dependensi dikunci |
| 5.22 | Pemantauan layanan pemasok | Ya | Pantau status dan pengumuman pemasok |
| 5.23 | Keamanan layanan cloud | Ya | VPS dan GitHub; konfigurasi aman, 2FA akun |
| 5.24 | Perencanaan manajemen insiden | Ya | Bagian 6 |
| 5.25 | Penilaian kejadian keamanan | Ya | Bagian 6 langkah 1 |
| 5.26 | Respons insiden | Ya | Bagian 6 langkah 2 sampai 4 |
| 5.27 | Pembelajaran dari insiden | Ya | Bagian 6 langkah 5 |
| 5.28 | Pengumpulan bukti | Ya | Simpan log dan snapshot sebelum pemulihan |
| 5.29 | Keamanan saat gangguan | Ya | Mode pemeliharaan dan pemulihan (`01` bagian 12) |
| 5.30 | Kesiapan TIK untuk kelangsungan bisnis | Ya | RPO/RTO di Q-17 |
| 5.31 | Persyaratan hukum dan kontrak | Ya | UU PDP, kontrak klien |
| 5.32 | Hak kekayaan intelektual | Ya | Lisensi dependensi diperiksa cargo deny; lisensi font OFL |
| 5.33 | Perlindungan catatan | Ya | Log audit dan data pesanan dilindungi dan disimpan sesuai retensi |
| 5.34 | Privasi dan pelindungan data pribadi | Ya | FR-043, FR-044, RISK-015 |
| 5.35 | Tinjauan independen | Ya, direncanakan | Uji penetrasi pihak ketiga sebelum klien besar pertama |
| 5.36 | Kepatuhan pada kebijakan | Ya | Daftar periksa ASVS, CI |
| 5.37 | Prosedur operasi terdokumentasi | Ya | Panduan pasang, perbarui, backup, pulih |

### 8.2 Kontrol orang (6.1 sampai 6.8)
| Kontrol | Nama | Berlaku | Alasan / penerapan |
|---------|------|---------|--------------------|
| 6.1 | Penyaringan | Tidak saat ini | Belum ada karyawan; berlaku jika merekrut |
| 6.2 | Syarat kerja | Tidak saat ini | Belum ada karyawan |
| 6.3 | Kesadaran dan pelatihan keamanan | Ya | Neppo mengikuti pembaruan OWASP; panduan keamanan untuk admin klien |
| 6.4 | Proses disipliner | Tidak saat ini | Belum ada karyawan |
| 6.5 | Tanggung jawab setelah berhenti | Tidak saat ini | Belum ada karyawan |
| 6.6 | Perjanjian kerahasiaan | Ya | Dengan klien dan pihak ketiga yang mengakses data |
| 6.7 | Kerja jarak jauh | Ya | Laptop terenkripsi, VPN/SSH, Wi-Fi tepercaya |
| 6.8 | Pelaporan kejadian keamanan | Ya | Kanal pelaporan untuk klien |

### 8.3 Kontrol fisik (7.1 sampai 7.14)
| Kontrol | Nama | Berlaku | Alasan / penerapan |
|---------|------|---------|--------------------|
| 7.1 sampai 7.6, 7.8, 7.11 sampai 7.13 | Perimeter, akses masuk, ruang, pemantauan, ancaman lingkungan, area aman, penempatan peralatan, utilitas, kabel, perawatan peralatan | Ya, oleh pemasok | Pusat data penyedia VPS; dinilai lewat sertifikasi penyedia (5.19, 5.23) |
| 7.7 | Meja dan layar bersih | Ya | Kunci layar otomatis laptop |
| 7.9 | Keamanan aset di luar lokasi | Ya | Laptop dengan enkripsi disk penuh |
| 7.10 | Media penyimpanan | Ya | Backup terenkripsi; tidak menyimpan data klien di media lepas |
| 7.14 | Pembuangan atau pemakaian ulang peralatan | Ya | Hapus aman disk laptop; hapus VPS dan backup saat kontrak berakhir |

### 8.4 Kontrol teknologi (8.1 sampai 8.34)
| Kontrol | Nama | Berlaku | Alasan / penerapan |
|---------|------|---------|--------------------|
| 8.1 | Perangkat pengguna | Ya | Laptop terenkripsi, diperbarui, antivirus bawaan |
| 8.2 | Hak akses istimewa | Ya | Root login nonaktif, sudo terbatas, peran Pemilik di admin |
| 8.3 | Pembatasan akses informasi | Ya | Otorisasi per objek (RISK-005) |
| 8.4 | Akses ke kode sumber | Ya | Repositori privat GitHub, 2FA, proteksi branch |
| 8.5 | Autentikasi aman | Ya | 2FA, batas laju, sesi aman |
| 8.6 | Manajemen kapasitas | Ya | Q-07 sampai Q-10, monitoring |
| 8.7 | Perlindungan dari malware | Ya | Validasi unggahan, proses ulang gambar |
| 8.8 | Manajemen kerentanan teknis | Ya | Audit dependensi, pembaruan keamanan OS |
| 8.9 | Manajemen konfigurasi | Ya | Konfigurasi VPS lewat skrip berversi |
| 8.10 | Penghapusan informasi | Ya | FR-043; hapus data saat kontrak berakhir |
| 8.11 | Penyamaran data | Ya | Data uji sintetis; data pribadi disamarkan di log |
| 8.12 | Pencegahan kebocoran data | Ya | Pemindai rahasia, tidak mencatat data sensitif di log |
| 8.13 | Backup informasi | Ya | Q-17 (lokasi menunggu keputusan) |
| 8.14 | Redundansi fasilitas | Ya, terbatas | Satu VPS per klien; redundansi lewat backup di luar VPS |
| 8.15 | Pencatatan log | Ya | Log aplikasi terstruktur, log audit |
| 8.16 | Pemantauan | Ya | Monitoring uptime, sumber daya, dan peringatan |
| 8.17 | Sinkronisasi jam | Ya | NTP (systemd-timesyncd) di semua VPS |
| 8.18 | Program utilitas istimewa | Ya | Hanya lewat sudo, tercatat |
| 8.19 | Instalasi perangkat lunak di sistem operasional | Ya | Hanya lewat skrip pasang/perbarui |
| 8.20 | Keamanan jaringan | Ya | Firewall, hanya port 22, 80, 443 |
| 8.21 | Keamanan layanan jaringan | Ya | TLS 1.3, HSTS, SMTP dengan TLS |
| 8.22 | Segregasi jaringan | Ya | PostgreSQL dan API internal hanya di localhost |
| 8.23 | Penyaringan web | Tidak | Tidak ada pengguna internal yang menjelajah dari server |
| 8.24 | Penggunaan kriptografi | Ya | TLS, Argon2id, enkripsi kredensial dan backup |
| 8.25 | Siklus pengembangan aman | Ya | `07` dan `05` |
| 8.26 | Persyaratan keamanan aplikasi | Ya | NFR-030 sampai NFR-033 |
| 8.27 | Prinsip arsitektur aman | Ya | `04` bagian 3.5, logika terpusat di backend |
| 8.28 | Pengkodean aman | Ya | ASVS L2, tanpa `unsafe`, SQLx terparametrisasi |
| 8.29 | Uji keamanan | Ya | ZAP, audit, uji otorisasi (`05`) |
| 8.30 | Pengembangan yang dialihdayakan | Ya | Kode dari AI agent diperlakukan sebagai pihak luar: wajib PR, CI, dan tinjauan |
| 8.31 | Pemisahan lingkungan | Ya | Lokal, staging, dan produksi klien terpisah |
| 8.32 | Manajemen perubahan | Ya | PR, rilis berversi, `07` bagian 7 |
| 8.33 | Informasi uji | Ya | Tidak memakai data produksi untuk uji |
| 8.34 | Perlindungan saat audit | Ya | Uji penetrasi hanya di staging atau dengan izin klien |

## 9. Catatan sertifikasi

Dokumen ini memenuhi unsur utama yang diminta ISO/IEC 27001 (konteks, kebijakan, metode dan register risiko, rencana penanganan, sasaran, SoA). Sertifikasi resmi masih membutuhkan: SMKI yang berjalan minimal beberapa bulan, bukti pelaksanaan (log, catatan tinjauan), audit internal (klausul 9.2), tinjauan manajemen (klausul 9.3), dan audit oleh lembaga sertifikasi terakreditasi.

## Persetujuan

| Peran | Nama | Tanggal | Tanda tangan |
|-------|------|---------|--------------|
| Pemilik risiko | Neppo | | |

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Draf awal | Neppo, Claude |
| 0.2 | 2026-12-20 | Lengkapi sesuai ISO 27001: konteks, kebijakan, sasaran, skala dan kriteria risiko, rencana penanganan, SoA 93 kontrol | Neppo, Claude |
