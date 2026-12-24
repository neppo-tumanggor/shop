# Design Document — SPEC-013 Etalase Toko

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | 2026-12-25 | Neppo | Ditinjau |

## Overview

Halaman toko dirender di server dari API publik yang sudah ada; JavaScript klien hanya untuk pemilih varian, galeri, saran pencarian, dan laci. Prinsip rancangan:

1. **Keadaan ada di alamat.** Urutan, filter, kata kunci, dan halaman tersimpan di URL dan memakai tautan serta formulir GET biasa. Tombol Kembali, berbagi tautan, dan pemakaian tanpa JavaScript bekerja tanpa kode tambahan (R3).
2. **Keputusan di fungsi murni.** Pembacaan parameter, pemilihan varian, label stok, kebijakan cache, dan data terstruktur berupa fungsi murni yang diuji dengan properti; komponen hanya merangkai.
3. **Satu tanda cache.** Seluruh katalog memakai satu tag `catalog`. Payload event hanya membawa id produk atau varian, bukan slug, sehingga pemetaan per halaman perlu kueri tambahan dan mudah terlewat; membuat ulang satu halaman jauh lebih murah daripada menyajikan harga lama.
4. **Cache gagal-aman.** Kegagalan API tidak pernah menjadi isi cache; halaman lama lebih baik daripada halaman kesalahan.

Beberapa pilihan didasarkan pada percobaan saat menulis spec (2026-12-25; Next.js 16.5.3, API tiruan, Lighthouse terbaru; PostgreSQL 16 lokal, 10.000 produk × 5 varian). Angkanya disebut di bagian terkait, dan diukur ulang di lingkungan CI (PostgreSQL 18) saat implementasi.

Memenuhi Requirement 1–14.

## Architecture

```
backend/
├── migrations/<stempel>_catalog_add_search_columns.sql   # C1
├── crates/domain-catalog/src/
│   ├── domain/search.rs            # SearchQuery, PriceRange, skor dan kursor relevansi
│   ├── domain/listing.rs           # DIUBAH: PublicListQuery + PriceRange, SortKey::Relevance
│   ├── application/products.rs     # DIUBAH: public_list (harga), search, suggest, sitemap
│   └── infrastructure/search_repo.rs
├── crates/app-api/src/routes/
│   ├── catalog_products_public.rs  # DIUBAH: price_min, price_max
│   └── catalog_search.rs           # /search, /search/suggestions, /sitemap
└── crates/app-worker/src/consumers/cache_refresher.rs    # C8

frontend/src/
├── app/(store)/
│   ├── layout.tsx                  # DIUBAH: menu kategori, kolom cari
│   ├── page.tsx                    # beranda
│   ├── kategori/page.tsx, cari/page.tsx
│   ├── c/[slug]/page.tsx, p/[slug]/page.tsx
│   └── error.tsx, not-found.tsx, loading.tsx
├── app/sitemap.ts, robots.ts
├── app/internal/revalidate/route.ts
├── features/catalog/
│   ├── data.ts                     # satu-satunya pemanggil API katalog di server + kebijakan cache
│   ├── list-params.ts, variant-selection.ts, stock-label.ts, structured-data.ts   # murni
│   ├── product-card.tsx, product-grid.tsx, listing.tsx, filter-form.tsx, breadcrumb.tsx
│   ├── gallery.tsx, variant-picker.tsx, product-view.tsx
│   └── search-box.tsx
└── lib/store/selected-variant.tsx  # konteks Selected_Variant untuk SPEC-020 (R7.6)

tools/perf/  seed.sql, seed-images.mjs, lighthouse.mjs, k6-catalog.js
```

Alamat halaman: `/`, `/kategori`, `/c/{slug}`, `/p/{slug}`, `/cari`. Ini mengikuti SAD 6.1 dan tautan yang sudah dipakai Shell SPEC-007; `module-map.md` 3.1 yang masih menulis `search/` diselaraskan.

