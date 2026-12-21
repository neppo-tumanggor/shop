# Requirements Document — SPEC-007 Fondasi frontend

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.2 | 2026-12-21 | Neppo | Disetujui |

## Introduction

Spec ini membangun fondasi aplikasi Next.js yang dipakai semua spec UI berikutnya: token desain (warna, tipografi, jarak) di Tailwind CSS 4, pustaka komponen dasar di atas Base UI, klien API bertipe yang dihasilkan dari OpenAPI, penanganan error dan status tampilan yang seragam, `proxy.ts`, cangkang (shell) toko dan admin yang responsif, serta alur masuk admin lengkap (email dan kata sandi, kode TOTP, pendaftaran 2FA, ganti kata sandi wajib, keluar) sebagai bukti bahwa seluruh lapisan bekerja dengan API SPEC-006 yang sebenarnya. Spec ini juga mengaktifkan gerbang CI `gate-e2e` (Playwright dan axe).

Rujukan: `../../ui-ux-design.md` 1–3, 5.2, 6–10 · `../../module-map.md` 3 · `../../engineering-standards.md` 3 · `../../sad.md` 8.3, 8.4 · `../../04-arsitektur.md` ADR-004, ADR-012, ADR-013 · SRS FR-034 (tema), FR-035 (akses admin) · NFR Q-03, Q-05, Q-06, Q-13, Q-21 · `../SPEC-006-admin-access/` (API dan aturan sesi).

**Bergantung pada:** SPEC-005 (OpenAPI, format error), SPEC-006 (rute `/admin/auth/*`, `/admin/me`, aturan cookie dan CSRF).

**Di luar ruang lingkup:** halaman toko dan data produk (SPEC-013 dan seterusnya); komponen tabel data dan kartu produk (SPEC-013, SPEC-014); pembacaan tema dari pengaturan toko (SPEC-033; di sini hanya mekanisme penggantian token); layar pengguna admin dan pencarian Ctrl+K (SPEC-037); mode gelap (1.x); gerbang `gate-lighthouse-bundle` (SPEC-013); konfigurasi Caddy dan systemd (SPEC-040).

## Glossary

- **Design_Token**: nilai desain bernama (warna, jarak, sudut, bayangan, font) yang didefinisikan sekali di blok `@theme` dan dipakai lewat kelas utilitas atau variabel CSS.
- **UI_Kit**: pustaka komponen di `src/components/ui` (Base UI untuk perilaku, Tailwind untuk tampilan).
- **API_Client**: modul `src/lib/api` yang berisi tipe hasil generate dari `backend/openapi.json` dan pembungkus pemanggilan.
- **Api_Problem**: bentuk error di sisi klien hasil pemetaan dari `Api_Error` backend (`code`, `message`, `details.fields`, status, `retry_after`).
- **Admin_Session_Context**: penyedia state di klien yang menyimpan Principal, daftar Permission, dan CSRF_Token (hanya di memori).
- **Proxy**: berkas `src/proxy.ts` (pengganti `middleware.ts` di Next 16) yang berjalan sebelum routing.
- **Shell**: tata letak kerangka halaman (header, navigasi, area isi); ada dua: Shell toko dan Shell admin.
- **Safe_Next**: nilai tujuan setelah login yang sudah divalidasi hanya menunjuk ke jalur admin di situs yang sama.

> Kriteria penerimaan memakai notasi **EARS**. Kata kunci (WHEN, IF … THEN, WHILE, WHERE, THE … SHALL) dalam bahasa Inggris, isinya dalam bahasa Indonesia.

## Requirements

### Requirement 1 — Struktur, batas, dan konfigurasi

**User Story:** Sebagai pengembang, saya ingin struktur frontend dan aturan impornya ditegakkan otomatis, agar kode tetap rapi saat banyak fitur ditambahkan oleh banyak sesi.

