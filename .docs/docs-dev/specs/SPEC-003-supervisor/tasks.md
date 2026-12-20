# Implementation Plan — SPEC-003 Supervisor dan isolasi kegagalan

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-20 | Neppo | Disetujui |

> `- [ ]` belum, `- [x]` selesai. `*` setelah kotak = sub-tugas opsional (tidak menahan induk). Tugas dalam satu **wave** tidak saling bergantung dan boleh paralel; wave dikerjakan berurutan. Rujukan `3.2` = Requirement 3, kriteria 2. Jangan mulai sebelum spec **Disetujui**; SPEC-001 dan SPEC-002 sudah selesai.

## Wave 1 — Kerangka crate

- [ ] 1. Siapkan crate `supervisor`
  - [ ] 1.1 Isi `Cargo.toml` (`shared-kernel`, `tokio` dengan fitur `rt`, `time`, `sync`, `macros`, `tokio-util`, `tracing`, `thiserror`; dev: `proptest`, `tokio` `test-util`) lewat `[workspace.dependencies]`
    - _Requirements: 1.1, 1.4_
  - [ ] 1.2 Buat modul `policy`, `health`, `job`, `runner`, `shutdown` dan `lib.rs` yang hanya me-re-export; definisikan `SupervisorError` dengan kode `JOB_NAME_DUPLICATE`, `RESTART_POLICY_INVALID`, `SUPERVISOR_STOPPING`
    - _Requirements: 1.1, 2.2, 3.6, 5.6_

## Wave 2 — Logika murni dan status (paralel)

- [ ] 2. Implementasi `policy` (C1)
  - [ ] 2.1 `RestartPolicy` (bawaan, `validate`), `RestartMode`, `ExitKind`, `Decision`
    - _Requirements: 3.1, 3.6_
  - [ ] 2.2 `RestartTracker::on_exit`: Backoff jenuh, jendela intensitas, reset stabil, mode
    - _Requirements: 3.2, 3.3, 3.4_
  - [ ] 2.3 Uji PBT P2–P5 (TC-045)
    - _Requirements: 8.2_

- [ ] 3. Implementasi `health` (C4)
  - [ ] 3.1 `JobStatus`, `JobHealth`, `HealthRegistry` (`snapshot`, `summary`), cap waktu dari `Clock`
    - _Requirements: 4.1, 4.2, 4.3, 4.4_
  - [ ] 3.2 Pastikan snapshot hanya kode stabil, tanpa pesan bebas (fitur `serde` opsional)
    - _Requirements: 4.5_
  - [ ] 3.3 Uji TC-053 dan properti P9
    - _Requirements: 4.1, 8.2_

## Wave 3 — Runtime pengawas

- [ ] 4. Implementasi `job` dan `runner` (C2, C3)
  - [ ] 4.1 `JobContext`, `JobError`, `JobResult`, `JobHandle`
    - _Requirements: 2.6_
  - [ ] 4.2 `spawn_supervised`: validasi kebijakan, nama unik, loop pengawas dengan Attempt di task terpisah, deteksi panic lewat `JoinError`
    - _Requirements: 1.2, 2.1, 2.2, 2.3, 2.4, 2.5_
  - [ ] 4.3 Penerapan `Decision`: tidur Backoff yang bisa dibatalkan, status Broken, log terstruktur (`job`, `attempt`, hasil; `error` untuk Broken; pesan panic dipotong 200 karakter)
    - _Requirements: 3.2, 3.4, 3.5, 3.7, 4.5, 7.1, 7.2, 7.3_
  - [ ] 4.4 Tambah `#[allow(clippy::disallowed_methods, reason = ...)]` hanya pada pemanggilan spawn di `runner.rs`
    - _Requirements: 1.2_

- [ ] 5. Implementasi `shutdown` (C5)
  - [ ] 5.1 `Supervisor::new/handle/health/shutdown`, `ShutdownReport`, penolakan daftar setelah shutdown, abort setelah grace
    - _Requirements: 5.1, 5.2, 5.3, 5.4, 5.5, 5.6_

## Wave 4 — Uji ketahanan dan kerangka worker (paralel)

- [ ] 6. Uji integrasi ketahanan dengan waktu virtual
  - [ ] 6.1 TC-046 (isolasi), TC-030 (job bergaya outbox), TC-047 (jeda dan log), TC-048 (Broken), TC-049 (reset stabil), TC-050 (shutdown); semua bernama `resilience_*`
    - _Requirements: 2.5, 3.2, 3.3, 3.4, 5, 8.3_

- [ ] 7. Kerangka `app-worker` (C6)
  - [ ] 7.1 `scheduler::periodic` dan uji TC-052
    - _Requirements: 6.2, 6.3_
  - [ ] 7.2 `jobs::register_all` dengan job contoh `heartbeat`
    - _Requirements: 6.1_
  - [ ] 7.3 `main.rs`: log JSON, Supervisor, sinyal SIGTERM/SIGINT, shutdown 20 detik, kode keluar
    - _Requirements: 6.1, 6.4, 6.5, 6.6_
  - [ ] 7.4 Uji proses TC-051 (SIGTERM → kode 0; startup gagal → kode ≠ 0)
    - _Requirements: 6.4, 6.5_

## Wave 5 — CI dan penutupan

- [ ] 8. Aktifkan gate `gate-resilience` di `.github/workflows/ci.yml`: ganti job yang dilewati dengan job nyata (uji `resilience_*`), hapus kata "dilewati" dari namanya, pastikan masuk `needs` pada `ci-ok`
  - _Requirements: 8.1_

- [ ] 9. Verifikasi lint
  - [ ] 9.1 Pastikan PR percobaan dengan `tokio::spawn` di crate lain gagal di gate lint (TC-034 tetap hijau)
    - _Requirements: 1.3, 6.6_
  - [ ]* 9.2 Jalankan `cargo-mutants` dan `cargo-llvm-cov` lokal sebelum PR
    - _Requirements: 8.4_

- [ ] 10. Dokumentasi `///` lengkap (kontrak Job: idempoten, patuh `cancelled()`, tanpa kunci melintasi `.await`) dan contoh doctest `spawn_supervised`
  - _Requirements: 8.5_

- [ ] 11. Ukur kualitas: cakupan ≥ 90 %, skor mutasi ≥ 80 % (TC-054)
  - _Requirements: 8.4_

- [ ] 12. Buktikan semua kriteria penerimaan, perbarui status di `../specification-index.md`, penuhi Definition of Done (`../../engineering-standards.md` 12)
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Disetujui Neppo | Neppo |
