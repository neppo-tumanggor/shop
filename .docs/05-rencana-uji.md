# Rencana Pengujian

> Acuan: ISO/IEC/IEEE 29119-2 (proses uji) dan 29119-3 (dokumentasi uji: Test Plan)

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.16 | 2026-12-25 | Neppo | Draf |

## 1. Tujuan dan ruang lingkup pengujian

Memastikan semua kebutuhan di `02-srs.md` terpenuhi dan semua target di `03-target-kualitas.md` tercapai sebelum setiap rilis, serta kontrol di `06-risiko-keamanan.md` berfungsi.

### 1.1 Konteks
- **Proyek:** platform toko online (`07`). Rencana ini adalah rencana uji proyek (master test plan) untuk versi 1.0.
- **Pemangku kepentingan uji:** Neppo (pemilik produk, penguji penerimaan, penyetuju rilis), AI agent (penulis dan pelaksana uji otomatis), klien (umpan balik UAT demo).
- **Asumsi:** CI GitHub Actions tersedia; VPS staging berspesifikasi sama dengan klien.
- **Batasan:** satu orang penguji manusia; uji manual dibatasi ke UAT dan uji pengguna.

### 1.2 Komunikasi pengujian
- Hasil CI tampil di setiap pull request.
- Laporan status uji per minggu (akhir sprint) dan laporan penyelesaian uji per rilis.
- Cacat dicatat sebagai GitHub Issue berlabel `bug` dan tingkat keparahan.

## 2. Item yang diuji dan tidak diuji

**Diuji:** backend Rust (API, modul, plugin pembayaran manual), frontend Next.js (toko dan panel admin), migrasi basis data, skrip pemasangan dan pembaruan, email via SMTP, kinerja, keamanan, aksesibilitas.

**Tidak diuji (tahap ini):** integrasi penyedia pembayaran otomatis, Docker, Valkey (ditunda), infrastruktur milik penyedia VPS.

## 2a. Register risiko uji

Prioritas pengujian ditentukan berdasarkan risiko (risk-based testing).

### Risiko produk
| ID | Risiko | K | D | Skor | Penanganan uji |
|----|--------|---|---|------|----------------|
| TR-01 | Total pesanan atau stok salah | 3 | 5 | 15 | Uji unit berbasis properti, uji konkurensi (TC-009), cakupan 100% modul harga dan stok |
| TR-02 | Akses data pesanan orang lain | 3 | 5 | 15 | Uji otorisasi otomatis untuk setiap endpoint (TC-013, TC-015) |
| TR-03 | Target kinerja tidak tercapai | 3 | 4 | 12 | Uji beban di setiap PR (ringkas) dan sebelum rilis (penuh) |
| TR-04 | Pembaruan merusak data klien | 2 | 5 | 10 | Uji migrasi dari setiap versi yang didukung (TC-020) |
| TR-05 | Email tidak terkirim | 3 | 3 | 9 | Uji integrasi dengan Mailpit, uji coba ulang antrean |
| TR-06 | Tampilan rusak di ponsel | 3 | 3 | 9 | Playwright di beberapa ukuran layar |

### Risiko proyek
| ID | Risiko | Penanganan |
|----|--------|------------|
| TP-01 | Uji yang ditulis AI agent dangkal atau keliru | Neppo meninjau uji untuk modul berisiko tinggi; mutation testing (`cargo-mutants`) untuk modul harga, stok, dan pembayaran |
| TP-02 | Satu penguji manusia | Otomasi maksimal; daftar periksa UAT yang tetap |
| TP-03 | Lingkungan staging berbeda dengan klien | Staging dipasang dengan skrip yang sama |

## 3. Strategi dan tingkat pengujian

| Tingkat | Tujuan | Alat | Kapan |
|---------|--------|------|-------|
| Unit backend | Logika bisnis (harga, stok, status pesanan, kupon) | `cargo test`, `proptest`, `cargo-llvm-cov` | Setiap commit (CI) |
| Unit frontend | Komponen dan fungsi | Vitest, Testing Library | Setiap commit (CI) |
| Integrasi backend | API dengan PostgreSQL sungguhan | `cargo test` + `sqlx::test` (basis data uji) | Setiap commit (CI) |
| Kontrak API | Frontend dan backend sesuai OpenAPI | Skema OpenAPI, validasi di CI | Setiap commit (CI) |
| End-to-end | Alur pengguna lengkap di peramban | Playwright | Setiap pull request |
| Aksesibilitas | WCAG 2.2 AA | axe (lewat Playwright), Lighthouse | Setiap pull request |
| Kinerja | Q-02 sampai Q-10 | k6, Lighthouse CI | Setiap pull request (ringkas), sebelum rilis (penuh) |
| Keamanan | Q-18 sampai Q-20, risiko di 06 | cargo audit, cargo deny, npm audit, pemindai rahasia, OWASP ZAP, daftar periksa ASVS L2 | CI + sebelum rilis |
| Pemasangan dan pembaruan | Q-24, Q-25 | Skrip di VPS uji kosong | Sebelum rilis |
| Ketahanan (chaos) | ADR-014: panic handler, panic job, matikan proses | Uji integrasi + skrip di staging | Setiap PR (TC-029, TC-030), sebelum rilis (TC-031) |
| Pemulihan backup | Q-17 | Pulihkan ke VPS uji | Bulanan dan sebelum rilis |
| Penerimaan (UAT) | FR "Wajib" dari sudut pandang admin dan pembeli | Daftar kasus uji manual | Sebelum rilis |

### 3.1 Teknik desain uji
| Teknik | Dipakai untuk |
|--------|---------------|
| Partisi ekuivalensi dan analisis nilai batas | Harga, stok, kuantitas, kupon, ukuran unggahan |
| Tabel keputusan | Aturan kupon, aturan status pesanan |
| Transisi status | Siklus pesanan (menunggu → dibayar → dikirim → selesai / dibatalkan) |
| Uji berbasis properti | Perhitungan total, pengurangan stok |
| Uji berbasis skenario | Skenario OS-001 sampai OS-005 di `01` |
| Uji eksploratori | Sesi berwaktu (60 menit) sebelum rilis |
| Uji mutasi | Modul berisiko tinggi (TP-01) |

