# .docs

Folder ini berisi dokumen proyek toko online, misalnya:

- Rencana dan spesifikasi fitur
- Catatan keputusan teknis dan arsitektur
- Catatan rapat dan riset
- Panduan pengembangan atau operasional

Simpan dokumen dalam format Markdown (`.md`) bila memungkinkan, dan beri nama file yang jelas, misalnya `spesifikasi-checkout.md`.

## Daftar dokumen proyek

| No | Dokumen | Standar acuan |
|----|---------|---------------|
| 00 | `00-matriks-kesesuaian-iso.md` | Peta isi standar ke dokumen |
| 01 | `01-visi-bisnis.md` | ISO/IEC/IEEE 29148 |
| 02 | `02-srs.md` | ISO/IEC/IEEE 29148 |
| 03 | `03-target-kualitas.md` | ISO/IEC 25010 |
| 04 | `04-arsitektur.md` | ISO/IEC/IEEE 42010 |
| 05 | `05-rencana-uji.md` | ISO/IEC/IEEE 29119 |
| 06 | `06-risiko-keamanan.md` | ISO/IEC 27001 / 27005 |
| 07 | `07-rencana-proyek-rilis.md` | ISO/IEC/IEEE 12207 |

Templat kosong ada di `../.docs-master/templates/`.

## Dokumen pengembangan (`docs-dev/`)

Dokumen kerja untuk pengembangan sehari-hari, merujuk ke dokumen ISO di atas.

| Dokumen | Isi |
|---------|-----|
| `docs-dev/prd.md` | Product Requirements Document: persona, user story, alur utama, ruang lingkup v1.0, ukuran keberhasilan |
| `docs-dev/ui-ux-design.md` | Desain UI/UX: prinsip, breakpoint responsif, design tokens, fastpath, inventaris halaman, komponen, aksesibilitas |
| `docs-dev/domain-map.md` | Domain map (DDD): subdomain, bounded context, peta konteks, agregat dan invarian, event domain, siklus status pesanan, bahasa bersama, struktur kode |
| `docs-dev/context-map.md` | Context map: pola hubungan antarkonteks, kontrak per hubungan, katalog event, arah dependensi crate |
| `docs-dev/module-map.md` | Module map: struktur repositori, crate Rust dan rute API, pekerjaan latar, struktur Next.js, skrip deploy, urutan pembangunan, matriks FR ke modul |
| `docs-dev/sad.md` | Software Architecture Document (arc42 + C4): strategi, kontainer, alur saat berjalan, deployment, konsep lintas modul, skenario kualitas, utang teknis |
| `docs-dev/engineering-standards.md` | Engineering Standards: standar Rust dan Next.js, API, pengujian, keamanan, git/commit/PR, gerbang CI, aturan AI agent, daftar periksa tinjauan, Definition of Done |
| `docs-dev/specs/specification-index.md` | Specification index: alur spec-driven, status, konvensi, struktur isi spec, daftar 33 spec per tahap, cakupan FR |
