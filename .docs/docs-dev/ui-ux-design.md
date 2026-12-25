# Desain UI/UX — Platform Toko Online v1.0

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.3 | 2026-12-20 | Neppo | Draf |

> Rujukan: `prd.md` (persona, user story, alur), `../02-srs.md` (FR), `../03-target-kualitas.md` (Q-03 sampai Q-06, Q-12 sampai Q-14), `../04-arsitektur.md` (Next.js, Base UI, Tailwind CSS, Lucide, Plus Jakarta Sans).

## 1. Prinsip desain

| Prinsip | Artinya dalam praktik |
|---------|-----------------------|
| **Clean** | Banyak ruang kosong, satu fokus per layar, maksimal satu tombol utama per area. Tanpa dekorasi yang tidak membantu keputusan. |
| **Modern** | Tipografi tegas (Plus Jakarta Sans), sudut membulat lembut, bayangan halus, animasi singkat dan bermakna. |
| **Mudah digunakan** | Label jelas berbahasa Indonesia sehari-hari, pola yang konsisten di semua halaman, pesan kesalahan yang memberi tahu cara memperbaiki. |
| **Responsif** | Dirancang mobile-first, lalu diperluas untuk tablet, laptop, dan desktop tanpa kehilangan fungsi. |
| **Fastpath** | Setiap tugas utama ditempuh dengan langkah sesedikit mungkin. Langkah, kolom, dan halaman yang tidak perlu dihapus (bagian 4). |
| **Cepat terasa** | Tampilan langsung muncul (SSR), umpan balik instan, tanpa layar kosong saat memuat. |

## 2. Breakpoint dan tata letak responsif

| Perangkat | Lebar | Kelas Tailwind | Kolom grid produk | Navigasi toko | Navigasi admin |
|-----------|-------|----------------|-------------------|---------------|----------------|
| Ponsel | < 640 px | (dasar) | 2 | Header ringkas + bilah bawah (Beranda, Kategori, Cari, Keranjang, Akun) | Header + menu laci (drawer) |
| Tablet | 640–1023 px | `sm`, `md` | 3 | Header dengan pencarian, kategori dalam laci | Sidebar yang bisa diciutkan ke ikon |
| Laptop | 1024–1439 px | `lg` | 4 | Header penuh dengan menu kategori | Sidebar penuh |
| Desktop | ≥ 1440 px | `xl`, `2xl` | 5 (lebar konten maks. 1280 px, di tengah) | Header penuh | Sidebar penuh + panel detail di samping daftar |

Aturan:
- Target sentuh minimal 44 × 44 px di semua perangkat.
- Tombol utama di ponsel berada di zona jempol (bawah layar), dengan bilah aksi lengket (sticky) di halaman produk, keranjang, dan checkout.
- Tabel admin di ponsel berubah menjadi daftar kartu; di tablet ke atas tampil sebagai tabel.
- Tidak ada fungsi yang hanya ada di desktop.
- Uji di lebar 360, 390, 768, 1024, 1366, dan 1920 px.

## 3. Sistem desain (design tokens)

Didefinisikan sebagai variabel CSS di blok `@theme` Tailwind CSS 4 (konfigurasi CSS-first, tanpa `tailwind.config.js`), sehingga warna merek tiap klien cukup diganti di pengaturan toko (FR-034).

### 3.1 Warna
| Token | Bawaan | Kegunaan |
|-------|--------|----------|
| `--color-primary` | Diatur klien (bawaan `#2563EB`) | Tombol utama, tautan, fokus |
| `--color-primary-foreground` | Otomatis putih atau gelap sesuai kontras | Teks di atas warna utama |
| `--color-bg` | `#FFFFFF` | Latar halaman |
| `--color-surface` | `#F8FAFC` | Kartu, panel |
| `--color-border` | `#E2E8F0` | Garis pemisah, tepi input |
| `--color-text` | `#0F172A` | Teks utama |
| `--color-text-muted` | `#64748B` | Teks sekunder |
| `--color-success` | `#16A34A` | Status dibayar/selesai |
| `--color-warning` | `#D97706` | Menunggu pembayaran |
| `--color-danger` | `#DC2626` | Kesalahan, dibatalkan |

Kontras teks minimal 4,5 : 1 (WCAG 2.2 AA). Warna utama dari klien diperiksa otomatis; jika kontrasnya kurang, sistem menyesuaikan warna teks di atasnya. Mode gelap: disiapkan lewat token, diaktifkan di 1.x.

