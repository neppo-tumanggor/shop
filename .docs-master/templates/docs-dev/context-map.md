# Context Map — <Nama produk>

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | YYYY-MM-DD | | Draf |

> Petunjuk: teks dalam _miring_ atau `<...>` adalah panduan pengisian. Hapus setelah diisi. Dokumen ini adalah dokumen kerja pengembangan dan **merujuk** dokumen ISO di `../` (01 sampai 07) dengan ID-nya, bukan menyalin isinya.

> Rincian dari `domain-map.md` bagian 3: siapa bergantung pada siapa, pola hubungannya, kontrak yang dipertukarkan, dan aturan dependensi kode.

## 1. Gambaran peta
```
<diagram; tandai U (upstream) dan D (downstream)>
```
Singkatan pola: **CS** Customer–Supplier, **ACL** Anticorruption Layer, **OHS** Open Host Service, **PL** Published Language, **CF** Conformist, **SK** Shared Kernel, **P** Partnership, **SW** Separate Ways.

## 2. Daftar hubungan
| # | Hulu (U) | Hilir (D) | Pola | Sinkron/asinkron | Dalam transaksi yang sama? |
|---|----------|-----------|------|------------------|---------------------------|
| R1 | | | | | |

## 3. Kontrak per hubungan
### R1 <Hulu> → <Hilir>
```
<tanda tangan fungsi / endpoint / skema>
```
_Aturan: idempotensi, error, data yang disalin (snapshot)._

## 4. Katalog event (published language)
_Amplop event bersama, lalu tabel event._
| Event | Versi | Isi payload | Produsen | Konsumen |
|-------|-------|-------------|----------|----------|
_Aturan versi event dan data pribadi dalam payload._

## 5. Arah dependensi kode
### 5.1 Graf yang diizinkan
### 5.2 Larangan
### 5.3 Penegakan otomatis
_Uji arsitektur di CI; pelanggaran hanya lewat ADR._

## 6. Sistem luar
| Sistem luar | Konteks | Pola | Catatan |
|-------------|---------|------|---------|

## 7. Evolusi

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | YYYY-MM-DD | Dibuat | |