```
Peramban ──► Caddy ──► Next.js ──(API_INTERNAL_URL)──► app-api ──► PostgreSQL
                          ▲  cache memori 60 dtk, tag "catalog"
                          │ POST /internal/revalidate (loopback, rahasia bersama)
app-worker: outbox ──► Cache_Refresher
```

## Components and Interfaces

### C1. Pencarian dan filter harga di `domain-catalog` — R4, R5, R6

```rust
pub struct SearchQuery { words: Vec<String>, phrase: String }     // sudah dinormalisasi, 1..=8 kata unik
impl SearchQuery { pub fn parse(raw: &str) -> Result<Self, ValidationError>; }
pub struct PriceRange { min: Option<Rupiah>, max: Option<Rupiah> }
impl PriceRange { pub fn new(min: Option<i64>, max: Option<i64>) -> Result<Self, ValidationError>; }
pub fn prefix_pattern(raw: &str) -> String;                        // pasangan contains_pattern: "teks%"
pub fn relevance(name: &str, query: &SearchQuery) -> u8;           // 2, 1, 0; cermin CASE di SQL

impl Products {
    pub async fn search(&self, q: &str, filter: PublicFilter, sort: Option<&str>, limit: Option<u16>, cursor: Option<&str>) -> Result<PublicPage, CatalogError>;
    pub async fn suggest(&self, q: &str) -> Result<Suggestions, CatalogError>;
    pub async fn sitemap(&self) -> Result<SitemapSlugs, CatalogError>;
}
```

**Pencocokan.** Kolom turunan `name_search` (huruf kecil, NFKC) ditambahkan di produk dan kategori, lalu setiap kata harus muncul di gabungan ketiganya:

```sql
WHERE p.active AND p.price_min IS NOT NULL AND c.active AND (pa.id IS NULL OR pa.active)
  AND (p.name_search || ' ' || c.name_search || ' ' || coalesce(pa.name_search, '')) LIKE ALL ($words)
  AND ($min::bigint IS NULL AND $max::bigint IS NULL OR EXISTS (
        SELECT 1 FROM catalog_variants v WHERE v.product_id = p.id AND v.active
          AND v.price >= coalesce($min, 0) AND v.price <= coalesce($max, 9223372036854775807)))
ORDER BY CASE WHEN p.name_search LIKE $prefix THEN 2 WHEN p.name_search LIKE ALL ($words) THEN 1 ELSE 0 END DESC,
         p.created_at DESC, p.id DESC
```

Kolom turunan dijaga PostgreSQL, sehingga ganti nama kategori langsung berlaku tanpa menyelaraskan produk. Hasil percobaan pada 10.000 produk:

| Cara | Kata biasa | Cocok semua 10.000 | Cocok semua + filter harga |
|------|-----------|--------------------|----------------------------|
| `ILIKE` langsung pada nama | 11–43 ms | — | — |
| Kolom turunan huruf kecil (**dipilih**) | 4–6 ms | 5–6 ms | 16–19 ms |

Indeks trigram (`pg_trgm`) tidak memberi keuntungan berarti pada ukuran ini, sehingga tidak dipasang; itu jalur peningkatan bila katalog jauh lebih besar. Satu bahaya terlihat pada salah satu bentuk kueri yang dicoba (bukan yang dipilih): sejak eksekusi keenam pada koneksi yang sama waktunya melonjak dari sekitar 4 ms menjadi 52 ms, yang cocok dengan peralihan PostgreSQL ke rencana generik. Sebagai pencegahan, kueri pencarian dijalankan dengan `.persistent(false)` agar selalu direncanakan menurut nilainya, dan TC-167 menguji lebih dari 10 eksekusi pada koneksi yang sama.

