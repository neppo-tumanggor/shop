# Domain Map — <Nama produk>

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | YYYY-MM-DD | | Draf |

> Petunjuk: teks dalam _miring_ atau `<...>` adalah panduan pengisian. Hapus setelah diisi. Dokumen ini adalah dokumen kerja pengembangan dan **merujuk** dokumen ISO di `../` (01 sampai 07) dengan ID-nya, bukan menyalin isinya.

> Pendekatan: Domain-Driven Design (DDD). Rujukan: `prd.md`, `../01-visi-bisnis.md` (BR), `../02-srs.md` (FR), `../04-arsitektur.md`.

## 1. Subdomain
| Subdomain | Jenis (Inti/Pendukung/Generik) | Alasan |
|-----------|--------------------------------|--------|

## 2. Bounded context
| Konteks | Tanggung jawab | Agregat utama | FR terkait |
|---------|----------------|---------------|------------|

## 3. Peta konteks (ringkas)
> Versi rinci di `context-map.md`.
```
<diagram hubungan antarkonteks>
```

## 4. Agregat dan invarian
| Agregat | Isi | Invarian (aturan yang selalu benar) |
|---------|-----|-------------------------------------|

## 5. Event domain
| Event | Dipicu oleh | Didengar oleh | Akibat |
|-------|-------------|---------------|--------|

## 6. Siklus status utama
```
<diagram transisi status>
```

## 7. Bahasa bersama (ubiquitous language)
| Istilah | Arti | Nama di kode |
|---------|------|--------------|

## 8. Pemetaan ke kode
> Daftar final di `module-map.md`.

## 9. Keputusan terbuka

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | YYYY-MM-DD | Dibuat | |