### 3.2 Tipografi
- Font: **Plus Jakarta Sans** via `next/font` (bobot 400, 500, 600, 700; subset latin; `font-display: swap`).
- Skala: 12 / 14 / 16 (dasar) / 18 / 20 / 24 / 30 / 36 px. Teks isi minimal 16 px di ponsel agar tidak diperbesar otomatis saat mengetik.
- Tinggi baris 1,5 untuk isi, 1,2 untuk judul. Harga selalu tebal (600).
- Angka harga memakai format `Rp 125.000`.

### 3.3 Jarak, sudut, bayangan
- Skala jarak 4 px (Tailwind bawaan). Jarak antarbagian halaman: 24 px di ponsel, 48 px di desktop.
- Sudut: 8 px untuk input dan tombol, 12 px untuk kartu, penuh untuk badge.
- Bayangan: hanya dua tingkat (`sm` untuk kartu, `lg` untuk dialog dan menu).

### 3.4 Ikon
- **Lucide**, ukuran 16, 20, atau 24 px, garis 1,75 px.
- Ikon selalu disertai label teks, kecuali ikon yang sudah universal (cari, keranjang, tutup) yang tetap diberi `aria-label`.
- Impor per ikon agar bundel kecil (Q-06).

### 3.5 Gerak (motion)
- Durasi 150–200 ms, easing `ease-out`. Hanya untuk transisi yang memberi makna (buka laci, tambah ke keranjang).
- Menghormati `prefers-reduced-motion`.

## 4. Fastpath: alur tersingkat

Aturan umum:
1. **Tidak ada halaman perantara.** Jika satu langkah bisa digabung ke halaman sebelumnya, gabungkan.
2. **Tidak meminta data yang tidak dipakai.** Setiap kolom formulir harus punya alasan.
3. **Isi otomatis dan bawaan cerdas.** Alamat tersimpan, varian pertama yang tersedia terpilih, kode pos mengisi kota.
4. **Satu klik untuk aksi yang sering.** Aksi berbahaya tetap butuh konfirmasi.
5. **Tidak ada pendaftaran paksa.** Akun ditawarkan setelah pesanan selesai, dengan satu klik.

### 4.1 Pembeli: dari produk sampai pesanan dibuat

| Langkah | Biasanya di toko lain | Fastpath di platform ini |
|---------|-----------------------|--------------------------|
| 1 | Buka produk | Buka produk (varian pertama yang tersedia sudah terpilih) |
| 2 | Pilih varian, tambah ke keranjang | Ketuk **Beli sekarang** langsung ke checkout, atau **+ Keranjang** tanpa pindah halaman |
| 3 | Buka keranjang | (Dihapus untuk "Beli sekarang") |
| 4 | Daftar / login | (Dihapus: checkout tamu) |
| 5 | Isi alamat | Satu halaman checkout: kontak, alamat, ringkasan, dan tombol **Buat pesanan** |
| 6 | Pilih pengiriman | (Dihapus: ongkir dihitung otomatis dari kode pos tujuan dan langsung masuk ke total) |
| 7 | Pilih pembayaran | (Dihapus: hanya transfer manual; rekening tampil langsung) |
| 8 | Konfirmasi | Halaman sukses = instruksi transfer + unggah bukti di halaman yang sama |

**Target:** dari halaman produk sampai pesanan dibuat dalam **2 layar dan ≤ 6 kolom isian** (nama, ponsel, email, alamat, kota/kode pos, catatan opsional), selesai < 90 detik (`03` bagian 1b).

Kolom checkout:
- Wajib: nama, nomor ponsel, email, alamat lengkap, kode pos (kota dan provinsi terisi otomatis dari kode pos).
- Opsional: catatan pesanan.
- Tidak diminta: tanggal lahir, jenis kelamin, kata sandi, konfirmasi email.

### 4.2 Pembeli: membayar
- Jika wilayah belum punya tarif, halaman sukses menampilkan "Menunggu ongkir dari toko" dan pembeli diberi tahu lewat email saat total siap.
- Halaman sukses menampilkan nominal yang bisa disalin dengan satu ketuk, nomor rekening dengan tombol salin, dan batas waktu pembayaran.
- Unggah bukti langsung di halaman itu (kamera atau galeri di ponsel). Tautan yang sama dikirim lewat email agar bisa kembali tanpa login.

