# Specification Index

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.32 | 2026-12-25 | Neppo | Draf |

> Daftar induk semua spesifikasi (spec) untuk pengembangan **spec-driven**. Setiap fitur atau modul dikerjakan hanya setelah spec-nya berstatus **Disetujui**. Spec menurunkan kebutuhan dari dokumen di atasnya (`../../02-srs.md`, `../prd.md`) menjadi rancangan yang cukup rinci untuk langsung diimplementasikan dan diuji oleh AI agent.

## 1. Alur spec-driven (gaya Kiro)

Setiap spec adalah **satu folder** berisi tiga dokumen yang ditulis berurutan (alur *Requirements-First*):

```
specs/SPEC-xxx-<slug>/
├── requirements.md   1. APA  — user story + kriteria penerimaan EARS
├── design.md         2. BAGAIMANA — arsitektur, komponen, antarmuka, data, correctness properties, error, strategi uji
└── tasks.md          3. LANGKAH — rencana implementasi berupa kotak centang, dikelompokkan per gelombang (wave)
```

```
 FR / US / ADR ──► requirements.md ──► design.md ──► tasks.md ──► Disetujui ──► Implementasi ──► Selesai
                      (ditinjau)        (ditinjau)    (ditinjau)                (centang tugas)
        ▲                                                                            │
        └──────────── perubahan: ubah requirements → selaraskan design → selaraskan tasks ◄┘
```

1. **Requirements:** tulis user story dan kriteria penerimaan EARS dari FR/US/BR di `../../02-srs.md` dan `../prd.md`.
2. **Design:** rancang solusi yang memenuhi setiap kriteria; nyatakan correctness properties yang akan diuji dengan uji berbasis properti.
3. **Tasks:** pecah design menjadi tugas kecil yang bisa dikerjakan dan diverifikasi sendiri; setiap tugas merujuk kriteria (`_Requirements: 2.1, 2.3_`).
4. **Persetujuan:** Neppo meninjau ketiga dokumen; bagian "Keputusan terbuka" di `design.md` harus kosong.
5. **Implementasi:** AI agent mengerjakan `tasks.md` gelombang demi gelombang, mencentang tugas yang selesai; PR menyebut `SPEC-xxx` dan nomor tugas.
6. **Perubahan:** jika kebutuhan atau rancangan berubah, ubah `requirements.md` dulu, lalu selaraskan `design.md` dan `tasks.md` (tugas yang sudah selesai ditinjau ulang).
7. **Selesai:** semua tugas wajib tercentang, kriteria penerimaan terbukti oleh uji, Definition of Done (`../engineering-standards.md` bagian 12) terpenuhi.

## 2. Status

| Status | Arti |
|--------|------|
| Belum ditulis | Ada di indeks, file belum dibuat |
| Draf | Sedang ditulis |
| Ditinjau | Menunggu persetujuan Neppo |
| Disetujui | Siap diimplementasikan |
| Dikerjakan | Ada PR yang sedang berjalan |
| Selesai | Terimplementasi dan terverifikasi |
| Ditunda | Dipindah ke rilis berikutnya |
| Diganti | Digantikan spec lain (sebutkan penggantinya) |

## 3. Konvensi

- Nama folder: `SPEC-<nomor>-<slug>/`, mis. `SPEC-022-checkout/`. Nomor per tahap: 001–009 M1, 010–019 M2, 020–029 M3, 030–039 M4, 040–049 M5, 050+ rilis 1.x.
- Satu spec = satu kemampuan yang bisa dirilis dan diuji sendiri; lebih baik beberapa spec kecil daripada satu spec besar.
- Setiap dokumen memakai blok versi dan riwayat perubahan; ketiga dokumen sebuah spec berbagi status yang sama.
- Spec merujuk, bukan menyalin: BR, FR, Q, ADR, kontrak (`../context-map.md`), dan lokasi modul (`../module-map.md`) cukup disebut ID-nya.
- Kasus uji baru diberi ID `TC-xxx` dan ditambahkan ke `../../05-rencana-uji.md`.

## 4. Format tiap dokumen

