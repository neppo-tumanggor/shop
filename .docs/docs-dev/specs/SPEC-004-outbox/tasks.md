# Implementation Plan — SPEC-004 Transactional outbox dan amplop event

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Disetujui |

> `- [ ]` belum, `- [x]` selesai. `*` setelah kotak = sub-tugas opsional (tidak menahan induk). Tugas dalam satu **wave** tidak saling bergantung dan boleh paralel; wave dikerjakan berurutan. Rujukan `3.2` = Requirement 3, kriteria 2. Jangan mulai sebelum spec **Disetujui**; SPEC-002 dan SPEC-003 sudah selesai.

## Wave 1 — Kerangka crate dan logika murni

- [ ] 1. Siapkan crate `outbox`
  - [ ] 1.1 Tambahkan fitur `json` pada `sqlx` di `[workspace.dependencies]`; isi `Cargo.toml` `outbox` (`shared-kernel`, `sqlx`, `serde`, `serde_json`, `tokio` `rt`/`time`/`sync`/`macros`, `tokio-util`, `thiserror`, `tracing`; dev: `proptest`, `tokio` `test-util`)
    - _Requirements: 1.1, 1.3_
  - [ ] 1.2 Buat modul `event`, `error`, `writer`, `consumer`, `retry`, `dispatcher`, `maintenance` dan `lib.rs` yang hanya me-re-export
    - _Requirements: 1.1_

- [ ] 2. Implementasi `error` dengan semua kode stabil (`DomainError` dari `shared-kernel`) dan `ConsumerError`
  - _Requirements: 2, 4.2, 4.3_

## Wave 2 — Amplop, kebijakan coba ulang, kontrak Consumer (paralel)

- [ ] 3. Implementasi `event` (C1)
  - [ ] 3.1 `Actor`, `NewEvent::new` dengan semua aturan validasi, pemindai kolom terlarang iteratif (kedalaman maks 32)
    - _Requirements: 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7_
  - [ ] 3.2 Uji PBT P7 dan kasus tetap TC-056
    - _Requirements: 10.2_

- [ ] 4. Implementasi `retry` (C4): `retry_delay`, `on_failure`
  - [ ] 4.1 Fungsi murni dengan aritmetika jenuh dan konstanta `BASE_DELAY`, `MAX_DELAY`, `MAX_AGE`
    - _Requirements: 5.5, 5.6_
  - [ ] 4.2 Uji PBT P3 (TC-055)
    - _Requirements: 10.2_

- [ ] 5. Implementasi `consumer` (C3): `EventConsumer`, `Subscription`, dokumentasi kontrak idempotensi
  - _Requirements: 4.1, 4.2, 4.6_

## Wave 3 — Skema dan penulisan

- [ ] 6. Migrasi dan penulis
  - [ ] 6.1 Tulis `backend/migrations/<stempel>_outbox_create_events.sql` sesuai Data Models
    - _Requirements: 8.1, 8.2_
  - [ ] 6.2 Implementasi `write_event` (C2) dengan `query!` terperiksa, pemetaan `23505` → `EVENT_ID_DUPLICATE`, dan `pg_notify`
    - _Requirements: 3.1, 3.3, 3.4, 3.5_
  - [ ] 6.3 Hasilkan dan commit data offline `.sqlx/` (`cargo sqlx prepare --workspace`)
    - _Requirements: 8.3, 8.4_
  - [ ] 6.4 Uji integrasi TC-057 (commit, rollback, ID ganda; P1, P8) dengan `#[sqlx::test]`
    - _Requirements: 3.2, 10.1_

- [ ] 7. Aktifkan `gate-migrations` di `.github/workflows/ci.yml`: service `postgres:18`, `sqlx migrate run` dari nol, `cargo sqlx prepare --workspace --check` (versi `sqlx-cli` dikunci); ganti nama job tanpa "dilewati" dan masukkan ke `needs` `ci-ok`
  - _Requirements: 8.3, 8.4, 8.5_

## Wave 4 — Pengantar dan pemeliharaan (paralel)

- [ ] 8. Implementasi `dispatcher` (C5)
  - [ ] 8.1 `Dispatcher::new` (nama Consumer unik), kueri klaim dengan Lease, `run_once`
    - _Requirements: 4.3, 4.4, 5.1, 5.2, 5.10_
  - [ ] 8.2 Pemrosesan Event: hitung `pending`, panggil Consumer di luar transaksi, simpan hasil dengan pemeriksaan kepemilikan Lease, log terstruktur tanpa payload
    - _Requirements: 4.5, 5.3, 5.4, 5.5, 5.6, 5.8, 5.9, 7.4_
  - [ ] 8.3 `run_until_cancelled`: `PgListener`, polling 1 detik, sambung ulang, pembatalan
    - _Requirements: 1.4, 6.1, 6.2, 6.3, 6.5_
  - [ ] 8.4 Uji TC-058, TC-059, TC-060, TC-061, TC-062, TC-063 (P2, P4, P5, P6, P10)
    - _Requirements: 5, 6.4, 10.1, 10.3_

- [ ] 9. Implementasi `maintenance` (C6)
  - [ ] 9.1 `queue_stats`
    - _Requirements: 7.1_
  - [ ] 9.2 `purge_processed` per kelompok 1.000
    - _Requirements: 7.2, 7.3_
  - [ ] 9.3 Uji TC-064 (P9)
    - _Requirements: 10.1_

## Wave 5 — Pemasangan di `app-worker`

- [ ] 10. Hubungkan ke Worker (C7)
  - [ ] 10.1 `db.rs`: `connect` dengan pool terpisah (maks 5, acquire 5 s, `statement_timeout` 15 s) dan cek `SELECT 1`; startup gagal → kode keluar ≠ 0 tanpa mencetak kata sandi
    - _Requirements: 9.1, 9.2_
  - [ ] 10.2 `jobs/outbox.rs`: daftarkan `outbox_dispatch` dan `outbox_cleanup`, fungsi `consumers()` kosong; hapus job `heartbeat`
    - _Requirements: 9.3, 9.4, 9.5_
  - [ ] 10.3 Perbarui `main.rs` memakai `DATABASE_URL`
    - _Requirements: 9.1, 9.2_
  - [ ] 10.4 Uji TC-030 (Consumer panic berulang di job sungguhan) dan TC-066 (startup dan status job)
    - _Requirements: 9.2, 9.4_

## Wave 6 — Verifikasi dan penutupan

- [ ] 11. Pastikan uji arsitektur tetap hijau (graf dependensi dan awalan `outbox_`)
  - _Requirements: 1.1, 1.2, 8.5_

- [ ] 12. Dokumentasi `///` lengkap termasuk `# Errors` dan contoh pemakaian `write_event` dan `EventConsumer`
  - _Requirements: 10.5_

- [ ] 13. Ukur kualitas: cakupan ≥ 90 %, skor mutasi ≥ 80 % pada `outbox` (TC-067)
  - _Requirements: 10.4_
  - [ ]* 13.1 Jalankan `cargo-mutants` lokal sebelum PR

- [ ] 14. Selaraskan dokumen: `../../context-map.md` definisi tabel outbox; buktikan semua kriteria penerimaan, perbarui status di `../specification-index.md`, penuhi Definition of Done (`../../engineering-standards.md` 12)
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Disetujui Neppo | Neppo |