### 4.3 Staf: memproses pesanan
- Daftar pesanan langsung terfilter **"Perlu tindakan"** (bukti masuk, perlu resi, dan "Menunggu ongkir" untuk wilayah tanpa tarif).
- Satu halaman detail pesanan berisi semua aksi: lihat bukti → **Konfirmasi** → isi resi → **Kirim** (kolom ongkir hanya muncul untuk pesanan "Menunggu ongkir"). Tanpa pindah halaman.
- Di desktop: daftar di kiri, detail di panel kanan (tanpa membuka halaman baru).
- Pintasan keyboard di desktop: `J`/`K` pesanan berikutnya/sebelumnya, `C` konfirmasi, `/` cari.
- **Target:** memproses satu pesanan dari bukti masuk sampai resi terkirim < 60 detik.

### 4.4 Pemilik toko: menambah produk
- Satu formulir: foto (seret atau kamera), nama, harga, stok, kategori. Varian dan deskripsi panjang di bagian "Lainnya" yang bisa dibuka.
- Varian dibuat dari pilihan (mis. Ukuran: S, M, L × Warna: Hitam, Putih) dan harga/stok diisi dalam satu tabel.
- Tombol **Simpan & tambah lagi**.
- **Target:** produk dengan varian < 3 menit (Q-12).

### 4.5 Pencarian global admin (command palette)
- `Ctrl/Cmd + K` membuka pencarian untuk pesanan, produk, pelanggan, dan pengaturan. Di ponsel lewat ikon cari di header.

## 5. Inventaris halaman

### 5.1 Toko (pembeli)
| Halaman | Isi utama | Catatan responsif |
|---------|-----------|-------------------|
| Beranda | Banner, kategori, produk unggulan/terbaru | Banner 16:9 di ponsel, 21:9 di desktop |
| Daftar produk / kategori | Grid produk, filter, urutkan | Filter di laci bawah (ponsel), sidebar kiri (laptop ke atas) |
| Hasil pencarian | Sama dengan daftar produk | Saran pencarian saat mengetik |
| Detail produk | Galeri, nama, harga, varian, stok, deskripsi, tombol beli | Bilah beli lengket di bawah (ponsel); galeri kiri, info kanan (laptop ke atas) |
| Keranjang | Item, jumlah, subtotal | Laci samping dari kanan di laptop ke atas; halaman penuh di ponsel |
| Checkout | Satu halaman (bagian 4.1) | Ringkasan pesanan di kanan (laptop ke atas), di atas yang bisa dibuka (ponsel) |
| Pesanan dibuat / pembayaran | Instruksi transfer, unggah bukti, status | |
| Lacak pesanan | Status, resi | Bisa dibuka dari tautan email tanpa login |
| Akun | Masuk/daftar, riwayat pesanan, alamat, privasi data | |
| Halaman informasi | Tentang, kontak, kebijakan privasi, syarat | |

### 5.2 Admin
| Halaman | Isi utama |
|---------|-----------|
| Ringkasan (dasbor) | Pesanan perlu tindakan, penjualan hari ini/bulan ini, stok menipis |
| Pesanan | Daftar dengan filter status, detail dan aksi (bagian 4.3) |
| Produk | Daftar, tambah/ubah (bagian 4.4), aksi massal (aktifkan, nonaktifkan, ubah stok) |
| Kategori | Daftar dengan urutan seret-lepas |
| Pelanggan | Daftar, detail, riwayat pesanan |
| Kupon | Daftar, tambah (Sebaiknya) |
| Laporan | Penjualan per periode, ekspor CSV |
| Pengaturan | Toko dan tampilan, pembayaran (rekening), pengiriman (tabel tarif per provinsi/kota, impor CSV), email/SMTP, pengguna dan peran, keamanan (2FA), log audit |
| Persiapan awal (onboarding) | Daftar periksa langkah 6.2 di PRD, bisa ditutup setelah selesai |

## 6. Komponen

Dibangun dengan **Base UI** (perilaku dan aksesibilitas) dan **Tailwind CSS** (tampilan), disimpan sebagai pustaka komponen bersama untuk toko dan admin.

| Komponen | Base UI | Catatan |
|----------|---------|---------|
| Tombol | — (elemen `button`) | Varian: utama, sekunder, garis, teks, bahaya. Status memuat dengan indikator di dalam tombol. |
| Input, textarea | Field, Input | Label selalu terlihat (bukan hanya placeholder), pesan kesalahan di bawah kolom |
| Select, combobox | Select, Combobox | Pencarian di dalam pilihan bila > 10 opsi |
| Checkbox, radio, switch | Checkbox, Radio, Switch | |
| Dialog | Dialog, AlertDialog | AlertDialog untuk aksi berbahaya (hapus, batalkan pesanan) |
| Laci (drawer) | Dialog dengan posisi samping/bawah | Filter, keranjang, menu ponsel |
| Menu, popover, tooltip | Menu, Popover, Tooltip | Tooltip tidak dipakai untuk informasi penting |
| Tab | Tabs | Detail produk, pengaturan |
| Toast | Toast | Konfirmasi aksi; bisa dibatalkan ("Urungkan") untuk aksi yang bisa dibalik |
| Tabel data | — (tabel kustom) | Urutkan, filter, pilih banyak; berubah jadi kartu di ponsel |
| Badge status | — | Warna + teks (tidak hanya warna) |
| Kartu produk | — | Rasio gambar 1:1, nama 2 baris, harga, label stok habis |
| Kerangka memuat (skeleton) | — | Untuk konten yang dimuat setelah halaman tampil |

