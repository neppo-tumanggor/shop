# Matriks Kesesuaian ISO

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | 2026-12-20 | Neppo | Draf |

Dokumen ini memetakan isi yang diminta tiap standar ke bagian dokumen di `.docs`. Tujuannya menunjukkan kelengkapan dan memudahkan audit.

**Penting:** dokumen yang lengkap belum berarti "bersertifikat ISO". Dari tujuh standar ini, hanya ISO/IEC 27001 yang bisa disertifikasi untuk organisasi, dan itu butuh SMKI yang berjalan, bukti pelaksanaan, audit internal, tinjauan manajemen, serta audit lembaga sertifikasi. Standar lainnya (29148, 25010, 42010, 29119, 12207) adalah acuan praktik terbaik. Kesesuaiannya diklaim sendiri atau dinilai oleh pihak ketiga, bukan disertifikasi.

## ISO/IEC/IEEE 29148:2018 — BRS/StRS (`01`)
| Isi yang diminta | Bagian |
|------------------|--------|
| Tujuan dan ruang lingkup bisnis | 1, 2, 6 |
| Model bisnis | 3 |
| Lingkungan informasi | 9 |
| Kebijakan dan aturan operasional | 10 |
| Batasan operasional | 11 |
| Mode operasional | 12 |
| Kualitas operasional | 13 |
| Struktur bisnis | 14 |
| Konsep dan skenario operasional | 15 |
| Pemangku kepentingan dan kebutuhannya | 5, 8 |
| Batasan proyek | 16 |

## ISO/IEC/IEEE 29148:2018 — SRS (`02`)
| Isi yang diminta | Bagian |
|------------------|--------|
| Tujuan, ruang lingkup, definisi, referensi | 1 |
| Perspektif dan fungsi produk | 2.1, 2.1a |
| Karakteristik pengguna | 2.2, 2.2a |
| Batasan, asumsi, ketergantungan | 2.4, 2.5 |
| Pembagian ke rilis | 2.6 |
| Atribut kebutuhan | 2.7 |
| Kebutuhan fungsional | 3 |
| Antarmuka | 4 |
| Kinerja, kemudahan interaksi, keandalan, keamanan, pemeliharaan, portabilitas | 5.1 sampai 5.6 |
| Kepatuhan standar | 5.7 |
| Kebutuhan data logis | 6 |
| Keterlacakan | 7 |
| Verifikasi | 8 |

## ISO/IEC 25010:2023 dan 25019:2023 (`03`)
| Isi yang diminta | Bagian |
|------------------|--------|
| 9 karakteristik kualitas produk dengan target terukur | 1 |
| Semua sub-karakteristik dinilai relevansinya | 1a |
| Kualitas penggunaan | 1b |
| Metode pengukuran (pola ISO 25023) | 1c |
| Prioritas dan pemantauan | 2, 3 |

## ISO/IEC/IEEE 42010:2022 (`04`)
| Isi yang diminta | Bagian |
|------------------|--------|
| Identifikasi dan gambaran deskripsi arsitektur | 0 |
| Pemangku kepentingan dan kepentingannya | 1, 1.1 |
| Spesifikasi sudut pandang | 1a |
| Tampilan dan model | 2, 3.1 sampai 3.5 |
| Aturan kesesuaian antar-tampilan | 3.6 |
| Keputusan dan alasan arsitektur | 5, 5a |
| Isu dan ketidakkonsistenan | 5b |

## ISO/IEC/IEEE 29119-3 — Rencana uji (`05`)
| Isi yang diminta | Bagian |
|------------------|--------|
| Konteks, item uji, ruang lingkup, asumsi, batasan, pemangku kepentingan | 1, 1.1, 2 |
| Komunikasi pengujian | 1.2 |
| Register risiko (produk dan proyek) | 2a |
| Strategi uji: tingkat, teknik desain, kriteria selesai, metrik, data, lingkungan, regresi, penghentian dan pelanjutan, penyimpangan | 3, 3.1 sampai 3.4, 4, 5, 5c |
| Peran, kegiatan, jadwal | 5a |
| Dokumen uji yang dihasilkan | 5b |
| Kasus uji, cacat, pelaporan | 6, 7, 8 |

## ISO/IEC 27001:2022 dan 27005 (`06`)
| Isi yang diminta | Bagian |
|------------------|--------|
| Konteks dan ruang lingkup SMKI (klausul 4) | 1, 1.1 |
| Kebijakan keamanan (5.2) | 1.2 |
| Metode, kriteria, dan penilaian risiko (6.1.2) | 2, 3, 4 |
| Rencana penanganan risiko (6.1.3) | 4a |
| Pernyataan Keberlakuan / SoA (6.1.3 d) | 8 |
| Sasaran keamanan (6.2) | 1.3 |
| Penanganan insiden (Annex A 5.24 sampai 5.28) | 6 |
| Tinjauan risiko (8.2, 8.3) | 7 |
| Belum ada (perlu saat SMKI berjalan) | Bukti kompetensi (7.2), pemantauan dan pengukuran (9.1), audit internal (9.2), tinjauan manajemen (9.3), perbaikan berkelanjutan (10) |

## ISO/IEC/IEEE 12207:2017 dan 16326:2019 (`07`)
| Isi yang diminta | Bagian |
|------------------|--------|
| Ringkasan dan referensi | 1, 1.1 |
| Pemetaan proses siklus hidup | 1a |
| Model siklus hidup | 2 |
| Infrastruktur, metode, alat | 2a |
| Kriteria penerimaan produk | 2b |
| Rincian kerja, jadwal, perkiraan, sumber daya | 3, 3.1 |
| Organisasi dan peran | 4 |
| Manajemen konfigurasi | 5 |
| Rencana rilis dan penyerahan | 6, 6a |
| Manajemen perubahan | 7 |
| Operasi dan pemeliharaan | 8 |
| Penjaminan kualitas, penilaian dan kendali, risiko, informasi | 8a sampai 8d |
| Penutupan dan penghentian | 9 |

## Celah yang masih terbuka

| Celah | Dokumen | Ditutup kapan |
|-------|---------|---------------|
| Anggaran, jam kerja, tanggal target | `01`, `07` | Saat diputuskan |
| Lokasi backup | `04`, `06` | Sebelum rilis pertama ke klien |
| Persetujuan formal (tanda tangan) semua dokumen | Semua | Setelah ditinjau Neppo |
| Bukti pelaksanaan SMKI (log, audit internal, tinjauan manajemen) | `06` | Setelah sistem berjalan |
| Laporan uji nyata | `05` | Saat M6 |

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
