# Implementation Plan — SPEC-007 Fondasi frontend

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-21 | Neppo | Disetujui |

> `- [ ]` belum, `- [x]` selesai. `*` setelah kotak = sub-tugas opsional (tidak menahan induk). Tugas dalam satu **wave** tidak saling bergantung dan boleh paralel; wave dikerjakan berurutan. Rujukan `3.2` = Requirement 3, kriteria 2. Jangan mulai sebelum spec **Disetujui**; SPEC-005 dan SPEC-006 sudah selesai. Versi dependensi dikonfirmasi saat itu dan dipin di `pnpm-lock.yaml`.

## Wave 1 — Dependensi, konfigurasi, dan aturan lint

- [ ] 1. Dependensi dan skrip
  - [ ] 1.1 Tambahkan dependensi sesuai keputusan yang disetujui di design.md (`openapi-fetch`, `zod`, `@tanstack/react-query`, `server-only`, `clsx`, pustaka QR) dan dev (`openapi-typescript`, `fast-check`, Testing Library, DOM environment, `vitest-axe`, `@playwright/test`, `@axe-core/playwright`)
    - _Requirements: 4.1, 12.1_
  - [ ] 1.2 Skrip `generate:api`, `lint:tokens`, `test:e2e`; perbarui README frontend
    - _Requirements: 4.1, 2.5_

- [ ] 2. `lib/env.ts` (`parseServerEnv`, `instrumentation.ts` fail-fast) dan `rewrites` dev ke `API_INTERNAL_URL`; uji TC-110
  - _Requirements: 1.3, 1.4, 4.6_

- [ ] 3. Aturan ESLint: impor antar-fitur, `fetch` di luar `lib/api`, penyimpanan peramban, string `/admin/me` di luar `lib/session`, `lucide-react` per ikon; skrip `tools/check-no-raw-colors.mjs`; uji konfigurasi lint (TC-095)
  - _Requirements: 1.2, 2.5, 3.7, 4.7, 7.1_

## Wave 2 — Token, fungsi murni, dan klien API (paralel)

- [ ] 4. Token desain dan tema
  - [ ] 4.1 `globals.css` dengan `@theme` lengkap, `prefers-reduced-motion`; font Plus Jakarta Sans lewat `next/font` di `layout.tsx`
    - _Requirements: 2.1, 2.2, 2.6, 10.4_
  - [ ] 4.2 `lib/theme`: `contrastRatio`, `readableForeground`, `themeStyle`; uji PBT P1 (TC-094)
    - _Requirements: 2.3, 2.4_

- [ ] 5. Format dan validasi
  - [ ] 5.1 `formatRupiah`, `parseRupiah`, `formatTanggal`, `formatWaktu`; uji PBT P2 (TC-105)
    - _Requirements: 11.1, 11.2_
  - [ ] 5.2 Skema `zod` (`passwordSchema`, `loginSchema`, `totpSchema`, `changePasswordSchema`); fixture bersama `tools/fixtures/password-length.json` dan uji sisi backend; uji P10 (TC-106)
    - _Requirements: 11.3, 11.4_

- [ ] 6. Keamanan murni: `safeNext`, `decideAdminAccess`, `buildCsp`, `newNonce`; uji PBT P3, P8, P11 (TC-101, TC-102)
  - _Requirements: 6.1, 6.2, 6.3, 6.4, 6.5_

- [ ] 7. Klien API
  - [ ] 7.1 Hasilkan `schema.d.ts`; `client.ts` (CSRF, `credentials`), `problem.ts` (`toProblem`, `Retry-After`), `server.ts` (`server-only`, batas waktu 3 detik); uji P4, P5, P7 (TC-098, TC-099, TC-100)
    - _Requirements: 4.2, 4.3, 4.4, 4.5, 5.1, 5.3_
  - [ ] 7.2 Perluas `gate-openapi` di CI: regenerasi `schema.d.ts` dan bandingkan
    - _Requirements: 4.2_

- [ ] 8. `messages.ts` terstruktur per area (umum, error, auth, shell, toko) dengan pesan Indonesia dari `ui-ux-design.md` 9
  - _Requirements: 1.5, 5.1_

## Wave 3 — UI_Kit