**Kursor relevansi.** `SortKey::Relevance` (tanda `r`) memakai satu `i64`: `skor × 2^56 + mikrodetik created_at`. Mikrodetik saat ini ≈ 1,8 × 10^15 < 2^56, sehingga urutannya sama dengan (skor, waktu) dan `encode_cursor`/`decode_cursor` tidak berubah bentuk. Kursor tetap terikat pada urutan, bukan pada filter: kursor dari filter lain menghasilkan halaman yang sah tetapi bukan kelanjutannya, dan antarmuka selalu membuang kursor saat filter berubah (R3.6).

**Normalisasi** dilakukan di Rust (NFKC, huruf kecil) dan di SQL (`lower(normalize(name, NFKC))`). Perbedaan huruf eksotis antara keduanya hanya bisa membuat hasil tidak ditemukan, tidak pernah kesalahan; kesamaan untuk huruf Latin diuji (P1).

### C2. Rute publik — R4, R5, R6, R11, R12.3

| Metode dan jalur | Masukan | Keluaran |
|------------------|---------|----------|
| `GET /products` (ditambah) | + `price_min`, `price_max` | tetap |
| `GET /search` | `q` (wajib), `category`, `price_min`, `price_max`, `sort` (`relevance` bawaan, `newest`, `price_asc`, `price_desc`), `limit`, `cursor` | `PublicProductListResponse` (termasuk `in_stock`, satu panggilan `Inventory.available`) |
| `GET /search/suggestions` | `q` | `{ products: [{name, slug}] ≤ 6, categories: [{name, slug}] ≤ 3 }` |
| `GET /sitemap` | — | `{ categories: [slug], products: [slug] }`, produk ≤ 45.000 terbaru |

Semua `x-permission: public`, tanpa cookie, `Cache-Control: no-store`. `access_log` mencatat templat rute, bukan string kueri; TC-168 membuktikan kata kunci tidak masuk log.

### C3. Akses data dan kebijakan cache (`features/catalog/data.ts`) — R10

```ts
export const CATALOG_TAG = "catalog";
/** Murni: 60 detik hanya untuk halaman pertama tanpa filter harga; selain itu 0. */
export function listRevalidate(p: ListParams): 60 | 0;
export async function getCategoryTree(): Promise<CategoryTree>;
export async function getCategory(slug: string): Promise<CategoryDetail | null>;     // null = 404
export async function getProduct(slug: string): Promise<Product | null>;
export async function listProducts(p: ListParams & { category?: string }): Promise<ListResult>;
export async function searchProducts(p: ListParams & { q: string }): Promise<ListResult>;
```

Aturan yang berlaku untuk semua fungsi: 404 menjadi `null` (halaman memanggil `notFound()`), 422 kursor menjadi `{ badCursor: true }` (halaman mengalihkan), dan **selain itu melempar**. Melempar penting: bila halaman merender pesan kesalahan sebagai isi biasa, Next.js menyimpannya sebagai halaman sah selama 60 detik. Dengan melempar, versi lama dipertahankan (dibuktikan di percobaan: saat API mati, halaman tersimpan tetap 200 dan halaman baru 500).

| Halaman | Mode | Alasan |
|---------|------|--------|
| `/p/{slug}` | ISR, `revalidate = 60`, `generateStaticParams` kosong | HTML tersimpan, TTFB terendah |
| `/`, `/kategori`, `/sitemap.xml` | dinamis lewat `connection()`, datanya di-cache 60 detik | Tidak dirender saat build, karena build tidak punya API (R10.7) |
| `/c/{slug}` | dinamis (membaca `searchParams`), data halaman pertama di-cache | Filter di alamat |
| `/cari` | dinamis, tanpa cache | Kata kunci tak terbatas jumlahnya |

`next.config.ts`: `cacheMaxMemorySize: 32 MB`, `experimental.isrFlushToDisk: false` (halaman hanya di memori, R10.6), `experimental.staleTimes.static: 60` (cache navigasi peramban bawaan 5 menit terlalu lama untuk harga). Tautan Product_Card memakai `prefetch={false}` supaya membuka satu daftar tidak merender 24 halaman detail di VPS 2 vCPU.

