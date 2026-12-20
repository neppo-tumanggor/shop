# Requirements Document — SPEC-002 Shared kernel

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Disetujui |

## Introduction

Spec ini membangun crate `shared-kernel`, yaitu kumpulan kecil tipe yang dipakai bersama oleh semua konteks (hubungan **R19 Shared Kernel** di `../../context-map.md`). Isinya: uang (`Rupiah`), ID bertipe, waktu yang bisa disimulasikan (`Clock`), alamat (`Address`), string tak kosong, tipe error dasar, dan paginasi. Tujuannya agar kesalahan umum (salah jumlah uang, tertukar ID, waktu tak bisa diuji, alamat tidak valid) dicegah oleh compiler dan uji, bukan oleh disiplin manual.

Rujukan: BR-004 · `../../context-map.md` R19 dan 5.1 · `../../module-map.md` 2.1 dan 2.2 · `../../sad.md` 8.1 dan 8.3 · `../../engineering-standards.md` 2.3, 2.4, 2.5, 5 · ADR-010 (diusulkan), ADR-014 · Q-21 · FR-008, FR-024, FR-027 (pengguna `Address`).

**Bergantung pada:** SPEC-001 (workspace, lint, CI, uji arsitektur).

**Di luar ruang lingkup:** aturan bisnis konteks (total pesanan, kupon, stok, tarif ongkir) yang memakai tipe ini; daftar master wilayah (spec Pengiriman); pemetaan error ke HTTP (`app-api`, spec API); format tampilan di frontend (`lib/format`).

## Glossary

- **Shared_Kernel**: crate `backend/crates/shared-kernel`.
- **Rupiah**: nilai uang dalam rupiah bulat, tidak negatif.
- **Typed_Id**: ID per entitas (mis. `OrderId`, `VariantId`) berbasis UUID v7.
- **Clock**: sumber waktu yang disuntikkan; `SystemClock` di produksi, `ManualClock` di uji.
- **Address**: alamat pengiriman Indonesia yang sudah divalidasi.
- **Region_Key**: pasangan provinsi dan kota/kabupaten yang dinormalkan, dipakai mencocokkan tarif ongkir.
- **Domain_Error**: kontrak error dasar dengan kode stabil dan jenis (`ErrorKind`).
- **Architecture_Test**: uji arsitektur dari SPEC-001 (`backend/tests/architecture.rs`).
- **Page_Request** / **Page**: permintaan dan hasil paginasi berbasis kursor.

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci (WHEN, IF … THEN, WHILE, WHERE, THE … SHALL) dalam bahasa Inggris, isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Batas dan kemurnian crate

**User Story:** Sebagai pengembang, saya ingin shared kernel kecil, murni, dan stabil, agar semua konteks bisa memakainya tanpa saling bergantung.

#### Acceptance Criteria
1. THE Shared_Kernel SHALL tidak bergantung pada crate internal mana pun di workspace.
2. THE Shared_Kernel SHALL tidak melakukan I/O dan tidak bergantung pada `tokio`, `axum`, atau `sqlx` di fitur bawaannya.
3. THE Shared_Kernel SHALL hanya memakai dependensi pihak ketiga yang tercantum di design (bagian Components and Interfaces).
4. IF sebuah PR menambah dependensi ke Shared_Kernel yang tidak ada di daftar izin design, THEN THE Architecture_Test SHALL gagal dengan pesan yang merujuk R19.
5. THE Shared_Kernel SHALL tidak berisi `unwrap`, `expect`, `panic!`, atau `unsafe` di kode produksi.

### Requirement 2 — Uang (`Rupiah`)

**User Story:** Sebagai pemilik toko, saya ingin setiap perhitungan uang tepat sampai rupiah, agar total pesanan tidak pernah salah (BR-004).