- [ ] 9. Komponen dasar
  - [ ] 9.1 `Button`, `Spinner`, `Badge`, `Skeleton`, `EmptyState`, `ErrorState`
    - _Requirements: 3.1, 3.5, 3.6, 5.5_
  - [ ] 9.2 `Field`, `Input`, `Textarea`, `Checkbox`, `Switch`, `Select`
    - _Requirements: 3.1, 3.4_
  - [ ] 9.3 `Dialog`, `AlertDialog`, `Drawer`, `Menu`, `Tooltip`, `Tabs`, `Toast`, `StickyActionBar`
    - _Requirements: 3.1, 3.2_
  - [ ] 9.4 Uji komponen: axe tiap varian, keyboard, target 44 px, tombol memuat (P12, P13; TC-096, TC-097)
    - _Requirements: 3.2, 3.3, 3.5, 3.8_

## Wave 4 — Sesi, formulir, dan Shell

- [ ] 10. Sesi admin: `AdminSessionProvider`, `useAdminSession`, `can`, penyatuan satu `GET /admin/me`, pengalihan 401 dan `PASSWORD_CHANGE_REQUIRED`; uji P9 (TC-103)
  - _Requirements: 5.4, 7_

- [ ] 11. Penunjang formulir: `useApiForm`, `mapFieldErrors`, `useCountdown`; uji P6 (TC-099, TC-100)
  - _Requirements: 5.2, 5.3, 5.6_

- [ ] 12. `proxy.ts` (matcher `/admin/:path*`, pengalihan, CSP bernonce) dan `error.tsx`, `global-error.tsx`, `not-found.tsx`; uji dengan `NextRequest` (TC-101)
  - _Requirements: 5.8, 6, 10.3_

- [ ] 13. Shell
  - [ ] 13.1 `features/admin-shell`: `NAV`, `visibleNav`, `AdminShell` responsif, `UserMenu`, tautan "Lewati ke isi"; uji (TC-104)
    - _Requirements: 7.6, 9_
  - [ ] 13.2 `(store)/layout.tsx` dengan header dan `MobileBottomBar`; beranda statis dengan UI_Kit; tema bawaan di `<html>`
    - _Requirements: 10.1, 10.2, 10.4_

## Wave 5 — Halaman admin dan alur masuk

- [ ] 14. `features/admin-auth`: `OtpInput`, `QrCode` (dimuat malas), `LoginFlow` (login → TOTP atau pendaftaran → masuk), `ChangePasswordForm`; halaman `/admin/login`, `/admin/ganti-kata-sandi`, `/admin` (dasbor sementara); uji komponen dengan API tiruan (TC-107)
  - _Requirements: 8, 9.4_

## Wave 6 — E2E dan CI

- [ ] 15. Aktifkan `gate-e2e`
  - [ ] 15.1 Konfigurasi Playwright (6 lebar, trace mati), helper TOTP RFC 6238 untuk uji, fixture menyiapkan Pemilik dengan `app-cli create-owner`
    - _Requirements: 12.3, 12.4_
  - [ ] 15.2 Pekerjaan CI: PostgreSQL 18, bangun dan jalankan API serta `next start`, jalankan Playwright; hapus `if: false`; tambahkan ke daftar `needs` gerbang akhir
    - _Requirements: 12.3_
  - [ ] 15.3 Skenario TC-108 (alur penuh, kode salah, penguncian, kembali ke langkah 1) dan TC-109 (tanpa gulir horizontal, axe tiap halaman, navigasi per lebar)
    - _Requirements: 8, 9.1, 10, 12.4_

## Wave 7 — Penutupan

- [ ] 16. TSDoc untuk ekspor publik `lib/` dan `components/ui`; contoh merakit halaman admin baru (rute, `features/`, `useApiForm`) di README frontend
  - _Requirements: 12.6, 1.1_

- [ ] 17. Ukur kualitas: cakupan `lib` dan `components/ui` ≥ 85 %, `pnpm build` tanpa peringatan, catat ukuran JS awal beranda (TC-111)
  - _Requirements: 12.2, 12.5_

- [ ] 18. Selaraskan dokumen: ADR yang diterima di `../../../04-arsitektur.md` dan `../../sad.md` (bila ada); `../../module-map.md` 3.1 (berkas `proxy.ts`, `lib/security`, `lib/session`, `lib/theme`); catatan Caddy untuk `/api/v1/*` di baris SPEC-040 pada `../specification-index.md`; `gate-e2e` aktif di `../../engineering-standards.md` bila relevan; buktikan semua kriteria penerimaan, perbarui status spec, penuhi Definition of Done (`../../engineering-standards.md` 12)
  - _Requirements: semua_

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-21 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-21 | Disetujui Neppo | Neppo |