### 3.2 Uji ulang dan regresi
- Setiap cacat yang diperbaiki wajib disertai uji otomatis yang gagal sebelum perbaikan.
- Seluruh rangkaian uji otomatis menjadi uji regresi dan dijalankan di setiap PR.

### 3.3 Kriteria penghentian dan pelanjutan
- **Dihentikan sementara** jika staging tidak stabil, data uji rusak, atau ditemukan cacat kritis yang memblokir alur utama.
- **Dilanjutkan** setelah penyebab diperbaiki dan uji asap (smoke test) lulus.

### 3.4 Metrik uji
- Jumlah kasus uji lulus/gagal/terblokir, cakupan baris dan cabang, skor mutasi modul berisiko tinggi, jumlah cacat per tingkat, waktu rata-rata perbaikan cacat.

## 4. Lingkungan dan data uji

- **Lokal/CI:** PostgreSQL di CI, basis data dibuat ulang per uji.
- **Staging:** VPS 2 vCPU / 2 GB, sama dengan spesifikasi klien, dipasang dengan skrip yang sama.
- **Data uji:** generator data 10.000 produk (dengan varian), 5.000 pelanggan, 100.000 pesanan. Tidak memakai data pribadi asli.
- **SMTP uji:** Mailpit untuk menangkap email.

## 5. Kriteria masuk dan keluar

**Masuk (mulai uji rilis):**
- Semua fitur rilis selesai dan lolos CI.
- Staging terpasang dengan versi kandidat rilis.

**Keluar (boleh rilis):**
- 100% kasus uji FR "Wajib" lulus.
- Semua target di 03 tercapai (cakupan, kinerja, Lighthouse, keamanan).
- 0 cacat kritis atau tinggi yang masih terbuka.
- Uji pemasangan, pembaruan, dan pemulihan lulus.

## 5a. Peran, kegiatan, dan jadwal

| Peran | Pelaksana | Tanggung jawab |
|-------|-----------|----------------|
| Manajer uji | Neppo | Menyetujui rencana, kriteria keluar, dan rilis |
| Perancang dan pelaksana uji otomatis | AI agent | Menulis dan memelihara uji, menjalankan di CI |
| Penguji penerimaan | Neppo | UAT, uji eksploratori, uji pengguna |

| Kegiatan | Waktu |
|----------|-------|
| Uji unit, integrasi, kontrak | Sepanjang M1 sampai M5, setiap PR |
| E2E dan aksesibilitas | Mulai M2, setiap PR |
| Uji kinerja penuh, keamanan, pasang/perbarui/pulih | M6 |
| UAT dan uji eksploratori | M6 |
| Uji dengan calon klien | M7 |

## 5b. Dokumen uji yang dihasilkan (29119-3)

| Dokumen | Bentuk |
|---------|--------|
| Rencana uji | Dokumen ini |
| Spesifikasi desain dan kasus uji | Bagian 6 dokumen ini + kode uji di repositori |
| Prosedur uji | Skrip Playwright, k6, dan skrip pasang |
| Laporan kesiapan data dan lingkungan uji | Bagian dari laporan status uji |
| Log eksekusi uji | Log GitHub Actions |
| Laporan insiden (cacat) | GitHub Issues |
| Laporan status uji | Mingguan |
| Laporan penyelesaian uji | Per rilis (bagian 8) |

## 5c. Penyimpangan dari standar
- Spesifikasi kasus uji rinci disimpan sebagai kode uji, bukan dokumen terpisah, karena proyek dikerjakan dengan otomasi tinggi.

## 6. Kasus uji