**Mengapa 60 detik saja tidak cukup.** Next.js menyajikan versi lama lebih dulu, lalu memperbaruinya di belakang. Percobaan mengonfirmasi: pengunjung pertama setelah masa simpan habis tetap melihat data lama, berapa pun lamanya. Untuk toko yang sepi, itu bisa berarti harga kemarin. Pengosongan lewat event (C8) menutup celah ini.

### C4. List_Params (`list-params.ts`) — R3

```ts
export type ListParams = { q?: string; sort: "relevansi" | "terbaru" | "termurah" | "termahal"; min?: number; max?: number; cursor?: string };
export function parseListParams(raw: Record<string, string | string[] | undefined>, mode: "category" | "search"): ListParams;  // total
export function toHref(base: string, p: ListParams): string;            // tanpa nilai bawaan, urutan kunci tetap
export function withFilter(p: ListParams, patch: Partial<ListParams>): ListParams;   // selalu membuang cursor
export function isIndexable(p: ListParams): boolean;                    // R11.3
```

Parameter alamat: `q`, `urut`, `min`, `max`, `lanjut`. Nilai harga menerima `50000` dan `50.000`. `filter-form.tsx` adalah `<form method="get">` berisi kolom harga; urutan berupa tiga tautan. Formulir yang sama ditampilkan di sidebar kiri (≥ 1024 px) dan di `Drawer` bawah (ponsel).

### C5. Pemilihan varian (`variant-selection.ts`, `variant-picker.tsx`) — R8

```ts
export function initialVariant(variants: readonly Variant[]): Variant;                      // R8.1
export function selectValue(variants: readonly Variant[], current: Variant, option: string, value: string): Variant;   // R8.3
export function valueState(variants: readonly Variant[], current: Variant, option: string, value: string): "ada" | "habis" | "tidak-ada";
export function stockLabel(available: number): { text: string; tone: "danger" | "warning" | "neutral" };   // R7.4
```

`selectValue` memilih dari varian yang memuat `option = value` dengan kunci urut: jumlah pilihan lain yang sama dengan `current` (terbanyak), stok ada, lalu posisi. Variant_Picker memakai `<input type="radio">` asli dalam `<fieldset>`, sehingga perilaku panah dan pembaca layar datang dari peramban. Harga dan stok berada dalam `aria-live="polite"`.

`lib/store/selected-variant.tsx` menyediakan `SelectedVariantProvider` dan `useSelectedVariant()`. Letaknya di `lib` karena fitur tidak boleh saling impor: tombol dari `features/cart` (SPEC-020) membacanya dan dipasang halaman lewat properti `actions` milik `ProductView`. Selama `actions` kosong, tempat tombol tidak dirender.

### C6. Kolom pencarian dan Shell — R1, R6

`search-box.tsx` adalah formulir GET ke `/cari` yang ditingkatkan menjadi combobox setelah JavaScript aktif: jeda 250 ms, `AbortController`, dan nomor urut permintaan agar jawaban terlambat diabaikan. Daftar saran dimuat malas saat kolom difokus sehingga tidak menambah JavaScript awal. Permintaan lewat klien bertipe di `lib/api`.

Navigasi membaca satu daftar `STORE_NAV` dengan penanda `available`, mengikuti pola `NAV` admin. `/keranjang` dan `/akun` diberi `available: false`; SPEC-020 dan SPEC-030 cukup membaliknya.

### C7. Gambar (`next.config.ts`) — R9

```ts
images: {
  formats: ["image/webp"],
  localPatterns: [{ pathname: "/api/v1/media/images/**", search: "" }],
  qualities: [75], deviceSizes: [640, 750, 828, 1080, 1200], imageSizes: [96, 160, 256, 384],
  minimumCacheTTL: 31_536_000, maximumDiskCacheSize: 500_000_000,
}
```