#### Acceptance Criteria
1. THE frontend SHALL mengikuti struktur `src/app`, `src/features`, `src/components/ui`, `src/lib`, `src/styles` pada `../../module-map.md` 3.1, dan halaman di `app/` SHALL hanya merakit komponen dari `features/` dan `components/ui` tanpa logika bisnis.
2. THE ESLint SHALL menggagalkan build bila sebuah fitur mengimpor fitur lain, bila ada siklus impor, bila `fetch` dipanggil langsung di luar `src/lib/api`, atau bila ada kode yang membuka koneksi basis data (ADR-004).
3. THE konfigurasi server SHALL dibaca dan divalidasi sekali saat start dari variabel lingkungan `API_INTERNAL_URL` (bawaan `http://127.0.0.1:8080`, harus alamat loopback kecuali `API_ALLOW_PUBLIC_URL=1`) dan `PUBLIC_ORIGIN`, dan IF nilainya tidak sah THEN proses SHALL berhenti dengan pesan yang tidak memuat nilai rahasia.
4. THE variabel berawalan `NEXT_PUBLIC_` SHALL tidak dipakai untuk rahasia atau alamat internal; kode klien SHALL tidak dapat membaca `API_INTERNAL_URL`.
5. THE semua teks yang tampil ke pengguna SHALL berbahasa Indonesia dan diambil dari `src/lib/messages.ts` (satu berkas terpusat per area), tanpa string UI di dalam komponen.
6. THE TypeScript SHALL berjalan dengan `strict`, `noUncheckedIndexedAccess`, dan `exactOptionalPropertyTypes`; tidak ada `any` tanpa komentar alasan.

### Requirement 2 — Token desain dan tema

**User Story:** Sebagai pemilik toko, saya ingin warna merek toko mudah diganti tanpa merusak keterbacaan, agar tiap klien punya tampilan sendiri tetapi tetap rapi dan mudah dibaca.

#### Acceptance Criteria
1. THE `src/styles/globals.css` SHALL mendefinisikan semua Design_Token pada `../../ui-ux-design.md` 3.1–3.3 di blok `@theme` Tailwind CSS 4 (warna, skala tipografi, jarak, sudut 8/12/penuh, dua tingkat bayangan, durasi gerak).
2. THE font **Plus Jakarta Sans** SHALL dimuat lewat `next/font` dengan bobot 400, 500, 600, 700, subset latin, dan `font-display: swap`, tanpa permintaan ke host font pihak ketiga.
3. THE `--color-primary` SHALL dapat diganti saat runtime lewat variabel CSS yang ditulis oleh satu fungsi `themeStyle(primaryHex)`; fungsi ini SHALL menghasilkan juga `--color-primary-foreground` dengan rasio kontras minimal 4,5 : 1 terhadap `--color-primary`.
4. IF warna utama yang diberikan bukan heksadesimal 6 digit yang sah THEN `themeStyle` SHALL memakai warna bawaan `#2563EB` dan tidak melempar error.
5. THE kode komponen SHALL tidak memuat warna heksadesimal atau `rgb()` lepas; pemeriksaan otomatis SHALL gagal bila ada di luar `globals.css`.
6. WHEN pengguna menyetel `prefers-reduced-motion: reduce`, THE transisi dan animasi SHALL dimatikan atau dikurangi menjadi perubahan instan.

### Requirement 3 — Pustaka komponen dasar (UI_Kit)

**User Story:** Sebagai pengembang, saya ingin komponen dasar yang sudah aksesibel dan konsisten, agar setiap halaman baru tinggal merakit tanpa membuat ulang tombol atau dialog.

