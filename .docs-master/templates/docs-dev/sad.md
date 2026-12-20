# Software Architecture Document (SAD) — <Nama produk>

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | YYYY-MM-DD | | Draf |

> Petunjuk: teks dalam _miring_ atau `<...>` adalah panduan pengisian. Hapus setelah diisi. Dokumen ini adalah dokumen kerja pengembangan dan **merujuk** dokumen ISO di `../` (01 sampai 07) dengan ID-nya, bukan menyalin isinya.

> Struktur: **arc42** dengan diagram gaya **C4**. Pembagian: `../04-arsitektur.md` = deskripsi arsitektur resmi (ISO 42010) dan tempat keputusan (ADR); SAD = panduan teknis developer; `domain-map.md`, `context-map.md`, `module-map.md` dirujuk, tidak disalin.

## 1. Pendahuluan dan tujuan
### 1.1 Gambaran kebutuhan
### 1.2 Tujuan kualitas utama
| Prioritas | Tujuan | Target utama (Q-xx) |
|-----------|--------|---------------------|
### 1.3 Pemangku kepentingan
_Rujuk `../04-arsitektur.md` bagian 1._

## 2. Batasan
| Jenis | Batasan | Sumber |
|-------|---------|--------|

## 3. Konteks dan ruang lingkup (C4 level 1)

## 4. Strategi solusi
| Tujuan / masalah | Pendekatan |
|------------------|------------|

## 5. Tampilan blok bangunan
### 5.1 Level 2: kontainer (C4)
| Kontainer | Teknologi | Tanggung jawab | Port |
|-----------|-----------|----------------|------|
### 5.2 Level 3: komponen
_Rujuk `module-map.md`._

## 6. Tampilan saat berjalan (runtime view)
### 6.1 <Skenario>

## 7. Tampilan deployment
### 7.1 Lingkungan dan topologi
### 7.2 Anggaran sumber daya

## 8. Konsep lintas modul
_Mis. model domain dan uang, transaksi dan konkurensi, error, keamanan, validasi, logging dan pemantauan, konfigurasi, cache, migrasi, API, i18n, pengujian, isolasi kegagalan._

## 9. Keputusan arsitektur
| ID | Keputusan | Alasan | Status (Diusulkan/Diterima/Diganti) |
|----|-----------|--------|-------------------------------------|

## 10. Kebutuhan kualitas
### 10.1 Pohon kualitas
### 10.2 Skenario kualitas
| ID | Rangsangan | Respons yang diharapkan | Ukuran |
|----|------------|-------------------------|--------|

## 11. Risiko teknis dan utang teknis
| ID | Risiko / utang | Dampak | Penanganan |
|----|----------------|--------|------------|

## 12. Glosarium

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | YYYY-MM-DD | Dibuat | |