Pengoptimal Next.js mengambil gambar lewat router Next.js sendiri, bukan lewat Caddy. Karena itu `rewrites` untuk `/api/v1/media/images/:path*` diaktifkan di **semua** lingkungan; tanpa ini semua gambar gagal di produksi. Percobaan membuktikan jalur ini bekerja dan jalur lain ditolak 400. Permintaan langsung peramban ke `/api/v1/*` di produksi tetap dilayani Caddy.

Hanya WebP yang dipakai, bukan AVIF: menurut dokumentasi Next.js, AVIF sekitar 20 % lebih kecil tetapi 50 % lebih lama disandikan dan menggandakan isi cache, beban yang terasa di 2 vCPU. Gambar utama detail dan baris pertama kartu memakai `preload`/`fetchPriority="high"`; sisanya malas.

### C8. Penyegaran cache — R10.2 sampai R10.4

**Next.js:** `POST /internal/revalidate` dengan `Authorization: Bearer <REVALIDATE_SECRET>`. Benar → `revalidateTag("catalog", { expire: 0 })` dan 204; salah atau kosong → 401. Badan diabaikan. `expire: 0` membuat kunjungan berikutnya menunggu data baru, bukan melihat versi lama sekali lagi. Caddy memblokir `/internal/*` dari luar (catatan SPEC-040 yang sudah ada, diperluas ke Next.js).

**Worker:** `CacheRefresher` mengimplementasikan `EventConsumer` (nama `cache_refresher`) untuk `ProdukDiubah`, `KategoriDiubah`, `StokDiubah`, dan `StokMenipis` versi 1, dan didaftarkan di `jobs::consumers()`.

| Jawaban Next.js | Hasil |
|-----------------|-------|
| 204 | sukses |
| koneksi ditolak | sukses: proses mati berarti cache memorinya kosong |
| 401, 5xx, atau lewat 3 detik | gagal, dicoba lagi oleh outbox |

Klien HTTP memakai `hyper` dan `hyper-util` yang sudah ada di `Cargo.lock` (HTTP/1 loopback, tanpa TLS), tanpa dependensi besar baru.

Reservasi stok tidak menulis `StokDiubah` (SPEC-012). Selama belum ada checkout hal ini tidak berpengaruh; SPEC-022 dan SPEC-023 menambahkan `PesananDibuat` dan `PesananDibatalkan` ke daftar langganan (dicatat di indeks).

### C9. SEO (`structured-data.ts`, `sitemap.ts`, `robots.ts`) — R11

`productJsonLd(product, origin)` dan `breadcrumbJsonLd(...)` murni. `serializeJsonLd(value)` mengganti `<`, `>`, `&`, U+2028, dan U+2029 dengan escape `\uXXXX`, dan menjadi satu-satunya tempat `dangerouslySetInnerHTML` (ditegakkan ESLint). Harga memakai `Offer` untuk satu harga dan `AggregateOffer` untuk rentang. Deskripsi meta memakai 160 karakter pertama deskripsi produk.

### C10. Header keamanan toko — R12

`headers()` di `next.config.ts` untuk semua jalur selain `/admin`, sehingga bisa diuji di sini dan tidak bergantung pada Caddy:

`default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'self'; frame-ancestors 'none'; form-action 'self'`

`'unsafe-inline'` diperlukan karena Next.js menyisipkan data halaman sebagai skrip sebaris, dan halaman yang tersimpan di cache tidak bisa membawa nonce per permintaan. Risikonya dibatasi oleh React yang meng-escape semua teks, tidak adanya HTML dari pengguna, dan tidak adanya sesi admin yang bisa dibaca skrip (cookie `HttpOnly`). Panel admin tetap memakai nonce.

### C11. Gerbang kinerja — R14