### 4.1 `requirements.md`
```markdown
# Requirements Document — SPEC-xxx <Judul>
## Introduction            — tujuan, rujukan, di luar ruang lingkup
## Glossary                — istilah dan nama sistem yang dipakai di kriteria (mis. THE Order_Service)
## Requirements
### Requirement 1 — <nama>
**User Story:** Sebagai <peran>, saya ingin <kemampuan>, agar <manfaat>.
#### Acceptance Criteria
1. WHEN <pemicu>, THE <sistem> SHALL <respons>.
2. IF <kondisi tidak diinginkan>, THEN THE <sistem> SHALL <respons>.
3. WHILE <keadaan>, THE <sistem> SHALL <respons>.
4. WHERE <fitur opsional aktif>, THE <sistem> SHALL <respons>.
5. THE <sistem> SHALL <respons yang selalu berlaku>.
```
Kata kunci EARS dalam bahasa Inggris, isi dalam bahasa Indonesia. Setiap kriteria harus bisa diuji.

### 4.2 `design.md`
```markdown
# Design Document — SPEC-xxx <Judul>
## Overview                    — ringkasan solusi dan requirement yang dipenuhi
## Architecture                — diagram, alur, posisi dalam domain/context/module map
## Components and Interfaces   — komponen, kontrak API (method, path, request, response, error, izin),
                                 fungsi antarkonteks, event
## Data Models                 — agregat, tabel, kolom, indeks, migrasi kompatibel mundur
## Correctness Properties      — "Untuk setiap ..., ... selalu benar" (diuji dengan proptest), merujuk requirement
## Error Handling              — kode error, perilaku saat gagal, isolasi kegagalan (ADR-014)
## Testing Strategy            — TC-xxx per tingkat uji, requirement yang dipenuhi
## Keputusan terbuka           — harus kosong sebelum Disetujui
```

### 4.3 `tasks.md`
```markdown
# Implementation Plan — SPEC-xxx <Judul>
## Wave 1 — <nama>
- [ ] 1. <tugas induk>
  - [ ] 1.1 <sub-tugas yang bisa diverifikasi>
    - _Requirements: 1.1, 1.2_
  - [ ]* 1.2 <sub-tugas opsional>
- [ ] 2. <tugas induk lain dalam gelombang yang sama, boleh paralel>
## Wave 2 — <nama>
...
```
- `- [ ]` belum, `- [x]` selesai; `*` = opsional, tidak menahan penyelesaian induk.
- Tugas induk selesai hanya jika semua sub-tugas wajibnya selesai.
- Tugas dalam satu gelombang tidak saling bergantung; gelombang dikerjakan berurutan.

## 5. Indeks spec

### M1 — Fondasi
| ID | Judul | Modul | Rujukan | Bergantung pada | Status |
|----|-------|-------|---------|-----------------|--------|
| [SPEC-001](SPEC-001-workspace-ci/) | Workspace, CI, dan gerbang kualitas | repo, `.github/workflows` | Q-21–Q-23, `engineering-standards` 8, TC-032–TC-035 | — | **Selesai** (7.2 dan 8.4 ditunda sampai upgrade GitHub Pro) |
| [SPEC-002](SPEC-002-shared-kernel/) | Shared kernel: Rupiah, ID bertipe, Clock, Address, error | `shared-kernel` | BR-004, ADR-010, TC-036–TC-044 | SPEC-001 | **Selesai** (menunggu merge) |
| [SPEC-003](SPEC-003-supervisor/) | Supervisor dan isolasi kegagalan | `supervisor`, `app-worker` | ADR-014, QS-8, TC-030, TC-045–TC-054 | SPEC-001, SPEC-002 | **Selesai** (menunggu merge) |
| [SPEC-004](SPEC-004-outbox/) | Transactional outbox dan amplop event | `outbox`, `app-worker` | ADR-009, `context-map` 4, QS-3, TC-030, TC-055–TC-067 | SPEC-002, SPEC-003 | **Selesai** (menunggu merge) |
| [SPEC-005](SPEC-005-api-foundation/) | Fondasi API: middleware, format error, OpenAPI, health | `app-api` | ADR-012, ADR-013, `sad` 8.3, 8.10, Q-11, TC-029, TC-068–TC-077 | SPEC-002, SPEC-003, SPEC-004 | **Selesai** (menunggu merge) |
| [SPEC-006](SPEC-006-admin-access/) | Akses admin: login, 2FA, peran, izin | `domain-admin-access`, `app-api`, `app-cli` | FR-035, FR-038, US-26, RISK-001, RISK-004, RISK-005, TC-013, TC-014, TC-016, TC-078–TC-093, ADR-015 | SPEC-002, SPEC-004, SPEC-005 | **Selesai** (menunggu merge) |
| [SPEC-007](SPEC-007-frontend-foundation/) | Fondasi frontend: Next.js, token desain, komponen dasar, klien API, `proxy.ts`, alur masuk admin, gate-e2e | `frontend` | `ui-ux-design` 2–3, 6–10, ADR-012, ADR-013, FR-034 (mekanisme tema), FR-035 (UI masuk), Q-13, TC-014 (UI), TC-094–TC-111 | SPEC-005, SPEC-006 | **Selesai** (menunggu merge) |

