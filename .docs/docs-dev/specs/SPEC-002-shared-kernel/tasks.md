# Implementation Plan — SPEC-002 Shared kernel

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Disetujui |

> `- [ ]` belum, `- [x]` selesai. `*` setelah kotak = sub-tugas opsional (tidak menahan induk). Tugas dalam satu **wave** tidak saling bergantung dan boleh paralel; wave dikerjakan berurutan. Rujukan `2.3` = Requirement 2, kriteria 3. Jangan mulai sebelum spec **Disetujui** dan SPEC-001 sudah di-merge.

## Wave 1 — Kerangka crate dan error dasar

- [ ] 1. Siapkan crate `shared-kernel`
  - [ ] 1.1 Isi `Cargo.toml` dengan dependensi dari daftar izin design (lewat `[workspace.dependencies]`), fitur `serde` (bawaan) dan `sqlx` (opsional)
    - _Requirements: 1.2, 1.3_
  - [ ] 1.2 Buat modul `money`, `ids`, `clock`, `address`, `text`, `error`, `pagination` kosong dan `lib.rs` yang hanya me-re-export
    - _Requirements: 1.1_
  - [ ] 1.3 Tambah aturan Architecture_Test: daftar izin dependensi `shared-kernel` dan larangan dependensi ke crate workspace
    - _Requirements: 1.1, 1.4_

- [ ] 2. Implementasi `error`: `ErrorKind`, trait `DomainError`, `FieldError`, `ValidationError`
  - _Requirements: 7.1, 7.2, 7.3, 7.4_

## Wave 2 — Value object (paralel)

- [ ] 3. Implementasi `money` (C1)
  - [ ] 3.1 `Rupiah`, `BasisPoints`, konstruktor dan operasi terperiksa, `percent_off`, `sum`
    - _Requirements: 2.1, 2.2, 2.3, 2.4, 2.5, 2.6_
  - [ ] 3.2 Serde `try_from`/`into` i64 dan `Display` `Rp 1.250.000`
    - _Requirements: 2.7, 2.8_
  - [ ] 3.3 Uji PBT P1–P5 dan unit TC-037
    - _Requirements: 9.2_

- [ ] 4. Implementasi `ids` (C2)
  - [ ] 4.1 Makro `define_id!` dan semua ID di tabel C2
    - _Requirements: 3.1, 3.2, 3.3, 3.4, 3.5_
  - [ ] 4.2 Uji PBT P6–P7 dan unit parse salah
    - _Requirements: 3.6, 9.2_

- [ ] 5. Implementasi `clock` (C3)
  - [ ] 5.1 `Clock`, `SystemClock`, `ManualClock`, `to_jakarta`
    - _Requirements: 4.1, 4.2, 4.3, 4.4_
  - [ ] 5.2 Tambah `disallowed-methods` waktu kalender di `clippy.toml` beserta `#[allow]` setempat di `SystemClock`
    - _Requirements: 4.5_
  - [ ] 5.3 Uji PBT P12 dan unit konversi WIB
    - _Requirements: 9.2_

- [ ] 6. Implementasi `text` (C5): `NonEmptyString` dengan batas karakter
  - _Requirements: 6.1, 6.2_

- [ ] 7. Implementasi `pagination` (C7)
  - [ ] 7.1 `PageRequest`, `Cursor` (base64url), `Page<T>`
    - _Requirements: 8.1, 8.2, 8.3, 8.4_
  - [ ] 7.2 Uji PBT P11 dan batas `limit`
    - _Requirements: 9.2_

## Wave 3 — Alamat dan integrasi

- [ ] 8. Implementasi `address` (C4, memakai `text` dan `error`)
  - [ ] 8.1 `AddressInput`, `Address`, `Phone`, `PostalCode`, `RegionKey`; validasi mengumpulkan semua kesalahan
    - _Requirements: 5.1, 5.2, 5.3, 5.4, 5.5, 5.6_
  - [ ] 8.2 `Debug` yang menyamarkan ponsel
    - _Requirements: 5.7_
  - [ ] 8.3 Uji PBT P8–P10 dan tabel contoh TC-041
    - _Requirements: 9.2_

- [ ] 9. Fitur opsional `sqlx`: `Type/Encode/Decode` untuk `Rupiah` dan semua `XxxId`
  - [ ]* 9.1 Uji integrasi bolak-balik dengan PostgreSQL 18 di CI
  - _Requirements: 1.2_

## Wave 4 — Verifikasi dan penutupan

- [ ] 10. Dokumentasi `///` lengkap dengan `# Errors` dan contoh doctest untuk `Rupiah` dan `Address`
  - _Requirements: 9.4_

- [ ] 11. Ukur kualitas
  - [ ] 11.1 Cakupan ≥ 95 % (`cargo-llvm-cov`)
    - _Requirements: 9.1_
  - [ ] 11.2 Skor mutasi ≥ 80 % pada `money`, `ids`, `address` (`cargo-mutants`)
    - _Requirements: 9.3_
  - [ ]* 11.3 PR percobaan untuk TC-040 (lint waktu) dan TC-043 (dependensi terlarang)

- [ ] 12. Buktikan semua kriteria penerimaan, perbarui status di `../specification-index.md`, penuhi Definition of Done (`../../engineering-standards.md` 12)
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Disetujui Neppo | Neppo |