#### Acceptance Criteria
1. THE Rupiah SHALL menyimpan nilai sebagai bilangan bulat rupiah tanpa pecahan, dengan rentang 0 sampai `i64::MAX`.
2. IF Rupiah dibuat dari nilai negatif, THEN THE Shared_Kernel SHALL mengembalikan error `MONEY_NEGATIVE`.
3. WHEN dua Rupiah dijumlahkan atau Rupiah dikalikan dengan jumlah barang, THE Rupiah SHALL memakai operasi terperiksa dan mengembalikan error `MONEY_OVERFLOW` bila hasilnya melewati batas.
4. IF hasil pengurangan Rupiah akan negatif, THEN THE Rupiah SHALL mengembalikan error `MONEY_NEGATIVE`, dan SHALL menyediakan pengurangan jenuh (`saturating_sub`) terpisah untuk kasus diskon yang dibatasi nol.
5. WHEN diskon persen dihitung, THE Rupiah SHALL menerima persen dalam basis poin (0–10.000) dan membulatkan hasil diskon ke bawah, sehingga diskon tidak pernah melebihi nilai asal.
6. THE Rupiah SHALL tidak menyediakan operator `+`, `-`, `*` biasa yang bisa diam-diam overflow.
7. THE Rupiah SHALL diserialisasi ke JSON sebagai bilangan bulat dan dibaca kembali tanpa perubahan nilai.
8. THE Rupiah SHALL menyediakan format tampilan Indonesia `Rp 1.250.000` untuk email dan log.

### Requirement 3 — ID bertipe

**User Story:** Sebagai pengembang, saya ingin ID setiap entitas punya tipe sendiri, agar `OrderId` tidak bisa tertukar dengan `CustomerId`.

#### Acceptance Criteria
1. THE Shared_Kernel SHALL menyediakan makro untuk mendefinisikan Typed_Id, dan SHALL mendefinisikan ID untuk setiap agregat di `../../domain-map.md` bagian 4.
2. WHEN Typed_Id baru dibuat oleh aplikasi, THE Shared_Kernel SHALL membuat UUID versi 7.
3. IF teks yang di-parse bukan UUID yang valid, THEN THE Shared_Kernel SHALL mengembalikan error `INVALID_ID`.
4. THE Typed_Id SHALL tidak dapat dikonversi langsung ke Typed_Id jenis lain tanpa melewati UUID mentah secara eksplisit.
5. THE Typed_Id SHALL diserialisasi ke JSON dan ke teks sebagai string UUID huruf kecil berformat standar, dan dibaca kembali tanpa perubahan.
6. WHEN dua Typed_Id dibuat berurutan oleh proses yang sama, THE Typed_Id SHALL terurut sesuai waktu pembuatannya.

### Requirement 4 — Waktu (`Clock`)

**User Story:** Sebagai pengembang, saya ingin waktu disuntikkan, agar aturan berbasis waktu (mis. selesai otomatis 7 hari, BR-009; reservasi stok kedaluwarsa) bisa diuji tanpa menunggu.

#### Acceptance Criteria
1. THE Shared_Kernel SHALL menyediakan trait Clock dengan metode yang mengembalikan waktu sekarang dalam UTC.
2. THE Shared_Kernel SHALL menyediakan `SystemClock` untuk produksi dan `ManualClock` untuk uji yang bisa diatur dan dimajukan.
3. WHILE uji memakai ManualClock, THE Clock SHALL mengembalikan waktu yang sama sampai uji memajukannya secara eksplisit.
4. THE Shared_Kernel SHALL menyediakan konversi waktu UTC ke zona `Asia/Jakarta` untuk teks email dan log.
5. IF kode di luar Shared_Kernel dan crate `app-*` memanggil fungsi waktu kalender sistem secara langsung (`Utc::now`, `SystemTime::now`), THEN THE CI SHALL menggagalkan gate lint.

### Requirement 5 — Alamat (`Address`)

**User Story:** Sebagai pembeli, saya ingin alamat saya diperiksa saat diisi, agar paket tidak salah kirim dan ongkir dihitung dari wilayah yang benar (FR-008, FR-024, FR-027).