### M2 — Katalog
| ID | Judul | Modul | Rujukan | Bergantung pada | Status |
|----|-------|-------|---------|-----------------|--------|
| [SPEC-010](SPEC-010-categories/) | Kategori: hierarki dua tingkat, slug, urutan, API admin dan publik | `domain-catalog`, `app-api` | FR-001, FR-030, US-01, US-20, TC-112–TC-125 | SPEC-002, SPEC-004, SPEC-005, SPEC-006 | **Selesai** (menunggu merge) |
| [SPEC-011](SPEC-011-products/) | Produk, varian, dan gambar | `domain-catalog`, `file-store`, `app-api`, `app-worker` | FR-003, FR-004, FR-030, US-02, US-20, RISK-006, Q-08, Q-12, TC-007 (sisi API), TC-126–TC-145; TC-002 dan TC-011 (E2E) di SPEC-013/014 | SPEC-010 | **Selesai** (menunggu merge PR 38–41 dan wave 5). Catatan dari SPEC-010: `catalog_products.category_id ... ON DELETE RESTRICT` dan uji hapus kategori yang punya produk (TC-118) sudah masuk spec |
| [SPEC-012](SPEC-012-inventory/) | Inventori: stok dan reservasi | `domain-inventory`, `app-api` | FR-031, BR-003, US-21, US-02 (stok varian), TR-01, QS-2, TC-008 (sisi inventori), TC-009, TC-146–TC-161 | SPEC-011 | **Selesai** (menunggu merge). Mengganti titik panggil `init_stock` SPEC-011 dengan antarmuka `VariantLifecycle` dan menambah penjaga hapus varian. Catatan: SPEC-013 memakai `in_stock` (kartu) dan `available` (varian) dari API publik, `revalidate` 60 detik; SPEC-014 membuat layar stok, penyesuaian massal, saran nonaktifkan; SPEC-020/022 memakai `available` dan `reserve(order_id, items)`; SPEC-023 memanggil `release_reservation`; SPEC-024/026 memanggil `commit_reservation` dan `restock`; `app-worker` belum merakit `Inventory` (ditambahkan SPEC-023 bersama job pertama yang memakainya) |
| [SPEC-013](SPEC-013-storefront/) | Etalase toko: beranda, kategori, pencarian, filter, detail produk | `features/catalog`, `domain-catalog`, `app-api`, `app-worker` | FR-001–FR-004, US-01, US-02, Q-02–Q-06, Q-13, Q-14, TC-001, TC-002, TC-023 (sebagian), TC-162–TC-182 | SPEC-004, SPEC-007, SPEC-010, SPEC-011, SPEC-012 | **Selesai** (PR 48, 49, dan wave 5). Mengaktifkan `gate-lighthouse-bundle` dan `gate-k6`, keduanya bagian `ci-ok`. Ukur: JS awal ± 166 KB gzip, Lighthouse 96–100, p95 API ± 7 ms pada 10.000 produk |
| SPEC-014 | Admin: kelola produk dan kategori | `features/admin/products` | FR-030, FR-031, US-20, Q-12 | SPEC-007, SPEC-011, SPEC-012 | Belum ditulis. Catatan dari SPEC-011: aksi massal (`POST /admin/products/bulk`) dan saran nonaktifkan dipindah ke sini; `GET /search` ke SPEC-013 Catatan dari SPEC-013: setelah admin mengubah produk, kategori, atau stok, outbox sudah menyegarkan cache toko lewat `Cache_Refresher`; tidak perlu memanggil revalidasi dari admin. |

