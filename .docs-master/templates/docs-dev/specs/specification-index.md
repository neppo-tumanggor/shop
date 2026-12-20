# Specification Index — <Nama produk>

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | YYYY-MM-DD | | Draf |

> Daftar induk semua spec untuk pengembangan **spec-driven** gaya Kiro. Fitur dikerjakan hanya setelah spec-nya **Disetujui**.

## 1. Alur spec-driven (gaya Kiro, Requirements-First)

```
specs/SPEC-xxx-<slug>/
├── requirements.md   1. APA — user story + kriteria penerimaan EARS
├── design.md         2. BAGAIMANA — arsitektur, komponen, antarmuka, data, correctness properties, error, strategi uji
└── tasks.md          3. LANGKAH — kotak centang per gelombang (wave), merujuk kriteria
```

1. Tulis `requirements.md` dari FR/US/BR.
2. Tulis `design.md` yang memenuhi setiap kriteria.
3. Tulis `tasks.md`: tugas kecil yang bisa diverifikasi, merujuk kriteria (`_Requirements: 2.1_`).
4. Tinjau dan setujui ketiganya; "Keputusan terbuka" di `design.md` harus kosong.
5. Implementasi per gelombang; centang tugas yang selesai; PR menyebut `SPEC-xxx` dan nomor tugas.
6. Perubahan: ubah `requirements.md` dulu → selaraskan `design.md` → selaraskan `tasks.md`.
7. Selesai: semua tugas wajib tercentang, kriteria terbukti, Definition of Done terpenuhi.

Salin folder `_template-SPEC-xxx-slug/` untuk memulai spec baru.

## 2. Status
| Status | Arti |
|--------|------|
| Belum ditulis | Ada di indeks, folder belum dibuat |
| Draf | Sedang ditulis |
| Ditinjau | Menunggu persetujuan |
| Disetujui | Siap diimplementasikan |
| Dikerjakan | Ada PR yang sedang berjalan |
| Selesai | Terimplementasi dan terverifikasi |
| Ditunda | Dipindah ke rilis berikutnya |
| Diganti | Digantikan spec lain |

## 3. Konvensi
- Nama folder: `SPEC-<nomor>-<slug>/`. Nomor dikelompokkan per tahap (mis. 001–009 tahap 1, 010–019 tahap 2, ...).
- Satu spec = satu kemampuan yang bisa dirilis dan diuji sendiri; lebih baik beberapa spec kecil.
- Ketiga dokumen sebuah spec berbagi status yang sama.
- Spec merujuk ID (BR, FR, Q, ADR, TC), tidak menyalin isi dokumen lain.
- Kasus uji baru diberi ID `TC-xxx` dan ditambahkan ke `../../05-rencana-uji.md`.

## 4. Indeks spec

### Tahap 1 — <nama>
| ID | Judul | Modul | Rujukan | Bergantung pada | Status |
|----|-------|-------|---------|-----------------|--------|
| SPEC-001 | | | | — | Belum ditulis |

## 5. Cakupan FR
_Setiap FR di `../../02-srs.md` harus punya minimal satu spec._
| FR | Spec |
|----|------|

## 6. Urutan penulisan yang disarankan

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | YYYY-MM-DD | Dibuat | |