#### Acceptance Criteria
1. THE UI_Kit SHALL menyediakan komponen: Button (varian utama, sekunder, garis, teks, bahaya; status memuat), Field dengan Input dan Textarea, Select, Checkbox, Switch, Dialog, AlertDialog, Drawer, Menu, Tooltip, Tabs, Toast, Badge status, Skeleton, EmptyState, ErrorState, dan Spinner kecil di dalam tombol.
2. THE tiap komponen interaktif SHALL memakai Base UI untuk perilaku bila tersedia, dapat dioperasikan penuh dengan keyboard, menampilkan cincin fokus yang terlihat, dan memiliki nama yang dapat dibaca pembaca layar.
3. THE target sentuh tombol dan kontrol SHALL berukuran minimal 44 × 44 px pada layar sentuh.
4. THE Field SHALL selalu menampilkan label yang terlihat, menghubungkan pesan kesalahan dan petunjuk lewat `aria-describedby`, dan menandai kolom bermasalah dengan `aria-invalid`.
5. WHILE sebuah Button berstatus memuat, THE Button SHALL tidak menerima klik kedua dan SHALL mengumumkan status ke pembaca layar.
6. THE Badge status SHALL menampilkan teks selain warna.
7. THE ikon SHALL berasal dari Lucide dan diimpor per ikon; ikon tanpa label teks SHALL memiliki `aria-label`.
8. THE tiap komponen SHALL lolos pemeriksaan axe tanpa pelanggaran pada semua variannya dalam uji komponen.

### Requirement 4 — Klien API bertipe

**User Story:** Sebagai pengembang, saya ingin klien API yang selalu sinkron dengan backend, agar perubahan kontrak langsung terlihat sebagai galat kompilasi, bukan galat di produksi.

#### Acceptance Criteria
1. THE API_Client SHALL dihasilkan dari `backend/openapi.json` dan tipenya (`schema.d.ts`) SHALL di-commit; perintah `pnpm generate:api` SHALL meregenerasinya secara deterministik.
2. THE CI SHALL menggagalkan build bila hasil regenerasi berbeda dari berkas yang di-commit.
3. THE pembungkus SHALL mengirim `credentials: "same-origin"`, menambahkan header `X-CSRF-Token` pada semua metode selain GET/HEAD bila Admin_Session_Context memilikinya, dan tidak pernah menambahkannya pada GET/HEAD.
4. THE pembungkus SHALL mengembalikan hasil sebagai `{ data }` atau `{ problem }` (Api_Problem) dan tidak melempar untuk status 4xx/5xx yang dikenal; kegagalan jaringan SHALL menjadi Api_Problem berkode `NETWORK_ERROR`.
5. THE klien server (Server Component) SHALL memanggil `API_INTERNAL_URL` dengan batas waktu 3 detik, meneruskan `X-Request-Id` bila ada, dan menerima opsi cache per panggilan (`revalidate`, `tags`).
6. THE klien browser SHALL memanggil jalur relatif `/api/v1` pada origin yang sama; WHERE aplikasi berjalan di mode pengembangan, THE Next.js SHALL meneruskan `/api/v1/*` ke `API_INTERNAL_URL` lewat `rewrites`.
7. THE tidak ada modul di luar `src/lib/api` SHALL memanggil `fetch` ke API.

### Requirement 5 — Error dan status tampilan

**User Story:** Sebagai pengguna, saya ingin pesan yang jelas dan isian yang tidak hilang saat terjadi kesalahan, agar saya tahu apa yang harus dilakukan.

#### Acceptance Criteria
1. THE pemetaan `toProblem` SHALL total: untuk setiap status HTTP dan badan respons (termasuk bukan JSON atau kosong) SHALL menghasilkan Api_Problem dengan `message` berbahasa Indonesia dan tidak pernah melempar.
2. WHEN respons memuat `details.fields`, THE formulir SHALL menampilkan tiap pesan di kolom yang sesuai; kesalahan untuk kolom yang tidak ada di formulir SHALL tampil sebagai pesan tingkat formulir.
3. WHEN respons berstatus 429 dengan header `Retry-After`, THE antarmuka SHALL menampilkan hitung mundur dalam detik dan menonaktifkan tombol kirim sampai selesai.
4. WHEN respons berstatus 401 pada halaman admin yang dilindungi, THE klien SHALL mengarahkan pengguna ke halaman masuk dengan Safe_Next; WHEN 403 berkode `PASSWORD_CHANGE_REQUIRED`, THE klien SHALL mengarahkan ke halaman ganti kata sandi.
5. THE setiap daftar atau panel data SHALL memakai komponen Skeleton (memuat), EmptyState (kosong), dan ErrorState (kesalahan dengan tombol coba lagi) sesuai `../../ui-ux-design.md` 7.
6. WHILE sebuah permintaan formulir berjalan, THE formulir SHALL menolak pengiriman kedua dan data isian SHALL tidak hilang saat terjadi kesalahan.
7. THE pesan error SHALL tidak memuat nilai kata sandi, token, atau kode TOTP, dan THE klien SHALL tidak mencatat nilai itu ke konsol.
8. THE kesalahan render yang tak tertangani pada segmen rute SHALL ditangkap oleh `error.tsx` yang menampilkan ErrorState tanpa membocorkan jejak tumpukan.