- **Data:** `tools/perf/seed.sql` membuat 10.000 produk (5 varian) dengan `generate_series`; `seed-images.mjs` mengunggah gambar contoh lewat API admin untuk produk di halaman yang diukur.
- **Lighthouse:** `lighthouse.mjs` menjalankan 3 pengukuran per halaman setelah satu kunjungan pemanasan, mengambil median. Skor dinilai pada profil bawaan ponsel ("slow 4G"). LCP dinilai pada profil "4G": RTT 70 ms, 9 Mbps, CPU diperlambat 4×.
- **JavaScript:** `report-js-size.mjs` diperluas ke semua halaman toko dari HTML yang disajikan, tidak menghitung skrip `noModule`, dan gagal di atas 170 KB.
- **k6:** `k6-catalog.js` terhadap API build rilis.

Angka awal dari prototipe halaman detail dengan satu gambar besar:

| Ukuran | Hasil |
|--------|-------|
| Skor Performance (slow 4G) | 99 |
| LCP slow 4G / 4G | 1,7 dtk / 0,7 dtk |
| JavaScript awal beranda **saat ini** (belum ada fitur) | 148,6 KB gzip; kerangka React dan Next.js saja ≈ 129 KB |

Artinya batas Q-06 (< 120 KB) sudah terlampaui oleh kerangka itu sendiri sebelum fitur apa pun ditulis; lihat Keputusan terbuka 6.

## Data Models

Migrasi `<stempel>_catalog_add_search_columns.sql`, hanya menambah:

```sql
ALTER TABLE catalog_products
    ADD COLUMN name_search text GENERATED ALWAYS AS (lower(normalize(name, NFKC))) STORED;
ALTER TABLE catalog_categories
    ADD COLUMN name_search text GENERATED ALWAYS AS (lower(normalize(name, NFKC))) STORED;
```

Penambahan kolom turunan menulis ulang tabel sambil menguncinya; pada 10.000 baris ini di bawah satu detik. Filter harga memakai indeks `catalog_variants_product_idx` yang sudah ada. Kolom baru tidak pernah muncul di API.

Variabel lingkungan baru: `REVALIDATE_SECRET` (web dan worker, minimal 32 karakter, wajib) dan `WEB_INTERNAL_URL` (worker, bawaan `http://127.0.0.1:3000`, hanya loopback). Keduanya divalidasi saat start tanpa mencetak nilai.

## Correctness Properties

