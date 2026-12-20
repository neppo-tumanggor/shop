# Engineering Standards — <Nama produk>

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | YYYY-MM-DD | | Draf |

> Petunjuk: teks dalam _miring_ atau `<...>` adalah panduan pengisian. Hapus setelah diisi. Dokumen ini adalah dokumen kerja pengembangan dan **merujuk** dokumen ISO di `../` (01 sampai 07) dengan ID-nya, bukan menyalin isinya.

> Standar wajib untuk semua kode, baik ditulis manusia maupun AI agent. Setiap aturan sebisa mungkin **ditegakkan otomatis**. **WAJIB** = memblokir merge; **SEBAIKNYA** = diikuti kecuali ada alasan tertulis di PR.

## 1. Prinsip

## 1a. Versi teknologi acuan (per <tanggal>)
_Periksa versi stabil terbaru di sumber resmi saat mengisi; tinjau ulang tiap 3 bulan._
| Teknologi | Versi acuan | Catatan penting |
|-----------|-------------|-----------------|
_Aturan pembaruan dependensi dan masa tunggu paket baru (rantai pasok)._

## 2. Bahasa backend: <bahasa>
### 2.1 Versi dan alat (format, lint, audit)
### 2.2 Penamaan
### 2.3 Struktur dan desain
### 2.4 Error
### 2.5 Basis data
### 2.6 Logging
### 2.7 Dokumentasi kode

## 3. Bahasa frontend: <bahasa/framework>
### 3.1 Versi dan alat
### 3.2 Penamaan dan struktur
### 3.3 Data dan state
### 3.4 UI, aksesibilitas, kinerja

## 4. API

## 5. Pengujian
| Aturan | Tingkat |
|--------|---------|

## 6. Keamanan

## 7. Git dan alur kerja
### 7.1 Branch
### 7.2 Commit (Conventional Commits)
### 7.3 Pull request
### 7.4 Versi dan rilis

## 8. Gerbang CI
| Gerbang | Alat | Batas | Rujukan (Q-xx) |
|---------|------|-------|----------------|

## 9. Dokumentasi

## 10. Aturan kerja AI agent
| Aturan | Tingkat |
|--------|---------|
| Setiap tugas dimulai dari spec berstatus **Disetujui** (`specs/specification-index.md`); PR menyebut `SPEC-xxx` | **WAJIB** |
| Bila implementasi menuntut perubahan rancangan, spec diperbarui lebih dulu | **WAJIB** |
| Tidak menonaktifkan lint, uji, atau gerbang CI untuk "membuat hijau" | **WAJIB** |
| Tidak pernah diberi atau menulis rahasia | **WAJIB** |
| Tidak merge sendiri | **WAJIB** |

## 11. Daftar periksa tinjauan kode
- [ ]

## 12. Definition of Done
1. Kriteria penerimaan di spec dan FR/US terbukti oleh uji; semua tugas wajib di `tasks.md` tercentang.
2. Semua gerbang CI hijau.
3. Daftar periksa tinjauan lulus dan PR disetujui.
4. Dokumen terkait diperbarui.

## 13. Pengecualian

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | YYYY-MM-DD | Dibuat | |