### M3 — Pesanan dan pembayaran
| ID | Judul | Modul | Rujukan | Bergantung pada | Status |
|----|-------|-------|---------|-----------------|--------|
| SPEC-020 | Keranjang | `domain-cart`, `features/cart` | FR-005, US-03 | SPEC-011 | Belum ditulis Catatan dari SPEC-013: tombol beli dipasang lewat slot `actions` pada `ProductView` dan konteks `Selected_Variant` (`lib/store/selected-variant.tsx`); `STORE_NAV` menandai `/keranjang` `available: false` sampai halaman ada. |
| SPEC-021 | Tarif ongkir per wilayah dan pengiriman | `domain-shipping` | FR-024, FR-025, FR-027, BR-008, US-30, TC-010, TC-027 | SPEC-005 | Belum ditulis |
| SPEC-022 | Checkout dan pembuatan pesanan | `domain-sales`, `features/checkout` | FR-006, BR-004, US-03, `ui-ux-design` 4.1, TC-003 | SPEC-012, SPEC-020, SPEC-021, SPEC-024 | Belum ditulis Catatan dari SPEC-013: `available` per varian pada API publik hanyalah petunjuk; keputusan akhir stok ada pada `reserve` saat checkout. |
| SPEC-023 | Siklus status pesanan dan job otomatis | `domain-sales`, `app-worker` | FR-026, FR-028, FR-032, BR-002, BR-009, TC-026, TC-028 | SPEC-003, SPEC-022 | Belum ditulis Catatan dari SPEC-013: `Cache_Refresher` di `app-worker` sudah merakit konsumen outbox pertama; event stok tambahan dari job ini ikut menyegarkan cache toko. |
| SPEC-024 | Pembayaran manual dan antarmuka plugin | `domain-payment`, `payment-manual` | FR-020–FR-023, BR-005, ADR-005, TC-006, TC-008 | SPEC-004, SPEC-005 | Belum ditulis. Catatan dari SPEC-011: pakai crate `file-store` (ADR-017) untuk bukti pembayaran, dengan awalan kunci sendiri |
| SPEC-025 | Halaman pesanan dan pembayaran pembeli | `features/order`, `features/payment` | FR-020, FR-021, US-04, US-05, `ui-ux-design` 4.2 | SPEC-022, SPEC-024 | Belum ditulis |
| SPEC-026 | Admin: pemrosesan pesanan | `features/admin/orders` | FR-022, FR-025, FR-027, FR-032, US-23, `ui-ux-design` 4.3 | SPEC-023, SPEC-024 | Belum ditulis |

### M4 — Akun, email, dan administrasi
| ID | Judul | Modul | Rujukan | Bergantung pada | Status |
|----|-------|-------|---------|-----------------|--------|
| SPEC-030 | Akun pelanggan: daftar, masuk, reset, riwayat, alamat | `domain-customer`, `features/account` | FR-007, FR-008, US-06, TC-004, TC-015 | SPEC-005 | Belum ditulis Catatan dari SPEC-013: `STORE_NAV` menandai `/akun` `available: false` sampai halaman akun ada. |
| SPEC-031 | Privasi data pribadi: persetujuan, ekspor, hapus | `domain-customer` | FR-043, FR-044, US-08, RISK-015, TC-018 | SPEC-030 | Belum ditulis |
| SPEC-032 | Kupon diskon | `domain-promotion` | FR-009, FR-036, US-07, US-29, TC-005 | SPEC-022 | Belum ditulis |
| SPEC-033 | Pengaturan toko, tema, rekening | `domain-store`, `features/admin/settings` | FR-034, US-25 | SPEC-006, SPEC-007 | Belum ditulis Catatan dari SPEC-013: nama toko, deskripsi, dan tema masih konstanta (`messages.store.name`); tambahkan konsumen `PengaturanDiubah` pada `Cache_Refresher` dan baca pengaturan di layout toko. |
| SPEC-034 | Email transaksi dan SMTP | `notification`, `domain-store` | FR-040–FR-042, US-22, US-28, TC-017 | SPEC-004, SPEC-033 | Belum ditulis |
| SPEC-035 | Log audit | `domain-audit` | FR-039, RISK-016 | SPEC-004, SPEC-006 | Belum ditulis |
| SPEC-036 | Laporan penjualan dan dasbor | `reporting`, `features/admin/reports` | FR-033, US-27, TC-012 | SPEC-023 | Belum ditulis |
| SPEC-037 | Admin: pelanggan, pengguna, dan pencarian Ctrl+K | `features/admin/*` | FR-035, FR-037, `ui-ux-design` 4.5 | SPEC-006, SPEC-030 | Belum ditulis |
| SPEC-038 | Persiapan awal toko (onboarding) | `features/admin/onboarding` | `prd` 6.2 | SPEC-033, SPEC-034 | Belum ditulis |