| ID | Kebutuhan | Langkah | Hasil diharapkan | Tingkat |
|----|-----------|---------|------------------|---------|
| TC-001 | FR-001, FR-002 | Buka kategori, cari kata kunci, filter harga | Produk sesuai kategori, kata kunci, dan rentang harga | E2E |
| TC-002 | FR-004 | Pilih varian ukuran dan warna | Harga dan stok sesuai varian | E2E |
| TC-003 | FR-005, FR-006 | Tambah ke keranjang, checkout sebagai tamu | Pesanan dibuat dengan status "Menunggu pembayaran" | E2E |
| TC-004 | FR-007 | Daftar, masuk, reset kata sandi | Email reset diterima di Mailpit, kata sandi baru berlaku | E2E |
| TC-005 | FR-009 | Pakai kupon valid, kedaluwarsa, dan melebihi kuota | Hanya kupon valid yang diterima, total benar | Unit + E2E |
| TC-006 | FR-020, FR-021 | Selesai checkout, unggah bukti transfer | Instruksi bayar tampil, bukti tersimpan, admin mendapat email | E2E |
| TC-007 | RISK-006 | Unggah file bukan gambar atau lebih dari batas ukuran | Ditolak dengan pesan jelas | Integrasi |
| TC-008 | FR-022, FR-031 | Buat pesanan, lalu admin konfirmasi pembayaran | Saat dibuat: stok tersedia berkurang (reservasi). Saat dikonfirmasi: status "Dibayar", reservasi menjadi pengurangan permanen, pembeli mendapat email | E2E |
| TC-009 | FR-031 | Dua pembeli checkout stok terakhir bersamaan | Hanya satu pesanan yang dibuat (reservasi), yang lain mendapat pesan stok habis; stok tidak negatif | Integrasi |
| TC-026 | FR-026, BR-002 | Biarkan pesanan tidak dibayar melewati batas waktu | Pesanan dibatalkan otomatis, reservasi stok dilepas, email terkirim | Integrasi |
| TC-028 | FR-028, BR-009 | Pesanan "Dikirim" dibiarkan 7 hari (waktu disimulasikan) | Status otomatis "Selesai", masuk laporan | Integrasi |
| TC-010 | FR-024, FR-025 | Checkout ke wilayah yang punya tarif, lalu admin isi resi | Ongkir dan total tampil saat checkout; pembeli mendapat email berisi resi | E2E |
| TC-027 | FR-027 | Checkout ke wilayah tanpa tarif, admin isi ongkir manual | Status "Menunggu ongkir", unggah bukti terkunci; setelah diisi, pembeli mendapat email total dan instruksi bayar | E2E |
| TC-011 | FR-030 | Tambah produk dengan 3 varian dan gambar | Produk tampil di toko | E2E |
| TC-012 | FR-033 | Lihat laporan penjualan per bulan, ekspor CSV | Angka sesuai data, CSV terunduh | Integrasi |
| TC-013 | FR-035 | Staf mencoba mengubah pengaturan toko | Ditolak (403) | Integrasi |
| TC-014 | FR-038 | Login admin tanpa atau dengan kode 2FA salah | Ditolak | Integrasi + E2E |
| TC-015 | RISK-005 | Pembeli A membuka pesanan milik pembeli B | Ditolak (404/403) | Integrasi |
| TC-016 | RISK-001 | 10 kali login gagal berturut-turut | Batas laju aktif, akun dikunci sementara | Integrasi |
| TC-017 | FR-040 | Atur SMTP, kirim email uji | Email uji diterima | Integrasi |
| TC-018 | FR-043 | Pembeli minta hapus data | Data pribadi terhapus atau dianonimkan, pesanan tetap untuk laporan | Integrasi |
| TC-019 | FR-050 | Jalankan skrip pasang di VPS kosong | Toko jalan dalam < 10 menit (Q-24) | Pemasangan |
| TC-020 | FR-051 | Perbarui dari versi sebelumnya dengan data | Data utuh, henti < 10 detik (Q-25) | Pembaruan |
| TC-021 | FR-052 | Pulihkan backup ke VPS uji | Pulih dalam < 30 menit, data hilang <= 15 menit (Q-17) | Pemulihan |
| TC-022 | Q-02, Q-07 | Uji beban API baca 3.000 req/detik selama 10 menit | p95 < 20 ms, p99 < 50 ms, error < 0,1% | Kinerja |
| TC-023 | Q-03 sampai Q-06, Q-13, Q-14 | Lighthouse ponsel di halaman utama, kategori, produk, checkout | Semua skor >= 95, LCP < 1,2 detik | Kinerja |
| TC-024 | Q-08, Q-09 | Pantau RAM saat diam dan saat TC-022 | Backend < 30 MB / < 80 MB, total < 700 MB | Kinerja |
| TC-029 | ADR-014, QS-8 | Picu panic di satu handler (rute uji) sambil 100 permintaan lain berjalan | Hanya permintaan itu mendapat 500; lainnya sukses; panic tercatat | Integrasi (ketahanan) |
| TC-030 | ADR-014, QS-8 | Picu panic berulang di job outbox | Job dimulai ulang dengan jeda bertambah; setelah 5 kali/60 s ditandai rusak + peringatan; job lain tetap jalan | Integrasi (ketahanan) |
| TC-031 | ADR-014, QS-9 | `kill -9` proses app-api di staging saat uji beban | systemd menyalakan ulang < 5 s; worker dan web tetap hidup; tidak ada data rusak | Ketahanan (staging) |
| TC-032 | SPEC-001 | Uji arsitektur dengan graf dependensi palsu terlarang dan sah | Graf terlarang ditolak dengan pesan merujuk context-map 5.2; graf sah diterima | Unit |
| TC-033 | SPEC-001 | Uji arsitektur dengan SQL contoh tanpa awalan konteks | Ditolak | Unit |
| TC-034 | SPEC-001 | PR percobaan berisi unwrap, tokio::spawn, lisensi terlarang, rahasia, `any` | Gagal di job CI yang tepat | Manual sekali |
| TC-035 | SPEC-001 | Build dari klon baru tanpa cache | Backend dan frontend ter-build tanpa peringatan | Manual sekali |
| TC-036 | SPEC-002 | PBT aritmetika `Rupiah` dan diskon persen (P1–P5) | Tidak pernah negatif atau overflow diam-diam; diskon ≤ nilai asal | Unit (PBT) |
| TC-037 | SPEC-002, BR-004 | Contoh tetap `Rupiah`: 0, 1.250.000, batas maksimum, JSON negatif | Format `Rp 1.250.000`; negatif ditolak | Unit |
| TC-038 | SPEC-002, ADR-010 | ID bertipe: roundtrip, urutan UUID v7, teks salah | Roundtrip sama; urut waktu; `INVALID_ID` | Unit (PBT) |
| TC-039 | SPEC-002 | `ManualClock` dan konversi ke WIB | Waktu hanya berubah saat dimajukan; UTC 17:00 → 00:00 WIB | Unit (PBT) |
| TC-040 | SPEC-002 | PR percobaan memanggil `Utc::now()` di crate domain | Gagal di gate lint | Manual sekali |
| TC-041 | SPEC-002, FR-008, FR-024 | Validasi alamat: kode pos, ponsel, kolom kosong, Unicode, teks panjang | Semua kesalahan dilaporkan sekaligus; tidak pernah panic; ponsel disamarkan di log | Unit (PBT) |
| TC-042 | SPEC-002 | Paginasi: kursor acak/rusak, batas 0/1/100/101 | Tidak pernah panic; `PAGINATION_INVALID` | Unit (PBT) |
| TC-043 | SPEC-002 | Uji arsitektur dengan dependensi `shared-kernel` di luar daftar izin | Ditolak dengan pesan merujuk R19 | Unit |
| TC-044 | SPEC-002, Q-21 | Cakupan dan skor mutasi `shared-kernel` | Cakupan ≥ 95 %; skor mutasi ≥ 80 % | CI |
| TC-045 | SPEC-003, ADR-014 | Mesin keputusan restart dengan deretan waktu dan hasil acak (Backoff, intensitas, reset stabil, mode) | Jeda tidak menurun, ≤ 30 s, tak pernah nol; Broken tepat saat > 5 kegagalan/60 s | Unit (PBT) |
| TC-046 | SPEC-003, QS-8 | Lima job di bawah supervisor, dua di antaranya panic berulang | Tiga job lain berjalan tanpa terganggu; iterasinya tidak berubah | Integrasi (ketahanan) |
| TC-047 | SPEC-003 | Job panic dan job mengembalikan error | Tercatat dengan nama job dan nomor percobaan; jeda 100, 200, 400 ms terjadi; pesan panic dipotong 200 karakter | Integrasi (ketahanan) |
| TC-048 | SPEC-003, QS-8 | Enam kegagalan dalam < 60 s, dan kegagalan berjarak > 60 s | Yang pertama Broken + log error + tak dimulai lagi; yang kedua tak pernah Broken | Integrasi (ketahanan) |
| TC-049 | SPEC-003 | Job stabil ≥ 60 s lalu gagal | Jeda berikutnya kembali 100 ms | Integrasi (ketahanan) |
| TC-050 | SPEC-003 | Shutdown dengan job patuh, tak patuh, dan sedang menunggu jeda; daftar job setelah shutdown | Patuh berhenti rapi; tak patuh di-abort setelah 20 s; pembatalan saat jeda segera; pendaftaran ditolak | Integrasi (ketahanan) |
| TC-051 | SPEC-003 | Jalankan app-worker sebagai proses lalu kirim SIGTERM; startup dengan konfigurasi rusak | Keluar kode 0 dalam < 5 s; startup rusak keluar kode ≠ 0 | Integrasi (proses) |
| TC-052 | SPEC-003 | Penjadwal periodik dengan waktu virtual | Interval tepat; tick terlewat dilewati; error dan panic diteruskan; berhenti saat dibatalkan | Integrasi |
| TC-053 | SPEC-003 | Snapshot kesehatan setelah rangkaian kejadian | Hitungan konsisten; ringkasan Healthy/Degraded/Stopped benar; tanpa pesan bebas | Unit + integrasi |
| TC-054 | SPEC-003, Q-21 | Cakupan dan skor mutasi `supervisor` | Cakupan ≥ 90 %; skor mutasi ≥ 80 % | CI |
| TC-055 | SPEC-004 | Jeda coba ulang dan keputusan gagal/mati untuk masukan acak | Jeda = min(2 s × 2^(n−1), 15 menit), tidak menurun, tanpa overflow; mati bila permanen atau usia ≥ 72 jam | Unit (PBT) |
| TC-056 | SPEC-004 | Validasi amplop event: tipe, versi, payload, aktor, kolom terlarang bersarang, batas 64 KiB | Tidak pernah panic; ditolak dengan kode yang benar | Unit (PBT) |
| TC-057 | SPEC-004, ADR-009 | Tulis event di transaksi yang di-commit, di-rollback, dan dengan ID ganda | Hanya event dari transaksi yang di-commit tersimpan; ID ganda ditolak | Integrasi (PostgreSQL) |
| TC-058 | SPEC-004 | Pengantaran ke dua konsumen berlangganan, konsumen tak berlangganan, dan tipe tanpa pelanggan | Hanya pelanggan yang dipanggil; tanpa pelanggan diproses dengan peringatan | Integrasi |
| TC-059 | SPEC-004 | Satu konsumen gagal sementara, yang lain sukses | Yang sukses tidak dipanggil ulang; jeda 2, 4, 8 detik; akhirnya semua sukses | Integrasi |
| TC-060 | SPEC-004 | Dua dispatcher paralel; lease habis; hasil dari lease lama | Tidak diproses bersamaan; diambil ulang setelah lease habis; hasil lama diabaikan | Integrasi |
| TC-061 | SPEC-004 | Gagal permanen, versi tak didukung, usia 72 jam | Event mati, log error, tidak diambil lagi, statistik antrean benar | Integrasi |
| TC-062 | SPEC-004, QS-3 | Konsumen gagal selama 2 jam (waktu virtual) lalu pulih | 0 event hilang; tidak ada yang berhasil dua kali | Integrasi (ketahanan) |
| TC-063 | SPEC-004 | 200 event dengan LISTEN/NOTIFY; koneksi LISTEN diputus | p95 diantar < 2 detik; polling tetap mengantar | Integrasi |
| TC-064 | SPEC-004 | Pembersihan event diproses > 30 hari dengan campuran status | Hanya yang diproses > 30 hari terhapus; per kelompok | Integrasi |
| TC-065 | SPEC-004 | Migrasi dari nol di PostgreSQL 18, data offline SQLx mutakhir, awalan tabel | Lulus; PR tanpa pembaruan `.sqlx/` gagal | CI |
| TC-066 | SPEC-004 | Jalankan app-worker tanpa DATABASE_URL, dengan database mati, dan normal | Dua yang pertama keluar kode ≠ 0 tanpa kata sandi di pesan; normal menjalankan kedua job | Integrasi (proses) |
| TC-067 | SPEC-004, Q-21 | Cakupan dan skor mutasi `outbox` | Cakupan ≥ 90 %; skor mutasi ≥ 80 % | CI |
| TC-068 | SPEC-005 | Pemetaan `ErrorKind` ke status, bentuk badan error, 500 tanpa detail, katalog pesan, `Retry-After` pada 429 | Semua error `{code, message, details}`; tak ada detail internal di 5xx | Unit (PBT) + integrasi |
| TC-069 | SPEC-005 | JSON rusak, tipe salah, kolom tak dikenal, tipe konten salah, badan terlalu besar, rute tak ada, metode salah | 400/422/415/413/404/405 semuanya berbentuk Api_Error; handler tak dipanggil untuk 413 | Integrasi |
| TC-070 | SPEC-005 | `X-Request-Id` valid dan tidak valid; sentinel di jalur, kueri, Cookie, Authorization, badan | ID valid dipakai ulang, tidak valid diganti UUID v7; sentinel tak muncul di log; log memuat templat rute | Integrasi |
| TC-071 | SPEC-005 | Handler lambat (waktu virtual), 300 permintaan lambat bersamaan, batas badan per rute | 504 saat timeout; maks 256 berjalan, sisanya 503 + `Retry-After`; statistik benar | Integrasi |
| TC-072 | SPEC-005 | `health` dan `ready` normal, database mati, sinyal shutdown dengan permintaan berjalan | `ready` 503 ≤ 1 s saat DB mati dan setelah shutdown dimulai; permintaan berjalan selesai; kode keluar 0 | Integrasi (proses) |
| TC-073 | SPEC-005 | Header respons sukses dan error | nosniff, CSP, no-store hadir; tak ada Server, X-Powered-By, CORS; di luar `/api/v1` 404 | Integrasi |
| TC-074 | SPEC-005, Q-11 | `gate-openapi`: Doc_Lint, determinisme, `backend/openapi.json` mutakhir, validasi skema, rute mentah | Setiap operasi lengkap; dokumen sama dengan hasil generate; PR yang menyimpang gagal | CI |
| TC-075 | SPEC-005 | Startup tanpa/dengan `DATABASE_URL` salah, database mati, bind publik | Kode keluar ≠ 0 tanpa kata sandi di pesan; bind publik ditolak tanpa izin | Unit (PBT) + integrasi |
| TC-076 | SPEC-005 | `/internal/stats` setelah lalu lintas uji | Hitungan status, in-flight, panic, histogram, pool, dan outbox benar; tanpa data pribadi | Integrasi |
| TC-077 | SPEC-005, Q-21 | Cakupan dan skor mutasi `errors`, `request_id`, `limits` | Cakupan ≥ 90 %; skor mutasi ≥ 80 % | CI |
| TC-078 | SPEC-006 | Matriks izin: `permissions_of` total, Staf ⊂ Admin ⊂ Owner, sesuai tabel | Sesuai Correctness Properties di design SPEC-006 | Unit (PBT) |
| TC-079 | SPEC-006 | Kebijakan dan hash kata sandi, rehash, hash dummy | Sesuai Correctness Properties di design SPEC-006 | Unit (PBT) + integrasi |
| TC-080 | SPEC-006 | TOTP: vektor RFC 6238, ±1 langkah, anti-pakai-ulang atomik | Sesuai Correctness Properties di design SPEC-006 | Unit (PBT) + integrasi |
| TC-081 | SPEC-006 | Pendaftaran 2FA dan rahasia terenkripsi terikat akun | Sesuai Correctness Properties di design SPEC-006 | Integrasi |
| TC-082 | SPEC-006 | Token, sesi, atribut cookie, kedaluwarsa idle dan mutlak, maksimal 5 sesi | Sesuai Correctness Properties di design SPEC-006 | Unit (PBT) + integrasi |
| TC-083 | SPEC-006 | Respons identik untuk akun tak ada, kata sandi salah, nonaktif; timing tak membedakan | Sesuai Correctness Properties di design SPEC-006 | Integrasi |
| TC-084 | SPEC-006 | CSRF dan Origin pada semua metode pengubah | Sesuai Correctness Properties di design SPEC-006 | Integrasi |
| TC-085 | SPEC-006 | Sapuan otorisasi setiap rute admin × peran; `x-permission` = izin tegak | Sesuai Correctness Properties di design SPEC-006 | Integrasi + CI |
| TC-086 | SPEC-006 | Pemilik terakhir, ubah diri sendiri, perubahan serentak, email ganda | Sesuai Correctness Properties di design SPEC-006 | Integrasi (PBT) |
| TC-087 | SPEC-006 | Pencabutan sesi saat nonaktif, ubah peran, reset 2FA, ganti kata sandi | Sesuai Correctness Properties di design SPEC-006 | Integrasi |
| TC-088 | SPEC-006 | `must_change_password`: hanya tiga rute terbuka | Sesuai Correctness Properties di design SPEC-006 | Integrasi |
| TC-089 | SPEC-006 | Event admin dalam transaksi yang sama, payload bersih | Sesuai Correctness Properties di design SPEC-006 | Integrasi |
| TC-090 | SPEC-006 | Migrasi `admin_*` dan pembersihan kedaluwarsa per kelompok | Sesuai Correctness Properties di design SPEC-006 | Integrasi + CI |
| TC-091 | SPEC-006 | Startup tanpa `APP_SECRET_KEY`/`PUBLIC_ORIGIN` gagal; `create-owner` | Sesuai Correctness Properties di design SPEC-006 | Integrasi (proses) |
| TC-092 | SPEC-006 | Tanpa kebocoran sentinel; enkripsi roundtrip dan penolakan | Sesuai Correctness Properties di design SPEC-006 | Unit (PBT) + integrasi |
| TC-093 | SPEC-006 | Cakupan ≥ 95 % dan mutasi ≥ 80 % `domain-admin-access` | Sesuai Correctness Properties di design SPEC-006 | CI |
| TC-094 | SPEC-007 | Token tema: kontras ≥ 4,5, bawaan untuk heks tak sah, reduced-motion | Sesuai Correctness Properties di design SPEC-007 | Unit (PBT) |
| TC-095 | SPEC-007 | Aturan lint: batas fitur, `fetch`, penyimpanan peramban, warna lepas, ikon per impor | Sesuai Correctness Properties di design SPEC-007 | Uji konfigurasi lint |
| TC-096 | SPEC-007 | UI_Kit: axe, keyboard, nama aksesibel, target 44 px per varian | Sesuai Correctness Properties di design SPEC-007 | Komponen |
| TC-097 | SPEC-007 | Tombol memuat tidak ganda; formulir mempertahankan isian | Sesuai Correctness Properties di design SPEC-007 | Komponen |
| TC-098 | SPEC-007 | Klien API: header CSRF, `credentials`, tanpa penyimpanan peramban; regenerasi sinkron | Sesuai Correctness Properties di design SPEC-007 | Unit + CI |
| TC-099 | SPEC-007 | `toProblem` total dan pemetaan kolom | Sesuai Correctness Properties di design SPEC-007 | Unit (PBT) |
| TC-100 | SPEC-007 | `Retry-After` dan hitung mundur | Sesuai Correctness Properties di design SPEC-007 | Unit (PBT) |
| TC-101 | SPEC-007 | `safeNext`, `decideAdminAccess`, `proxy.ts` | Sesuai Correctness Properties di design SPEC-007 | Unit (PBT) |
| TC-102 | SPEC-007 | CSP dan nonce unik | Sesuai Correctness Properties di design SPEC-007 | Unit (PBT) |
| TC-103 | SPEC-007 | Sesi admin klien: satu `/admin/me`, 401, keluar, ganti kata sandi wajib | Sesuai Correctness Properties di design SPEC-007 | Komponen |
| TC-104 | SPEC-007 | Menu per peran dan Shell admin | Sesuai Correctness Properties di design SPEC-007 | Unit + komponen |
| TC-105 | SPEC-007 | Format Rupiah dan tanggal Indonesia | Sesuai Correctness Properties di design SPEC-007 | Unit (PBT) |
| TC-106 | SPEC-007 | Aturan kata sandi sejajar backend (fixture bersama) | Sesuai Correctness Properties di design SPEC-007 | Unit (PBT) + backend |
| TC-107 | SPEC-007 | `LoginFlow`: dua langkah, pendaftaran 2FA, kirim otomatis, pesan seragam | Sesuai Correctness Properties di design SPEC-007 | Komponen |
| TC-108 | SPEC-007 | E2E login nyata dengan API dan PostgreSQL (TC-014, TC-016 sisi UI) | Sesuai Correctness Properties di design SPEC-007 | E2E |
| TC-109 | SPEC-007 | E2E responsif 6 lebar dan axe tiap halaman | Sesuai Correctness Properties di design SPEC-007 | E2E |
| TC-110 | SPEC-007 | Konfigurasi server fail-fast; variabel internal tidak bocor ke bundel klien | Sesuai Correctness Properties di design SPEC-007 | Unit + CI |
| TC-111 | SPEC-007 | Cakupan `lib` dan UI_Kit ≥ 85 %, build bersih, ukuran JS awal tercatat | Sesuai Correctness Properties di design SPEC-007 | CI |
| TC-112 | SPEC-010 | `slugify`, `validate_slug`, `unique_slug` | Sesuai Correctness Properties di design SPEC-010 | Unit (PBT) |
| TC-113 | SPEC-010 | Invarian pohon, kesetaraan dengan model referensi, urutan ulang | Sesuai Correctness Properties di design SPEC-010 | Unit (PBT) |
| TC-114 | SPEC-010 | Urutan deterministik dan visibilitas publik kategori | Sesuai Correctness Properties di design SPEC-010 | Unit (PBT) |
| TC-115 | SPEC-010 | Tanpa perubahan tanpa event; isi `changes` | Sesuai Correctness Properties di design SPEC-010 | Unit (PBT) |
| TC-116 | SPEC-010 | CRUD admin kategori dengan PostgreSQL | Sesuai Correctness Properties di design SPEC-010 | Integrasi |
| TC-117 | SPEC-010 | Aturan hierarki, batas 500, nama dan slug kembar lewat API | Sesuai Correctness Properties di design SPEC-010 | Integrasi |
| TC-118 | SPEC-010 | Hapus kategori: dengan anak, tanpa anak, tidak ada, pemadatan urutan | Sesuai Correctness Properties di design SPEC-010 | Integrasi |
| TC-119 | SPEC-010 | Penulisan kategori serentak (slug kembar, pindah induk) | Sesuai Correctness Properties di design SPEC-010 | Integrasi |
| TC-120 | SPEC-010 | Pelanggaran langsung ke tabel ditolak basis data; `gate-migrations` | Sesuai Correctness Properties di design SPEC-010 | Integrasi + CI |
| TC-121 | SPEC-010 | API publik kategori: pohon, detail, 404 seragam, tanpa kolom internal | Sesuai Correctness Properties di design SPEC-010 | Integrasi |
| TC-122 | SPEC-010 | Otorisasi per peran dan CSRF rute `/admin/categories`; pemetaan error | Sesuai Correctness Properties di design SPEC-010 | Integrasi |
| TC-123 | SPEC-010 | Event `KategoriDiubah` dalam transaksi yang sama | Sesuai Correctness Properties di design SPEC-010 | Integrasi |
| TC-124 | SPEC-010 | OpenAPI, Doc_Lint, dan uji arsitektur untuk kategori | Sesuai Correctness Properties di design SPEC-010 | CI |
| TC-125 | SPEC-010 | Cakupan ≥ 90 % dan mutasi `domain/` ≥ 80 % `domain-catalog` | Sesuai Correctness Properties di design SPEC-010 | CI |
| TC-126 | SPEC-011 | P1, P2: slug dan SKU otomatis, `validate_variants`, label | Sesuai Correctness Properties di design SPEC-011 | Unit (PBT) |
| TC-127 | SPEC-011 | P3, P4, P5: harga ringkasan, invarian agregat, setara model referensi | Sesuai Correctness Properties di design SPEC-011 | Unit (PBT) |
| TC-128 | SPEC-011 | P6: PATCH tanpa perubahan tanpa event; isi `changes` dan `variants` | Sesuai Correctness Properties di design SPEC-011 | Unit (PBT) |
| TC-129 | SPEC-011 | P7, P8: visibilitas publik, kartu dan detail tanpa kolom internal, kursor | Sesuai Correctness Properties di design SPEC-011 | Unit (PBT) |
| TC-130 | SPEC-011 | P9, P10: pemrosesan gambar (metadata hilang, ukuran, orientasi, tipe dari isi) | Sesuai Correctness Properties di design SPEC-011 | Unit (PBT + contoh) |
| TC-131 | SPEC-011 | Korpus berkas nakal: polyglot, SVG, GIF, `.jpg` palsu, bom dekompresi, terpotong, 0 byte, > 5 MB | Sesuai Correctness Properties di design SPEC-011 | Integrasi |
| TC-132 | SPEC-011 | P15: `FileStore` lokal dan memori (jalur aman, atomik, idempoten) | Sesuai Correctness Properties di design SPEC-011 | Unit (PBT) + integrasi |
| TC-133 | SPEC-011 | CRUD admin produk dengan PostgreSQL dan HTTP: buat, ubah, ganti varian, pindah kategori, hapus; `Location`; PATCH `null` vs tak ada | Sesuai Correctness Properties di design SPEC-011 | Integrasi |
| TC-134 | SPEC-011 | Aturan varian melalui API dan konflik slug/SKU; kesalahan kolom bersarang dengan jalur benar | Sesuai Correctness Properties di design SPEC-011 | Integrasi |
| TC-135 | SPEC-011 | Gambar terlampir: lampir, urut ulang, lepas, milik produk lain, > 10; P11 | Sesuai Correctness Properties di design SPEC-011 | Integrasi |
| TC-136 | SPEC-011 | P12: `gc` (Staged_Image > 24 jam, berkas yatim, terlindungi, idempoten) dengan `ManualClock`; penolakan unggahan | Sesuai Correctness Properties di design SPEC-011 | Integrasi |
| TC-137 | SPEC-011 | Penyajian gambar: header cache, `ETag`/304, 404 seragam, Staged_Image tak terlayani publik, tanpa cookie | Sesuai Correctness Properties di design SPEC-011 | Integrasi |
| TC-138 | SPEC-011 | API publik produk: kategori, urutan, paginasi kursor, detail, 404 seragam, kategori nonaktif | Sesuai Correctness Properties di design SPEC-011 | Integrasi |
| TC-139 | SPEC-011 | P13: pembuatan serentak slug/SKU sama; tanpa 500 | Sesuai Correctness Properties di design SPEC-011 | Integrasi |
| TC-140 | SPEC-011 | P14: pelanggaran langsung ke tabel ditolak basis data; hapus kategori yang punya produk | Sesuai Correctness Properties di design SPEC-011 | Integrasi + CI |
| TC-141 | SPEC-011 | Otorisasi per peran semua rute `/admin/products` dan `/admin/uploads`, CSRF, tanpa Session; P16 pemetaan error | Sesuai Correctness Properties di design SPEC-011 | Integrasi |
| TC-142 | SPEC-011 | Event `ProdukDiubah`: satu per operasi, harga tercatat, atomik dengan perubahan | Sesuai Correctness Properties di design SPEC-011 | Integrasi |
| TC-143 | SPEC-011 | OpenAPI, Doc_Lint (termasuk berkas dan multipart), uji arsitektur; `gate-openapi` | Sesuai Correctness Properties di design SPEC-011 | CI |
| TC-144 | SPEC-011 | Cakupan ≥ 90 % (`domain-catalog`, `file-store`), mutasi `domain/` ≥ 80 %, dokumentasi item `pub` | Sesuai Correctness Properties di design SPEC-011 | CI |
| TC-145 | SPEC-011 | RAM puncak saat memproses gambar 12 MP (laporan di PR SPEC-011 wave 5) | Sesuai Correctness Properties di design SPEC-011 | Kinerja |
| TC-146 | SPEC-012 | Invarian stok, reservasi semua-atau-tidak, penggabungan baris (P1–P3) | Sesuai Correctness Properties di design SPEC-012 | Unit (PBT) |
| TC-147 | SPEC-012 | Idempotensi, mesin status reservasi, efek tiap operasi pada Available (P4, P5, P7) | Sesuai Correctness Properties di design SPEC-012 | Unit (PBT) |
| TC-148 | SPEC-012 | Konservasi buku mutasi dan kesetaraan dengan model referensi (P6, P11) | Sesuai Correctness Properties di design SPEC-012 | Unit (PBT) |
| TC-149 | SPEC-012 | Penyesuaian batch, stok menipis, urutan kunci (P8–P10) | Sesuai Correctness Properties di design SPEC-012 | Unit (PBT) |
| TC-150 | SPEC-012 | TC-009 tingkat integrasi: transaksi serentak berebut stok terakhir; stok tidak negatif | Sesuai Correctness Properties di design SPEC-012 | Integrasi |
| TC-151 | SPEC-012 | Tanpa deadlock: pesanan multi-varian berlawanan urutan; reservasi vs penyesuaian, pelepasan, penghapusan varian (P13) | Sesuai Correctness Properties di design SPEC-012 | Integrasi |
| TC-152 | SPEC-012 | Siklus hidup reserve/commit/release/restock dengan PostgreSQL; idempotensi; padanan tingkat inventori TC-008 dan TC-026 | Sesuai Correctness Properties di design SPEC-012 | Integrasi |
| TC-153 | SPEC-012 | Penyesuaian admin lewat API: batch atomik, `STOCK_BELOW_RESERVED`, batas, riwayat, event `StokDiubah` | Sesuai Correctness Properties di design SPEC-012 | Integrasi |
| TC-154 | SPEC-012 | Event `StokMenipis`: hanya saat melintasi batas, tidak berulang, atomik dengan perubahan | Sesuai Correctness Properties di design SPEC-012 | Integrasi |
| TC-155 | SPEC-012 | `VariantLifecycle` dengan `Products`: stok awal, penjaga `VARIANT_IN_USE`, hapus varian/produk, data awal migrasi | Sesuai Correctness Properties di design SPEC-012 | Integrasi |
| TC-156 | SPEC-012 | API publik: `available` per varian dan `in_stock` per kartu; tanpa `on_hand`/`reserved` | Sesuai Correctness Properties di design SPEC-012 | Integrasi |
| TC-157 | SPEC-012 | Otorisasi per peran semua rute `/admin/inventory`, CSRF, pemetaan error | Sesuai Correctness Properties di design SPEC-012 | Integrasi |
| TC-158 | SPEC-012 | Pelanggaran langsung ke tabel `inventory_*` ditolak basis data; `gate-migrations` | Sesuai Correctness Properties di design SPEC-012 | Integrasi + CI |
| TC-159 | SPEC-012 | OpenAPI, Doc_Lint, uji arsitektur (graf crate, awalan `inventory_`); `gate-openapi` | Sesuai Correctness Properties di design SPEC-012 | CI |
| TC-160 | SPEC-012 | Cakupan ≥ 95 % (`domain/` 100 %), mutasi `domain/` ≥ 90 %, dokumentasi item `pub` | Sesuai Correctness Properties di design SPEC-012 | CI |
| TC-161 | SPEC-012 | `reserve` 10 baris dengan 50 transaksi serentak (laporan p95 di PR) | Sesuai Correctness Properties di design SPEC-012 | Kinerja |
| TC-162 | SPEC-013 | P4, P3: `SearchQuery`, `PriceRange`, skor dan kursor relevansi | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Unit (PBT) |
| TC-163 | SPEC-013 | P1: pencarian dan filter harga dibanding model rujukan; kategori diganti nama langsung berlaku | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Integrasi (PBT) |
| TC-164 | SPEC-013 | P2: paginasi untuk semua urutan dan filter | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Integrasi (PBT) |
| TC-165 | SPEC-013 | Rute `/search`, `/search/suggestions`, `/sitemap`, `/products` berfilter: bentuk, 422 per kolom, tanpa cookie dan data internal | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Integrasi |
| TC-166 | SPEC-013 | OpenAPI, Doc_Lint, klien TypeScript, uji arsitektur, `gate-migrations` | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | CI |
| TC-167 | SPEC-013 | Kueri pencarian terburuk pada 10.000 produk, > 10 eksekusi per koneksi | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Kinerja |
| TC-168 | SPEC-013 | Kata kunci tidak muncul di log API | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Integrasi |
| TC-169 | SPEC-013 | P5, P8: List_Params dan kebijakan cache | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Unit (PBT) |
| TC-170 | SPEC-013 | P6: pemilihan varian, label stok | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Unit (PBT) |
| TC-171 | SPEC-013 | P7: data terstruktur, metadata, `noindex`, sitemap, robots | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Unit (PBT) |
| TC-172 | SPEC-013 | Komponen: kartu, grid, galeri, Variant_Picker, kolom cari (balapan jawaban, papan ketik), keadaan kosong; axe | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Komponen |
| TC-173 | SPEC-013 | P9: `/internal/revalidate`; `CacheRefresher` untuk setiap jawaban di C8 | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | Unit + integrasi |
| TC-174 | SPEC-013 | E2E kesegaran: ubah harga, stok, dan slug lewat API admin → halaman berubah ≤ 5 detik, termasuk halaman yang sebelumnya 404 | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | E2E |
| TC-175 | SPEC-013 | E2E ketahanan: API dimatikan → halaman tersimpan tetap tampil, halaman baru menampilkan **Coba lagi**, pulih setelah API hidup; build tanpa API; banyak slug acak tidak menambah berkas di disk | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | E2E |
| TC-176 | SPEC-013 | E2E gambar lewat `next/image` di mode produksi; sumber lain 400; HTML tanpa alamat internal | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | E2E |
| TC-177 | SPEC-013 | E2E tanpa JavaScript: menjelajah, filter, cari, halaman berikutnya, detail | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | E2E |
| TC-178 | SPEC-013 | E2E 6 lebar layar, axe, tanpa gulir horizontal, alur papan ketik | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | E2E |
| TC-179 | SPEC-013 | Header keamanan dan CSP toko; admin tetap bernonce; tidak ada pelanggaran CSP di konsol | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | E2E |
| TC-180 | SPEC-013 | `gate-lighthouse-bundle`: skor, CLS, LCP, ukuran JavaScript | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | CI |
| TC-181 | SPEC-013 | `gate-k6`: 50 permintaan/detik selama 30 detik | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | CI |
| TC-182 | SPEC-013 | Cakupan dan skor mutasi `domain/search.rs` ≥ 90 % | Sesuai Correctness Properties dan Testing Strategy di design SPEC-013 | CI |
| TC-025 | Q-18, Q-20 | Pindai OWASP ZAP dan SSL Labs di staging | 0 temuan sedang ke atas, SSL Labs A+ | Keamanan |

