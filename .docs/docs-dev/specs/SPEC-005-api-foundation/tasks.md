# Implementation Plan — SPEC-005 Fondasi API

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Disetujui |

> `- [x]` belum, `- [x]` selesai. `*` setelah kotak = sub-tugas opsional (tidak menahan induk). Tugas dalam satu **wave** tidak saling bergantung dan boleh paralel; wave dikerjakan berurutan. Rujukan `3.2` = Requirement 3, kriteria 2. Jangan mulai sebelum spec **Disetujui**; SPEC-002, SPEC-003, dan SPEC-004 sudah selesai.

## Wave 1 — Kerangka crate dan startup

- [x] 1. Siapkan crate `app-api` sebagai pustaka dan binary
  - [x] 1.1 Tambahkan dependensi ke `[workspace.dependencies]` (`axum`, `tower`, `tower-http`, `utoipa`, `utoipa-axum`, `http-body-util`, `serde_path_to_error`) dengan versi terbaru yang dikonfirmasi saat itu; isi `Cargo.toml` `app-api` sesuai tabel dependensi di design
    - _Requirements: 1.1, 1.6_
  - [x] 1.2 Buat struktur modul sesuai design; `lib.rs` hanya me-re-export; `main.rs` tipis
    - _Requirements: 1.1_
  - [x] 1.3 `config.rs`: `ApiConfig::parse`, tipe `Secret`, penolakan bind publik; uji PBT P11 (TC-075)
    - _Requirements: 1.2, 1.3, 1.4_
  - [x] 1.4 `db.rs`: pool API (maks 10, acquire 3 s, `statement_timeout` 5 s) dan cek `SELECT 1`; pesan error menyamarkan kata sandi
    - _Requirements: 1.3, 1.5_
  - [x] 1.5 `main.rs`: perintah `openapi`, log JSON, urutan startup, kode keluar
    - _Requirements: 1.1, 1.7_

## Wave 2 — Komponen murni dan penunjang (paralel)

- [x] 2. Error (C2)
  - [x] 2.1 `ApiError`, `ErrorBody`, `status_for`, `From<DomainError>`, `From<ValidationError>`, `IntoResponse` dengan `Retry-After`
    - _Requirements: 2.1, 2.2, 2.3, 2.5, 2.6_
  - [x] 2.2 `catalog.rs`: tabel kode → pesan Indonesia dan pesan umum per `ErrorKind`; uji kualitas katalog
    - _Requirements: 2.4_
  - [x] 2.3 Uji TC-068 (P2, P3)
    - _Requirements: 2.1, 2.2, 9.3_

- [x] 3. Ekstraktor (C3): trait `Validate`, `ApiJson`, `ApiQuery`, `ApiPath` dan pemetaan penolakan
  - _Requirements: 2.7, 2.8_

- [x] 4. Request_Id dan log (C4)
  - [x] 4.1 `accept_request_id` murni dan uji PBT P4
    - _Requirements: 4.1_
  - [x] 4.2 Middleware `request_id` dan `access_log` (span, baris akhir, templat rute, `unmatched`, header sensitif)
    - _Requirements: 4.2, 4.3, 4.4, 4.5, 4.6_

- [x] 5. Statistik (`stats.rs`): penghitung atomik, histogram, `StatsSnapshot`
  - _Requirements: 6.5, 6.7_

## Wave 3 — Tumpukan middleware dan rute

- [x] 6. Isolasi dan header (C5, C6)
  - [x] 6.1 `headers.rs`
    - _Requirements: 5.1, 5.2, 5.3_
  - [x] 6.2 `panic.rs` dengan `CatchPanicLayer::custom`
    - _Requirements: 3.1, 3.2_
  - [x] 6.3 `limits.rs`: `limits_for`, shed 256, timeout, batas badan (`Content-Length` dan `Limited`); uji PBT P5
    - _Requirements: 3.3, 3.4, 3.5, 3.6_
  - [x] 6.4 `errors/normalize.rs`: penormal error
    - _Requirements: 2.1_
  - [x] 6.5 `with_middleware`: rakit sesuai urutan di design
    - _Requirements: 3, 4, 5_

- [x] 7. Rute dan siklus hidup (C7)
  - [x] 7.1 `routes/health.rs` (`getHealth`) dan `routes/internal.rs` (`ready`, `/internal/stats`)
    - _Requirements: 6.1, 6.2, 6.3, 6.5, 5.4_
  - [x] 7.2 `lifecycle.rs`: penangan sinyal, flag shutdown, `serve` dengan grace 20 detik
    - _Requirements: 6.4, 7.1, 7.2, 7.3, 7.4_

## Wave 4 — OpenAPI dan gate

- [x] 8. OpenAPI (C8)
  - [x] 8.1 `openapi.rs`: `ApiDoc`, komponen bersama (`ErrorBody`, `FieldErrorBody`, paginasi), `StandardErrors`
    - _Requirements: 8.1, 8.3_
  - [x] 8.2 Pastikan cara mengisi `x-permission` (atribut `extensions` atau `Modify`) di versi `utoipa` yang terpasang dan terapkan; tulis Doc_Lint
    - _Requirements: 8.4_
  - [x] 8.3 Perintah `app-api openapi`, determinisme, dan commit `backend/openapi.json`; uji P10
    - _Requirements: 8.2, 8.6, 8.7_
  - [x] 8.4 Aturan uji arsitektur: `.route(` mentah hanya di `routes/internal.rs`
    - _Requirements: 8.1_
  - [x] 8.5 Aktifkan `gate-openapi` di `.github/workflows/ci.yml`: regenerasi dan `diff`, Doc_Lint, `redocly lint` (versi dikunci); hapus kata "dilewati" dari namanya dan masukkan ke `needs` `ci-ok`
    - _Requirements: 8.5, 9.1_

## Wave 5 — Uji integrasi

- [x] 9. Uji
  - [x] 9.1 TC-029 (panic di satu handler sambil 100 permintaan; P1) dan masukkan ke job `gate-resilience`
    - _Requirements: 3.1, 3.2, 9.2_
  - [x] 9.2 TC-069, TC-070 (P4, P9), TC-071 (P5, P6), TC-073
    - _Requirements: 2.7, 2.8, 3, 4, 5_
  - [x] 9.3 TC-072 (`ready` dan shutdown, P7), TC-076 (statistik), TC-075 (startup)
    - _Requirements: 1, 6, 7_
  - [x] 9.4 TC-074 (OpenAPI di CI)
    - _Requirements: 8, 9.1_

## Wave 6 — Penutupan

- [x] 10. Dokumentasi `///` lengkap termasuk `# Errors`, dan contoh pembuatan endpoint baru (rute + `utoipa::path` + `ApiError`) di komentar modul `routes`
  - _Requirements: 9.5_

- [x] 11. Ukur kualitas: cakupan ≥ 90 %, skor mutasi ≥ 80 % pada `errors`, `request_id`, `limits` (TC-077)
  - _Requirements: 9.4_
  - [x]* 11.1 Jalankan `cargo-mutants` lokal sebelum PR

- [x] 12. Selaraskan dokumen: ADR-012 dan ADR-013 di `../../../04-arsitektur.md` dan `../../sad.md`; `../../sad.md` 8.5 (validasi tanpa `validator`); persyaratan Caddy (blokir `/api/v1/ready` dan `/internal/*`) di baris SPEC-040 pada `../specification-index.md`; buktikan semua kriteria penerimaan, perbarui status spec, penuhi Definition of Done (`../../engineering-standards.md` 12)
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Disetujui Neppo | Neppo |