### Requirement 6 — `proxy.ts`

**User Story:** Sebagai pemilik toko, saya ingin pengunjung yang belum masuk tidak sempat melihat kerangka panel admin, dan setiap respons membawa kebijakan keamanan, agar permukaan serangan kecil.

#### Acceptance Criteria
1. THE Proxy SHALL berupa `src/proxy.ts` (bukan `middleware.ts`) dengan keputusan akses berupa fungsi murni `decideAdminAccess(pathname, hasSessionCookie)`.
2. WHEN permintaan ke `/admin/*` selain `/admin/login` datang tanpa cookie `__Host-admin_session`, THE Proxy SHALL mengalihkan ke `/admin/login?next=<Safe_Next>`; Proxy SHALL hanya memeriksa keberadaan cookie, dan otorisasi sebenarnya tetap di API.
3. THE fungsi `safeNext(input)` SHALL mengembalikan hanya jalur relatif yang diawali `/admin` (tanpa skema, tanpa `//`, tanpa `\`, tanpa karakter kontrol); selain itu SHALL mengembalikan `/admin`.
4. WHEN permintaan ke `/admin/login` datang dengan cookie sesi, THE Proxy SHALL tetap meneruskannya (sesi bisa sudah kedaluwarsa; klien yang memutuskan).
5. THE respons halaman `/admin/*` SHALL membawa header `Content-Security-Policy` dengan nonce acak per permintaan untuk skrip, `frame-ancestors 'none'`, `base-uri 'self'`, dan `object-src 'none'`; nonce SHALL berbeda untuk tiap permintaan.
6. THE Proxy SHALL tidak berjalan untuk berkas statis (`_next/static`, `_next/image`, ikon), jalur `/api/*`, dan `/internal/*`.
7. THE halaman toko SHALL tetap dapat di-cache (tidak dipaksa dinamis oleh nonce); kebijakan keamanan untuk toko diatur sesuai design.md (keputusan 4).

### Requirement 7 — Sesi admin di klien

**User Story:** Sebagai admin, saya ingin tetap masuk selama sesi saya sah dan tidak pernah terlempar tanpa alasan, agar bekerja lancar tetapi aman.

#### Acceptance Criteria
1. THE Admin_Session_Context SHALL menyimpan Principal, Permission, dan CSRF_Token hanya di memori proses klien; nilai-nilai itu SHALL tidak ditulis ke `localStorage`, `sessionStorage`, cookie, atau URL.
2. WHEN Shell admin dimuat, THE Admin_Session_Context SHALL memanggil `GET /admin/me` tepat sekali per pemuatan halaman penuh untuk mengisi state dan memperoleh CSRF_Token baru; panggilan serentak SHALL digabung menjadi satu.
3. THE `can(permission)` SHALL benar tepat ketika `permission` ada pada daftar izin dari `GET /admin/me`.
4. WHEN pengguna memilih Keluar, THE klien SHALL memanggil `POST /admin/auth/logout`, mengosongkan state, dan mengarahkan ke `/admin/login`, bahkan bila pemanggilan gagal karena jaringan.
5. WHEN API menjawab 401 pada permintaan terautentikasi, THE klien SHALL mengosongkan state sesi dan mengarahkan ke halaman masuk dengan Safe_Next dan pesan "Sesi berakhir".
6. WHILE `must_change_password` bernilai benar, THE Shell admin SHALL hanya menampilkan halaman ganti kata sandi dan tombol Keluar.

### Requirement 8 — Alur masuk admin

**User Story:** Sebagai admin, saya ingin masuk dengan cepat dan jelas, termasuk saat pertama kali mendaftarkan 2FA atau wajib mengganti kata sandi, agar tidak bingung di tengah proses.

#### Acceptance Criteria
1. THE halaman `/admin/login` SHALL menampilkan langkah 1 (email dan kata sandi) dan, setelah `POST /admin/auth/login` berhasil, langkah 2 pada halaman yang sama tanpa pindah URL; `mfa_token` SHALL hanya disimpan di state komponen.
2. WHEN `totp_enrolled` bernilai salah, THE halaman SHALL menampilkan pendaftaran 2FA: kode QR dari `otpauth_uri`, rahasia teks dengan tombol salin, dan kolom kode untuk konfirmasi; WHEN benar, langsung kolom kode.
3. THE kolom kode SHALL berupa 6 digit dengan `autocomplete="one-time-code"` dan `inputmode="numeric"`, menerima tempel kode 6 digit, dan mengirim otomatis saat 6 digit terisi.
4. THE kolom email dan kata sandi SHALL memakai `autocomplete="username"` dan `current-password` agar dapat diisi pengelola kata sandi, dengan kata sandi yang dapat ditampilkan lewat tombol.
5. WHEN `POST /admin/auth/totp` berhasil, THE klien SHALL menyimpan state sesi dan mengarahkan ke Safe_Next; IF `must_change_password` benar THEN ke `/admin/ganti-kata-sandi`.
6. THE halaman `/admin/ganti-kata-sandi` SHALL menampilkan kolom kata sandi saat ini, baru, dan ulangi, memvalidasi aturan panjang 12–128 secara instan (Requirement 11), dan memanggil `POST /admin/me/password`.
7. IF `mfa_token` kedaluwarsa atau habis percobaan (401 `AUTH_INVALID_CODE` setelah batas) THEN halaman SHALL kembali ke langkah 1 dengan pesan yang jelas, tanpa menghapus email yang diisi.
8. THE halaman SHALL menampilkan satu pesan seragam untuk email atau kata sandi salah dan tidak membedakan penyebabnya.
9. THE alur normal (masuk dengan 2FA terdaftar) SHALL selesai dalam 2 layar dan 3 kolom isian (email, kata sandi, kode).

### Requirement 9 — Shell admin

**User Story:** Sebagai admin, saya ingin kerangka panel yang nyaman di ponsel maupun desktop, agar bisa bekerja dari perangkat apa pun.

#### Acceptance Criteria
1. THE Shell admin SHALL menyesuaikan navigasi dengan breakpoint pada `../../ui-ux-design.md` 2: laci (drawer) di ponsel, sidebar yang dapat diciutkan ke ikon di tablet, sidebar penuh di laptop dan desktop.
2. THE daftar menu SHALL didefinisikan di satu berkas konfigurasi dengan `href`, label, ikon, dan Permission yang dibutuhkan, dan SHALL hanya menampilkan menu yang Permission-nya dimiliki Principal dan yang halamannya sudah tersedia.
3. THE Shell SHALL menampilkan nama Principal, perannya, dan menu pengguna dengan Ganti kata sandi dan Keluar.
4. THE halaman `/admin` SHALL menampilkan dasbor sementara (sapaan dan EmptyState "Belum ada data") yang akan diganti oleh spec dasbor.
5. THE Shell SHALL dapat dipakai sepenuhnya dengan keyboard, dengan tautan "Lewati ke isi" sebagai tab pertama dan landmark `header`, `nav`, `main`.

### Requirement 10 — Shell toko dan halaman dasar

**User Story:** Sebagai pembeli, saya ingin halaman muncul cepat dan konsisten sejak halaman pertama, agar toko terasa ringan.

#### Acceptance Criteria
1. THE `(store)` layout SHALL dirender di server dan menyediakan header (nama toko, tautan cari dan keranjang) serta bilah bawah di ponsel (Beranda, Kategori, Cari, Keranjang, Akun) sesuai `../../ui-ux-design.md` 2, dengan konten placeholder sampai spec toko tersedia.
2. THE halaman beranda SHALL tetap statis (tidak memanggil API) dan memuat JavaScript awal sesedikit mungkin; komponen klien hanya untuk bagian interaktif.
3. THE `not-found.tsx` dan `error.tsx` global SHALL menampilkan halaman ramah berbahasa Indonesia dengan tautan kembali.
4. THE `layout.tsx` akar SHALL menetapkan `lang="id"`, viewport, dan metadata dasar, tanpa meta yang menyebut teknologi.

### Requirement 11 — Format dan validasi

**User Story:** Sebagai pengembang, saya ingin format angka, tanggal, dan aturan isian yang sama di seluruh aplikasi, agar tampilan konsisten dan selaras dengan backend.

#### Acceptance Criteria
1. THE `formatRupiah(amount)` SHALL menerima bilangan bulat rupiah dan menghasilkan teks berformat `Rp 125.000` (titik pemisah ribuan, tanpa desimal, tanda minus di depan untuk negatif), dan `parseRupiah` SHALL mengembalikan nilai awal untuk setiap keluaran `formatRupiah`.
2. THE `formatTanggal` dan `formatWaktu` SHALL memakai lokal `id-ID` dan zona waktu yang dapat disetel (bawaan `Asia/Jakarta`), menampilkan bulan singkat seperti `21 Des 2026`.
3. THE skema validasi di `src/lib/validation` SHALL memuat aturan masuk dan ganti kata sandi sama dengan backend: kata sandi 12–128 titik kode setelah normalisasi NFKC, email tidak kosong dan berformat sah, kode TOTP tepat 6 digit angka.
4. THE validasi klien SHALL hanya bersifat bantuan; pesan kesalahan dari backend SHALL tetap ditampilkan dan dianggap sumber kebenaran.

### Requirement 12 — Kualitas, aksesibilitas, dan CI

**User Story:** Sebagai Neppo, saya ingin fondasi UI yang terbukti aksesibel dan berfungsi end-to-end dengan backend sungguhan, agar spec UI berikutnya bertumpu pada dasar yang kokoh.

#### Acceptance Criteria
1. THE uji unit dan properti SHALL memakai Vitest dan `fast-check` untuk fungsi murni; uji komponen SHALL memakai Testing Library di lingkungan DOM dan axe.
2. THE cakupan baris frontend SHALL tidak kurang dari 85 % untuk `src/lib` dan `src/components/ui`, dan tidak kurang dari ambang global 75 % (`../../engineering-standards.md` 5).
3. THE gerbang CI `gate-e2e` SHALL diaktifkan: menjalankan Playwright terhadap API dan PostgreSQL 18 sungguhan (akun Pemilik dibuat dengan `app-cli create-owner`, kode TOTP dihitung di uji) dan menyelesaikan alur login penuh, pendaftaran 2FA, ganti kata sandi wajib, dan keluar.
4. THE uji E2E SHALL dijalankan pada lebar 360, 390, 768, 1024, 1366, dan 1920 px, memeriksa tidak ada gulir horizontal dan menjalankan axe pada setiap halaman yang dikunjungi tanpa pelanggaran tingkat serius atau kritis.
5. THE `pnpm build` SHALL berhasil tanpa peringatan dan laporan ukuran JavaScript awal halaman beranda SHALL dicatat di keluaran CI (batas keras diaktifkan SPEC-013).
6. THE semua fungsi dan komponen publik di `lib/` dan `components/ui` SHALL memiliki komentar TSDoc singkat yang menjelaskan fungsi dan kapan dipakai.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-21 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-21 | Disetujui Neppo | Neppo |