## 7. Pengelolaan cacat (defect)

| Tingkat | Contoh | Batas penanganan |
|---------|--------|------------------|
| Kritis | Kebocoran data, pembayaran salah, toko mati | Blokir rilis, perbaiki segera |
| Tinggi | Fitur Wajib tidak berfungsi | Blokir rilis |
| Sedang | Fitur berfungsi dengan cara lain | Perbaiki di rilis berikutnya |
| Rendah | Tampilan kecil | Dijadwalkan |

Cacat dicatat sebagai issue dengan langkah reproduksi, hasil, dan kebutuhan terkait.

## 8. Pelaporan hasil uji

Setiap rilis memiliki laporan uji berisi: jumlah kasus uji lulus/gagal, cakupan uji, hasil kinerja (k6, Lighthouse), hasil keamanan, dan cacat terbuka. Disimpan bersama catatan rilis (lihat 07).

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Draf awal | Neppo, Claude |
| 0.2 | 2026-12-20 | Lengkapi sesuai ISO 29119-3: konteks, komunikasi, register risiko uji, teknik, regresi, penghentian, metrik, peran, jadwal, daftar dokumen | Neppo, Claude |
| 0.3 | 2026-12-20 | Ongkir: tarif tetap per wilayah otomatis saat checkout, manual sebagai cadangan | Neppo, Claude |
| 0.4 | 2026-12-20 | Reservasi stok saat pesanan dibuat; status Selesai otomatis 7 hari setelah dikirim | Neppo, Claude |
| 0.5 | 2026-12-20 | Isolasi kegagalan ala Erlang/OTP (ADR-014) | Neppo, Claude |
| 0.6 | 2026-12-20 | Tambah TC-032 sampai TC-035 (SPEC-001) | Neppo, Claude |
| 0.7 | 2026-12-20 | Tambah TC-036 sampai TC-044 (SPEC-002) | Neppo, Claude |
| 0.8 | 2026-12-20 | Tambah TC-045 sampai TC-054 (SPEC-003) | Neppo, Claude |
| 0.9 | 2026-12-20 | Tambah TC-055 sampai TC-067 (SPEC-004) | Neppo, Claude |
| 0.10 | 2026-12-20 | Tambah TC-068 sampai TC-077 (SPEC-005) | Neppo, Claude |
| 0.11 | 2026-12-20 | Tambah TC-078 sampai TC-093 (SPEC-006) | Neppo, Claude |
| 0.12 | 2026-12-21 | Tambah TC-094 sampai TC-111 (SPEC-007) | Neppo, Claude |
| 0.13 | 2026-12-21 | Tambah TC-112 sampai TC-125 (SPEC-010) | Neppo, Claude |
| 0.14 | 2026-12-21 | Tambah TC-126 sampai TC-145 (SPEC-011) | Neppo, Claude |
| 0.15 | 2026-12-22 | Tambah TC-146 sampai TC-161 (SPEC-012) | Neppo, Claude |
| 0.16 | 2026-12-25 | Tambah TC-162 sampai TC-182 (SPEC-013) | Neppo, Claude |