## 7. Status tampilan

Setiap halaman dan komponen data harus punya:
- **Memuat:** kerangka (skeleton) sesuai bentuk konten, bukan pemutar kosong.
- **Kosong:** penjelasan singkat + satu aksi (mis. "Belum ada produk. **Tambah produk**").
- **Kesalahan:** apa yang terjadi + cara memperbaiki + tombol coba lagi. Data isian formulir tidak hilang.
- **Berhasil:** toast singkat atau perubahan status langsung terlihat.
- **Luring/koneksi lambat:** pesan ringan, tombol tidak bisa ditekan dua kali (permintaan yang sama tidak terkirim ganda).

## 8. Aksesibilitas (WCAG 2.2 AA, Q-13)

- Semua fungsi bisa dipakai dengan keyboard; urutan fokus logis; cincin fokus terlihat jelas.
- Teks alternatif untuk gambar produk (diisi dari nama produk bila admin tidak mengisi).
- Label dan pesan kesalahan terhubung ke kolom (`aria-describedby`).
- Status tidak hanya disampaikan lewat warna.
- Ukuran target minimal 24 × 24 px (WCAG 2.5.8); di platform ini 44 × 44 px untuk sentuh.
- Uji otomatis dengan axe di CI dan uji manual dengan pembaca layar (TalkBack, VoiceOver).

## 9. Penulisan (microcopy)

- Bahasa Indonesia baku yang santai dan singkat, menyapa dengan "Anda".
- Tombol memakai kata kerja yang jelas: **Buat pesanan**, **Konfirmasi pembayaran**, **Simpan produk** (bukan "OK" atau "Submit").
- Pesan kesalahan menjelaskan solusi: "Nomor ponsel harus diawali 08 atau +62", bukan "Input tidak valid".
- Angka, tanggal, dan mata uang memakai format Indonesia (`Rp 125.000`, `20 Des 2026`).

## 10. Anggaran kinerja tampilan

| Aspek | Batas | Rujukan |
|-------|-------|---------|
| LCP ponsel | < 1,2 detik | Q-03 |
| INP / CLS | < 100 ms / < 0,05 | Q-05 |
| JavaScript awal per halaman | ≤ 170 KB gzip (dijaga `gate-lighthouse-bundle`; laci kategori memakai `<dialog>` bawaan agar pustaka dialog tidak masuk bundel toko) | Q-06 |
| Gambar | WebP/AVIF lewat `next/image`, ukuran sesuai layar, lazy-load di bawah lipatan | Q-03 |
| Font | 1 keluarga, maks. 4 bobot, dimuat sendiri | Q-03 |
| Halaman toko | Render di server; JavaScript klien hanya untuk bagian interaktif | Q-03, Q-06 |

## 11. Validasi desain

| Kegiatan | Kapan | Ukuran |
|----------|-------|--------|
| Wireframe semua halaman bagian 5 | Sebelum M2 | Disetujui Neppo |
| Uji klik alur fastpath (4.1, 4.3, 4.4) dengan 3–5 orang | Akhir M4 | Target waktu bagian 4 tercapai |
| Uji perangkat di 6 lebar layar (bagian 2) | Setiap PR (Playwright) dan sebelum rilis | Tidak ada tata letak rusak |
| Kuesioner SUS untuk admin | M6 | ≥ 80 |

## 12. Keputusan terbuka

- Warna utama bawaan dan logo untuk toko demo.
- Perlu mode gelap di v1.0 atau 1.x (usulan: 1.x).
- Pembuatan wireframe/mockup visual (mis. Figma) atau langsung dalam kode.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Ongkir: tarif tetap per wilayah otomatis saat checkout, manual sebagai cadangan | Neppo, Claude |
| 0.3 | 2026-12-20 | Token desain lewat @theme Tailwind CSS 4 | Neppo, Claude |
| 0.4 | 2026-12-25 | SPEC-013: anggaran JavaScript 170 KB gzip | Claude |