- **P1 — Pencocokan (R5.2, R5.3, R4.1):** Untuk setiap himpunan produk, kategori, dan kata kunci acak (termasuk `%`, `_`, `\`, huruf besar, spasi ganda), hasil SQL sama dengan model rujukan di memori: produk tampil yang semua katanya terkandung di nama atau kategori, dan punya varian aktif dalam rentang harga.
- **P2 — Paginasi (R4.3, R5.4):** Untuk setiap data, filter, urutan, dan `limit`, menggabungkan semua halaman menghasilkan daftar yang sama dengan daftar tanpa paginasi: tanpa duplikat, tanpa celah, terurut.
- **P3 — Kursor relevansi (R5.4):** Untuk setiap skor 0–2 dan waktu 2000–2200, penyandian ke `i64` mempertahankan urutan (skor, waktu) dan dapat dibaca kembali tanpa kehilangan.
- **P4 — `SearchQuery::parse` total (R5.2):** Untuk setiap string, hasilnya query sah (1–8 kata unik, tanpa spasi) atau kesalahan pada `q`; menormalisasi dua kali sama dengan sekali.
- **P5 — List_Params (R3.2, R3.4, R3.6):** Untuk setiap masukan alamat, `parseListParams` tidak melempar dan `min ≤ max`; `parse(toHref(p)) = p`; `withFilter` tidak pernah menghasilkan kursor.
- **P6 — Pemilihan varian (R8.1, R8.3, R8.4):** Untuk setiap himpunan varian dan nilai yang ada, `selectValue` mengembalikan varian dari himpunan itu yang memuat nilai yang dipilih; bila kombinasi persis ada, itulah hasilnya; `initialVariant` berstok bila ada satu pun yang berstok.
- **P7 — Data terstruktur (R11.2, R12.2):** Untuk setiap teks (termasuk `</script>`, `<!--`), `serializeJsonLd` tidak memuat `<`, dan `JSON.parse` hasilnya sama dengan masukan.
- **P8 — Kebijakan cache (R10.1):** `listRevalidate(p) = 60` ⇔ tanpa `q`, `min`, `max`, dan `cursor`.
- **P9 — Pengosongan cache (R10.3):** Untuk setiap header `Authorization` selain yang tepat benar, jawabannya 401 dan `revalidateTag` tidak dipanggil.

## Error Handling

| Situasi | Perilaku | Sumber |
|---------|----------|--------|
| Slug tidak ada atau tidak tampil | 404 dengan halaman toko dan kolom cari | R2.2, R7.3 |
| Parameter alamat tidak sah | Diabaikan; halaman tetap 200 | R3.4 |
| Kursor ditolak API | Pengalihan ke halaman pertama dengan filter sama | R3.5 |
| API gagal, versi tersimpan ada | Versi terakhir tetap disajikan | R10.5 |
| API gagal, belum tersimpan | `error.tsx` dengan **Coba lagi**, status 500, tidak di-cache | R10.5 |
| Saran gagal atau lambat | Diam; formulir tetap bisa dikirim | R6.4 |
| Gambar gagal dimuat | Gambar pengganti dengan ukuran sama | R2.4 |
| Next.js tidak menjawab saat event diproses | Lihat tabel C8; Consumer lain tidak terpengaruh | R10.4 |
| `REVALIDATE_SECRET` kosong atau pendek | Web dan worker berhenti saat start dengan pesan jelas | — |

## Testing Strategy

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-162 | P4, P3: `SearchQuery`, `PriceRange`, skor dan kursor relevansi | Unit (PBT) | R4.2, R5.2, R5.4 |
| TC-163 | P1: pencarian dan filter harga dibanding model rujukan; kategori diganti nama langsung berlaku | Integrasi (PBT) | R4.1, R5.1, R5.3 |
| TC-164 | P2: paginasi untuk semua urutan dan filter | Integrasi (PBT) | R4.3, R5.4 |
| TC-165 | Rute `/search`, `/search/suggestions`, `/sitemap`, `/products` berfilter: bentuk, 422 per kolom, tanpa cookie dan data internal | Integrasi | R4, R5, R6.1, R11.5, R12.3 |
| TC-166 | OpenAPI, Doc_Lint, klien TypeScript, uji arsitektur, `gate-migrations` | CI | R4, R5, R12.3 |
| TC-167 | Kueri pencarian terburuk pada 10.000 produk, > 10 eksekusi per koneksi | Kinerja | R14.5 |
| TC-168 | Kata kunci tidak muncul di log API | Integrasi | R5.7 |
| TC-169 | P5, P8: List_Params dan kebijakan cache | Unit (PBT) | R3.2, R3.4, R3.6, R10.1 |
| TC-170 | P6: pemilihan varian, label stok | Unit (PBT) | R7.4, R8 |
| TC-171 | P7: data terstruktur, metadata, `noindex`, sitemap, robots | Unit (PBT) | R11, R12.2 |
| TC-172 | Komponen: kartu, grid, galeri, Variant_Picker, kolom cari (balapan jawaban, papan ketik), keadaan kosong; axe | Komponen | R1, R2, R5.5, R5.6, R6, R7, R8 |
| TC-173 | P9: `/internal/revalidate`; `CacheRefresher` untuk setiap jawaban di C8 | Unit + integrasi | R10.3, R10.4 |
| TC-174 | E2E kesegaran: ubah harga, stok, dan slug lewat API admin → halaman berubah ≤ 5 detik, termasuk halaman yang sebelumnya 404 | E2E | R10.2 |
| TC-175 | E2E ketahanan: API dimatikan → halaman tersimpan tetap tampil, halaman baru menampilkan **Coba lagi**, pulih setelah API hidup; build tanpa API; banyak slug acak tidak menambah berkas di disk | E2E | R10.5, R10.6, R10.7 |
| TC-176 | E2E gambar lewat `next/image` di mode produksi; sumber lain 400; HTML tanpa alamat internal | E2E | R9 |
| TC-177 | E2E tanpa JavaScript: menjelajah, filter, cari, halaman berikutnya, detail | E2E | R3.3, R8.6 |
| TC-178 | E2E 6 lebar layar, axe, tanpa gulir horizontal, alur papan ketik | E2E | R2.5, R7.5, R13 |
| TC-179 | Header keamanan dan CSP toko; admin tetap bernonce; tidak ada pelanggaran CSP di konsol | E2E | R12.1, R12.4 |
| TC-180 | `gate-lighthouse-bundle`: skor, CLS, LCP, ukuran JavaScript | CI | R14.1–R14.3 |
| TC-181 | `gate-k6`: 50 permintaan/detik selama 30 detik | CI | R14.4 |
| TC-182 | Cakupan dan skor mutasi `domain/search.rs` ≥ 90 % | CI | R14.6 |

**TC-001** (buka kategori, cari, filter harga) dan **TC-002** (pilih varian) dari rencana uji dipenuhi langsung sebagai E2E di spec ini. **TC-023** dipenuhi untuk beranda, kategori, dan produk; checkout menyusul di SPEC-022. Penyiapan data E2E memakai API admin lewat `provisionOwner` yang sudah ada.

## Keputusan terbuka

1. **Cara mencari.** Usulan: setiap kata harus muncul di nama produk atau kategorinya, langsung di PostgreSQL tanpa ekstensi (4–6 ms pada 10.000 produk). Belum ada toleransi salah ketik. Alternatif: tambah `pg_trgm` agar "kemja" menemukan "kemeja", dengan kerja dan penyetelan tambahan.
2. **Pindah halaman daftar.** Usulan: tautan "Halaman berikutnya" (alamat bisa dibagikan, tombol Kembali tepat ke posisi semula, tanpa JavaScript). Alternatif: tombol "Muat lagi" yang menambah produk di halaman yang sama.
3. **Kesegaran harga dan stok.** Usulan: cache 60 detik **ditambah** pengosongan otomatis saat produk, kategori, atau stok berubah. Alternatif: hanya 60 detik; lebih sederhana, tetapi pengunjung pertama setelah toko sepi bisa melihat harga lama.
4. **Tombol yang belum berfungsi.** Usulan: "Beli sekarang", "+ Keranjang", serta menu Keranjang dan Akun disembunyikan sampai spec-nya jadi. Alternatif: tampil tetapi nonaktif dengan keterangan "Segera hadir".
5. **Isi beranda.** Usulan: kategori dan 10 produk terbaru; banner dan produk unggulan menyusul di SPEC-033 karena butuh pengaturan toko.
6. **Batas JavaScript (Q-06).** Usulan: ubah dari 120 KB menjadi **170 KB** gzip. Beranda kosong saat ini sudah 148,6 KB, dan kerangka Next.js saja ≈ 129 KB, jadi 120 KB tidak bisa dicapai tanpa mengganti kerangka. Skor Performance prototipe tetap 99.
7. **Cara mengukur LCP < 1,2 detik (Q-03).** Usulan: gerbang memakai profil 4G (9 Mbps, RTT 70 ms; prototipe 0,7 detik), sedangkan profil bawaan Lighthouse "slow 4G" (prototipe 1,7 detik) hanya dilaporkan. Skor ≥ 95 tetap diukur pada profil bawaan.
8. **CSP halaman toko.** Usulan: CSP statis yang mengizinkan skrip sebaris, agar halaman tetap bisa di-cache; admin tetap ketat. Alternatif: nonce di semua halaman toko, lebih ketat tetapi setiap kunjungan harus dirender ulang.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-25 | Dibuat | Neppo, Claude |
