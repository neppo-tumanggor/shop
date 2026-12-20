# .docs-master

Panduan dan templat dokumen proyek yang bisa dipakai ulang di proyek mana pun. Isinya mengacu pada standar ISO/IEC/IEEE yang umum dipakai dalam rekayasa perangkat lunak.

## Cara memakai

1. Salin folder `.docs-master` ke root proyek baru (atau simpan satu salinan induk dan salin dari sana).
2. Buat folder `.docs` di root proyek.
3. Salin templat yang dibutuhkan dari `templates/` ke `.docs`, lalu isi sesuai proyek.
4. Salin `templates/docs-dev/` ke `.docs/docs-dev/` untuk dokumen kerja pengembangan dan spec.
5. Jangan mengisi `.docs-master` dengan data proyek tertentu. Folder ini hanya berisi panduan dan templat kosong.

## Daftar dokumen

| No | Templat | Standar acuan | Tujuan |
|----|---------|---------------|--------|
| 00 | `00-matriks-kesesuaian-iso.md` | Semua di bawah | Peta isi wajib tiap standar ke bagian dokumen, dan celah yang masih terbuka |
| 01 | `01-visi-bisnis.md` | ISO/IEC/IEEE 29148:2018 (BRS/StRS) | Masalah, model bisnis, aturan bisnis, mode dan skenario operasional |
| 02 | `02-srs.md` | ISO/IEC/IEEE 29148:2018 (SRS) | Kebutuhan fungsional dan non-fungsional, data, keterlacakan, verifikasi |
| 03 | `03-target-kualitas.md` | ISO/IEC 25010:2023, 25019:2023, 25023 | Target terukur untuk semua karakteristik dan sub-karakteristik kualitas |
| 04 | `04-arsitektur.md` | ISO/IEC/IEEE 42010:2022 | Kepentingan, sudut pandang, tampilan, keputusan dan alasan arsitektur |
| 05 | `05-rencana-uji.md` | ISO/IEC/IEEE 29119-2 dan 29119-3 | Risiko uji, strategi, teknik, kriteria, peran, jadwal, kasus uji |
| 06 | `06-risiko-keamanan.md` | ISO/IEC 27001:2022, 27005 | Konteks, kebijakan, register dan penanganan risiko, SoA 93 kontrol |
| 07 | `07-rencana-proyek-rilis.md` | ISO/IEC/IEEE 12207:2017, 16326:2019 | Pemetaan proses, tahapan, konfigurasi, rilis, QA, risiko proyek, penutupan |

## Dokumen pengembangan (`templates/docs-dev/`)

Dokumen kerja untuk developer dan AI agent. Dokumen ini **merujuk** dokumen ISO 01–07 dengan ID-nya, tidak menyalin isinya. Jika ada perbedaan, dokumen ISO yang berlaku.

| Templat | Acuan | Tujuan |
|---------|-------|--------|
| `prd.md` | Praktik PRD | Masalah, persona, user story (US), alur, ruang lingkup, ukuran keberhasilan |
| `ui-ux-design.md` | WCAG 2.2 | Prinsip, breakpoint responsif, design tokens, fastpath, halaman, komponen, aksesibilitas |
| `domain-map.md` | DDD | Subdomain, bounded context, agregat dan invarian, event domain, bahasa bersama |
| `context-map.md` | DDD (pola CS/ACL/OHS/PL/CF/SK) | Hubungan antarkonteks, kontrak, katalog event, aturan dependensi kode |
| `module-map.md` | — | Struktur repositori, modul, rute API, job, halaman frontend, matriks FR → modul |
| `sad.md` | arc42 + C4 | Dokumen arsitektur teknis untuk developer, konsep lintas modul, skenario kualitas |
| `engineering-standards.md` | — | Versi teknologi acuan, aturan kode, uji, keamanan, Git, gerbang CI, aturan AI agent, Definition of Done |
| `specs/specification-index.md` | Gaya Kiro | Alur spec-driven, status, konvensi, indeks semua spec, cakupan FR |
| `specs/_template-SPEC-xxx-slug/` | Gaya Kiro + EARS | Templat satu spec: `requirements.md`, `design.md`, `tasks.md` |

### Spec-driven development (gaya Kiro)

1. Daftarkan spec di `specs/specification-index.md`.
2. Salin `specs/_template-SPEC-xxx-slug/` menjadi `specs/SPEC-<nomor>-<slug>/`.
3. Isi berurutan: `requirements.md` (user story + kriteria EARS) → `design.md` → `tasks.md`.
4. Tinjau dan setujui; baru setelah status **Disetujui** implementasi boleh dimulai.
5. Centang tugas di `tasks.md` saat selesai; PR menyebut `SPEC-xxx`.

## Urutan pengisian yang disarankan

01 → 02 → 03 → 04 → 06 → 05 → 07 → 00. Isi 00 paling akhir untuk memeriksa kelengkapan.

Lalu docs-dev: prd → ui-ux-design → domain-map → context-map → module-map → sad → engineering-standards → specs (index, lalu satu spec per fitur).

## Sistem ID

| Awalan | Arti | Dokumen |
|--------|------|---------|
| BG, SR, BR, OS | Tujuan bisnis, kebutuhan pemangku kepentingan, aturan bisnis, skenario | 01 |
| FR, NFR | Kebutuhan fungsional dan non-fungsional | 02 |
| Q | Target kualitas | 03 |
| C, VP, ADR | Kepentingan, sudut pandang, keputusan arsitektur | 04 |
| TR, TP, TC | Risiko uji produk dan proyek, kasus uji | 05 |
| AST, RISK, SO | Aset, risiko keamanan, sasaran keamanan | 06 |
| PR | Risiko proyek | 07 |
| US, G | User story, tujuan produk | docs-dev/prd |
| R | Hubungan antarkonteks | docs-dev/context-map |
| QS, TD | Skenario kualitas, utang teknis | docs-dev/sad |
| SPEC | Spesifikasi fitur | docs-dev/specs |

Gunakan ID ini untuk saling merujuk antardokumen, sehingga keterlacakan dari kebutuhan ke desain dan uji terjaga.

## Aturan umum dokumen

- Format Markdown (`.md`), nama file huruf kecil dengan tanda hubung.
- Setiap dokumen memiliki blok informasi di atas: versi, tanggal, penulis, status (Draf / Ditinjau / Disetujui).
- Catat perubahan di bagian "Riwayat perubahan" di akhir dokumen.
- Setiap dokumen diakhiri bagian Persetujuan dan Riwayat perubahan.
- Bagian yang tidak berlaku jangan dihapus. Tulis "Tidak berlaku" beserta alasannya, karena auditor menilai alasan itu.
- Catatan: dokumen yang lengkap belum berarti bersertifikat. Hanya ISO/IEC 27001 yang dapat disertifikasi, dan itu membutuhkan SMKI yang berjalan, audit internal, tinjauan manajemen, serta audit lembaga sertifikasi.