### M5 — Operasional
| ID | Judul | Modul | Rujukan | Bergantung pada | Status |
|----|-------|-------|---------|-----------------|--------|
| SPEC-040 | Skrip pemasangan dan `app-cli` | `deploy/install.sh`, `app-cli` | FR-050, US-40, Q-24, TC-019, TC-031 (dari SPEC-003); Caddyfile wajib memblokir `/api/v1/ready` dan `/internal/*` (dari SPEC-005); Caddy meneruskan `/api/v1/*` ke API dan sisanya ke Next.js, serta memasang CSP statis untuk halaman toko (dari SPEC-007) | M1–M4 | Belum ditulis. Catatan dari SPEC-011: folder `FILE_STORE_ROOT` (izin `0640`, pemilik pengguna layanan), Caddy untuk media (`/api/v1/media/*`), dan backup folder ini (SPEC-042) Catatan dari SPEC-013: Caddy wajib memblokir `/internal/*` dari luar (rute `/internal/revalidate` hanya untuk loopback); worker dan Next.js berbagi `REVALIDATE_SECRET`, worker memakai `WEB_INTERNAL_URL`; `/_next/image` dan `/api/v1/media/*` melewati Next.js. |
| SPEC-041 | Pembaruan versi tanpa henti | `deploy/update.sh` | FR-051, US-41, Q-25, ADR-011, TC-020 | SPEC-040 | Belum ditulis |
| SPEC-042 | Backup dan pemulihan | `deploy/backup.sh`, `restore.sh` | FR-052, US-42, Q-17, TC-021 | SPEC-040; **keputusan lokasi backup** | Belum ditulis |
| SPEC-043 | Pengerasan server dan pemantauan | `deploy/harden.sh`, `monitoring/` | RISK-008, RISK-013, Q-15, Q-16, ADR-014 lapis 3 | SPEC-040 | Belum ditulis |

### Rilis 1.x
| ID | Judul | Modul | Rujukan | Bergantung pada | Status |
|----|-------|-------|---------|-----------------|--------|
| SPEC-050 | Ulasan produk | `domain-review` | FR-010, US-09 | SPEC-030 | Ditunda |

## 6. Cakupan FR

Setiap FR di `../../02-srs.md` harus punya minimal satu spec.

| FR | Spec |
|----|------|
| FR-001–FR-004 | SPEC-010, SPEC-011, SPEC-013 |
| FR-005 | SPEC-020 |
| FR-006 | SPEC-022 |
| FR-007, FR-008 | SPEC-030 |
| FR-009 | SPEC-032 |
| FR-010 | SPEC-050 |
| FR-020–FR-023 | SPEC-024, SPEC-025 |
| FR-024, FR-025, FR-027 | SPEC-021, SPEC-026 |
| FR-026, FR-028 | SPEC-023 |
| FR-030 | SPEC-010, SPEC-011, SPEC-014 |
| FR-031 | SPEC-012 |
| FR-032 | SPEC-023, SPEC-026 |
| FR-033 | SPEC-036 |
| FR-034 | SPEC-033 |
| FR-035, FR-038 | SPEC-006, SPEC-037 |
| FR-036 | SPEC-032 |
| FR-037 | SPEC-037 |
| FR-039 | SPEC-035 |
| FR-040–FR-042 | SPEC-034 |
| FR-043, FR-044 | SPEC-031 |
| FR-050 | SPEC-040 |
| FR-051 | SPEC-041 |
| FR-052 | SPEC-042 |

Ringkasan: **33 spec** (32 untuk v1.0, 1 ditunda ke 1.x). Semua FR tercakup.

## 7. Urutan penulisan yang disarankan