#### Acceptance Criteria
1. THE Address SHALL memuat nama penerima, nomor ponsel, alamat jalan, kecamatan, kota/kabupaten, provinsi, kode pos, dan catatan opsional.
2. WHEN Address dibuat, THE Shared_Kernel SHALL memangkas spasi berlebih di semua kolom dan menolak kolom wajib yang kosong dengan error `ADDRESS_INVALID` yang menyebut nama kolomnya.
3. IF kode pos bukan 5 digit angka, THEN THE Shared_Kernel SHALL menolak Address dengan error `ADDRESS_INVALID` untuk kolom `postal_code`.
4. WHEN nomor ponsel diisi dengan awalan `08`, `62`, atau `+62`, THE Shared_Kernel SHALL menormalkannya ke format `+628…`; IF hasilnya bukan 10–15 digit, THEN THE Shared_Kernel SHALL menolaknya dengan error `ADDRESS_INVALID` untuk kolom `phone`.
5. THE Address SHALL menyediakan Region_Key dari provinsi dan kota/kabupaten yang dinormalkan (huruf kecil, spasi tunggal), sehingga penulisan yang berbeda hanya karena huruf besar/kecil atau spasi menghasilkan kunci yang sama.
6. THE Address SHALL membatasi panjang setiap kolom sesuai design dan menolak yang melebihi batas.
7. THE Address SHALL tidak menampilkan nomor ponsel utuh di format `Debug`, agar tidak bocor ke log (`engineering-standards.md` 2.6).

### Requirement 6 — String tak kosong

**User Story:** Sebagai pengembang, saya ingin tipe untuk teks wajib, agar nama produk atau nama penerima kosong tidak pernah masuk ke domain.

#### Acceptance Criteria
1. THE Shared_Kernel SHALL menyediakan `NonEmptyString` dengan batas panjang maksimum yang ditentukan saat dibuat.
2. IF teks setelah dipangkas kosong atau melebihi batas panjang (dihitung dalam karakter, bukan byte), THEN THE Shared_Kernel SHALL mengembalikan error validasi.

### Requirement 7 — Error dasar

**User Story:** Sebagai pengembang API, saya ingin semua error domain punya kode stabil dan jenis yang jelas, agar pemetaan ke HTTP seragam (`sad.md` 8.3).

#### Acceptance Criteria
1. THE Shared_Kernel SHALL menyediakan enum `ErrorKind` dengan nilai Validation, NotFound, Conflict, Unauthorized, Forbidden, RateLimited, dan Internal.
2. THE Shared_Kernel SHALL menyediakan trait Domain_Error yang mewajibkan setiap error memberikan kode stabil (`SCREAMING_SNAKE_CASE`) dan ErrorKind.
3. THE Shared_Kernel SHALL menyediakan `ValidationError` yang dapat memuat lebih dari satu kesalahan per kolom.
4. THE Domain_Error SHALL tidak memuat data pribadi di pesan atau detailnya.

### Requirement 8 — Paginasi

**User Story:** Sebagai admin, saya ingin daftar panjang (produk, pesanan) tetap cepat dibuka di halaman mana pun.

#### Acceptance Criteria
1. THE Page_Request SHALL memakai kursor, bukan offset, dengan batas bawaan 20 dan maksimum 100.
2. IF batas yang diminta di luar 1–100, THEN THE Shared_Kernel SHALL menolaknya dengan error `PAGINATION_INVALID`.
3. THE Page SHALL memuat daftar item dan kursor berikutnya, yang kosong bila tidak ada halaman lagi.
4. IF kursor yang diterima rusak atau tidak dapat dibaca, THEN THE Shared_Kernel SHALL mengembalikan error `PAGINATION_INVALID`, bukan panic.

### Requirement 9 — Kualitas uji

**User Story:** Sebagai pemilik platform, saya ingin fondasi ini teruji paling ketat, karena semua modul lain bergantung padanya.

#### Acceptance Criteria
1. THE Shared_Kernel SHALL memiliki cakupan uji baris ≥ 95 % (`cargo-llvm-cov`).
2. THE Shared_Kernel SHALL memiliki uji berbasis properti (`proptest`) untuk setiap Correctness Property di design.
3. THE Shared_Kernel SHALL mencapai skor mutasi ≥ 80 % (`cargo-mutants`) pada modul `money`, `ids`, dan `address`.
4. THE Shared_Kernel SHALL memiliki komentar dokumentasi `///` pada setiap item publik, termasuk bagian `# Errors` untuk fungsi yang bisa gagal.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Disetujui Neppo | Neppo |