SPEC-001 → 002 → 003 → 005 → 004 → 006 → 007 (M1 selesai), lalu ikuti urutan nomor per tahap. Spec boleh ditulis satu tahap lebih awal dari implementasinya, agar AI agent tidak menunggu.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | SPEC-001 ditulis, status Ditinjau | Neppo, Claude |
| 0.3 | 2026-12-20 | Ganti ke gaya Kiro: folder per spec dengan requirements.md, design.md, tasks.md; SPEC-001 dipecah | Neppo, Claude |
| 0.4 | 2026-12-20 | SPEC-001 Disetujui | Neppo |
| 0.5 | 2026-12-20 | SPEC-001 Dikerjakan: implementasi di PR; verifikasi Wave 4 menunggu CI di GitHub | Claude |
| 0.6 | 2026-12-20 | SPEC-001 Selesai; task 7.2 dan 8.4 ditunda sampai upgrade GitHub Pro (keputusan Neppo) | Claude |
| 0.7 | 2026-12-20 | SPEC-002 ditulis (Ditinjau), lalu Disetujui | Neppo, Claude |
| 0.8 | 2026-12-20 | SPEC-002 diimplementasikan, status Selesai | Neppo, Claude |
| 0.9 | 2026-12-20 | SPEC-003 ditulis, status Ditinjau (usulan: TC-029 ke SPEC-005, TC-031 ke SPEC-040) | Neppo, Claude |
| 0.10 | 2026-12-20 | SPEC-003 Disetujui; TC-029 ke SPEC-005, TC-031 ke SPEC-040 | Neppo |
| 0.11 | 2026-12-20 | SPEC-003 diimplementasikan, status Selesai (menunggu merge) | Claude |
| 0.11 | 2026-12-20 | SPEC-004 ditulis, status Ditinjau | Neppo, Claude |
| 0.12 | 2026-12-20 | SPEC-004 Disetujui; ADR-009 diterima | Neppo |
| 0.13 | 2026-12-20 | SPEC-004 diimplementasikan, status Selesai (menunggu merge) | Claude |
| 0.14 | 2026-12-20 | SPEC-005 ditulis, status Ditinjau | Neppo, Claude |
| 0.15 | 2026-12-20 | SPEC-005 Disetujui; ADR-012 dan ADR-013 diterima | Neppo |
| 0.16 | 2026-12-20 | SPEC-005 diimplementasikan, status Selesai (menunggu merge) | Claude |
| 0.17 | 2026-12-20 | SPEC-006 ditulis, status Ditinjau | Neppo, Claude |
| 0.18 | 2026-12-20 | SPEC-006 Disetujui; ADR-015 (`secret-box`) diterima | Neppo |
| 0.19 | 2026-12-21 | SPEC-006 diimplementasikan, status Selesai (menunggu merge) | Claude |
| 0.20 | 2026-12-21 | SPEC-007 ditulis, status Ditinjau | Neppo, Claude |
| 0.21 | 2026-12-21 | SPEC-007 Disetujui | Neppo |
| 0.22 | 2026-12-21 | SPEC-010 ditulis, status Ditinjau | Neppo, Claude |
| 0.23 | 2026-12-21 | SPEC-010 Disetujui | Neppo |
| 0.24 | 2026-12-21 | SPEC-010 diimplementasikan, status Selesai (menunggu merge) | Claude |
| 0.25 | 2026-12-21 | SPEC-011 ditulis, status Ditinjau | Neppo, Claude |
| 0.26 | 2026-12-21 | SPEC-011 Disetujui | Neppo |
| 0.27 | 2026-12-21 | SPEC-011 diimplementasikan (wave 1–5), menunggu merge; catatan untuk SPEC-012/013/014/024/040 | Claude |
| 0.28 | 2026-12-22 | SPEC-012 ditulis, status Ditinjau | Neppo, Claude |
| 0.29 | 2026-12-22 | SPEC-012 Disetujui (6 keputusan terbuka sesuai usulan) | Neppo |
| 0.30 | 2026-12-22 | SPEC-012 diimplementasikan (wave 1–5), menunggu merge; catatan untuk SPEC-013/014/020/022/023/024/026 | Claude |
| 0.31 | 2026-12-25 | SPEC-013 ditulis, status Ditinjau | Neppo, Claude |
| 0.32 | 2026-12-25 | SPEC-013 Disetujui (8 keputusan terbuka sesuai usulan) | Neppo |
| 0.33 | 2026-12-25 | SPEC-013 diimplementasikan (wave 1–5), status Selesai; catatan untuk SPEC-014/020/022/023/030/033/040 | Claude |
