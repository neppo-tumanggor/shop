# Design Document — SPEC-011 Produk, Varian, dan Gambar

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | 2026-12-21 | Neppo, Claude | Ditinjau |

## Overview

Spec ini memakai pola `domain-catalog` yang ditetapkan SPEC-010 (domain murni → rencana → use case dengan kunci penasihat → event outbox), dengan satu perbedaan penting: **Product adalah agregat yang ditulis utuh**. Produk, varian, dan daftar gambarnya diubah dalam satu permintaan dan satu transaksi, sehingga fungsi murni `plan_*` menerima keadaan lama dan masukan baru lalu menghasilkan rencana tulis dan event. Ini juga yang membuat tugas admin baru (produk + varian + foto) selesai dalam satu kirim (Q-12).

Lima keputusan desain:

1. **Agregat utuh, bukan endpoint per varian.** `POST` dan `PATCH` menerima seluruh daftar varian dan gambar (semantik "daftar lengkap" untuk bagian yang disertakan). Aturan lintas-varian (opsi seragam, kombinasi unik, minimal satu, harga ringkasan) menjadi satu fungsi murni yang mudah diuji properti.
2. **Pilihan varian sebagai peta nama → nilai per varian.** Tidak ada tabel definisi opsi. Himpunan nama pilihan diwajibkan sama antarvarian satu produk dan kombinasi nilai unik, jadi bentuk datanya cukup `jsonb` per varian (maksimal 3 pasangan). Ini menghindari sinkronisasi dua tabel dan membuat rename opsi sama dengan menulis ulang daftar varian.
3. **Harga ringkasan didenormalisasi** (`price_min`, `price_max` di tabel produk), dihitung di fungsi murni dan ditulis dalam transaksi yang sama. Daftar toko dan pengurutan harga tidak perlu join atau agregasi, dan paginasi kursor menjadi indeks sederhana.
4. **Gambar: validasi di batas, proses ulang selalu, simpan di luar folder web.** Tipe ditentukan dari byte, dimensi dibaca dari header sebelum mendekode, keluaran selalu hasil sandi ulang (metadata hilang), nama acak. Pemrosesan serial (satu sekaligus) menjaga RAM puncak (Q-08). Berkas dan baris basis data direkonsiliasi oleh pembersihan berkala, bukan penghapusan berkas di dalam transaksi.
5. **Satu kunci penasihat untuk semua penulisan produk**, seperti kategori. Penulisan produk hanya dilakukan admin dan jarang; kunci membuat pembuatan slug dan SKU unik bebas balapan dan tanpa deadlock. Indeks unik tetap pengaman kedua.

Memenuhi Requirement 1–15.

## Architecture

```
backend/crates/file-store/src/                 # BARU: infrastruktur, hanya bergantung pada shared-kernel
├── lib.rs                      # trait FileStore, FileKey, FileMeta, FileStoreError            (R1.2)
├── local.rs                    # LocalFileStore: tulis atomik (tmp + rename), izin 0640, tanpa penelusuran jalur
└── memory.rs                   # MemoryFileStore untuk uji

backend/crates/domain-catalog/src/
├── domain/
│   ├── product.rs              # Product, NewProduct, ProductPatch, validasi nama/deskripsi     (R2)
│   ├── variant.rs              # Variant, VariantInput, Options, label, SKU, validate_variants  (R4, R5)
│   ├── product_slug.rs         # memakai slugify dari slug.rs; unique_slug; default `produk`    (R3)
│   ├── image.rs                # inspect_image (byte→ImageInfo), process_image (byte→byte), plan gambar (R6, R7)
│   ├── product_plan.rs         # plan_create_product, plan_update_product, plan_delete_product   (R9, R10)
│   ├── listing.rs              # Cursor, SortKey, visibilitas publik, kartu dan detail publik   (R12)
│   └── events.rs               # + ProdukDiubah (payload, diff varian)                          (R13)
├── application/
│   ├── products.rs             # Products: list, get, create, update, delete, public_list, public_by_slug
│   └── images.rs               # Images: upload, get_staged, serve, gc
└── infrastructure/
    ├── product_repo.rs         # SQLx: kunci penasihat, muat/tulis agregat, kueri daftar, pemetaan pelanggaran
    └── image_repo.rs           # SQLx: baris gambar, pelampiran, daftar berkas yatim

backend/crates/app-api/src/routes/
├── admin_products.rs           # /admin/products (admin_route)
├── admin_uploads.rs            # /admin/uploads/images (multipart, batas badan sendiri)
├── catalog_products_public.rs  # /products, /products/{slug}
└── media.rs                    # /media/images/{id}
backend/crates/app-worker/src/jobs/image_gc.rs   # pembersihan berkala (R7.6)
backend/migrations/<stempel>_catalog_create_products.sql
```

`file-store` ada sebagai crate sendiri karena dipakai dua konteks (Katalog dan nanti Pembayaran untuk bukti transfer, SPEC-024), sedangkan konteks tidak boleh saling bergantung (`context-map.md` 5). Pola dan tempatnya setara `secret-box` (ADR-015). ADR-017 mencatat keputusan ini.

### Alur tulis produk

`begin` → `pg_advisory_xact_lock(hashtext('catalog_products'))` → muat Product lama (bila ada) beserta Variant dan gambarnya, kumpulan slug dan SKU yang relevan (`slug LIKE base%`, `sku LIKE base%`), Staged_Image yang disebut, dan keberadaan Category → fungsi murni memutuskan dan menghasilkan `ProductPlan` → `apply` (upsert produk, sinkron varian, sinkron gambar) → `write_event` → `commit`. Kunci diambil sebelum membaca keadaan yang dipakai memutuskan, sama seperti `Categories`.

### Alur unggah gambar

```
multipart → baca ≤ 5 MB (stream, hentikan di 5 MB + 1 → 413)
          → semafor(1) dengan batas tunggu 10 dtk (kalau habis → 503)
          → spawn_blocking: inspect_image (tipe dari byte, dimensi dari header) → process_image (decode, orientasi EXIF, kecilkan ≤ 2000 px, sandi ulang)
          → FileStore.put(key = <ImageId>.<jpg|png>)
          → INSERT catalog_images (product_id NULL)      # bila INSERT gagal, hapus berkas (upaya terbaik; sisa dibersihkan GC)
          → 201 { id, url, width, height, bytes, content_type }
```

### Alur baca publik

Daftar: satu `SELECT` pada `catalog_products` berindeks, dengan `JOIN` kategori untuk visibilitas, `LIMIT limit + 1`, kursor keyset; gambar utama diambil dengan satu kueri `WHERE product_id = ANY($1) AND position = 0`. Detail: tiga kueri (produk + kategori, varian aktif, gambar). Tidak ada N+1.

## Components and Interfaces

### C1. Domain murni — R2, R3, R4, R5

```rust
pub struct Product {
    pub id: ProductId, pub category_id: CategoryId,
    pub name: String, pub slug: String, pub description: Option<String>,
    pub active: bool,
    pub price_min: Option<Rupiah>, pub price_max: Option<Rupiah>,     // turunan
    pub variants: Vec<Variant>,                                       // terurut menurut position
    pub images: Vec<ProductImage>,                                    // terurut menurut position
    pub created_at: Timestamp, pub updated_at: Timestamp,
}
pub struct Variant {
    pub id: VariantId, pub sku: String, pub options: Options,        // Options = Vec<(String, String)> terurut menurut nama pilihan pertama kali muncul
    pub label: String, pub price: Rupiah, pub weight_gram: u32,
    pub active: bool, pub position: i32,
    pub created_at: Timestamp, pub updated_at: Timestamp,
}
pub struct ProductImage { pub id: ImageId, pub alt: Option<String>, pub position: i32, pub width: u32, pub height: u32, pub content_type: ImageType }

pub struct NewProduct { pub name: String, pub category_id: CategoryId, pub slug: Option<String>, pub description: Option<String>, pub active: bool, pub variants: Vec<VariantInput>, pub images: Vec<ImageRef> }
pub struct ProductPatch {
    pub name: Option<String>, pub category_id: Option<CategoryId>, pub slug: Option<String>,
    pub description: Option<Option<String>>, pub active: Option<bool>,
    pub variants: Option<Vec<VariantInput>>,           // daftar lengkap (R9.3)
    pub images: Option<Vec<ImageRef>>,                 // daftar lengkap (R9.4)
}
pub struct VariantInput { pub id: Option<VariantId>, pub sku: Option<String>, pub options: Options, pub price: Rupiah, pub weight_gram: u32, pub active: bool }
pub struct ImageRef { pub id: ImageId, pub alt: Option<String> }
```

Fungsi murni inti:

```rust
pub fn normalize_product_name(raw: &str) -> Result<String, ValidationError>;          // 1–120
pub fn normalize_product_description(raw: &str) -> Result<String, ValidationError>;   // ≤ 5000
pub fn normalize_sku(raw: &str) -> Result<String, ValidationError>;                   // trim, huruf besar, pola R4.6
pub fn generate_sku(product_slug: &str, taken: &HashSet<String>) -> String;           // R4.7
pub fn variant_label(options: &Options) -> String;                                    // R4.9
pub fn validate_variants(inputs: &[VariantInput]) -> Result<(), Vec<FieldError>>;     // R4.1–R4.5, jalur `variants[i].…`
pub fn price_range(variants: &[Variant]) -> (Option<Rupiah>, Option<Rupiah>);         // R5.1
pub fn is_visible(product: &Product, category_chain_active: bool) -> bool;            // R12.7
```

`validate_variants` mengumpulkan **semua** kesalahan (bukan berhenti di yang pertama) dan mengembalikan `FieldError { path: "variants[2].price", message }` sehingga layar admin bisa menandai banyak sel sekaligus (SPEC-005 mendukung `details` berisi daftar). `Options` menyimpan pasangan dalam urutan yang diberikan; perbandingan nama dan kombinasi memakai bentuk kanonik (NFC, huruf kecil, terurut menurut nama) sehingga `{Ukuran: M, Warna: Hitam}` dan `{warna: hitam, ukuran: m}` dianggap sama.

**Rencana (`product_plan.rs`):**

```rust
pub struct ProductState { pub product: Option<Product> /* None untuk create */, pub taken_slugs: HashSet<String>, pub taken_skus: HashMap<String, VariantId>, pub category_exists: bool, pub staged: HashMap<ImageId, StagedImage>, pub attached_elsewhere: HashSet<ImageId> }
pub struct ProductPlan { pub product: Product, pub variants_upsert: Vec<Variant>, pub variants_delete: Vec<VariantId>, pub images_attach: Vec<(ImageId, i32, Option<String>)>, pub images_detach: Vec<ImageId>, pub event: Option<ProductEvent> }

pub fn plan_create_product(state: &ProductState, input: NewProduct, id: ProductId, new_ids: impl FnMut() -> VariantId, now: Timestamp) -> Result<ProductPlan, ProductError>;
pub fn plan_update_product(state: &ProductState, patch: ProductPatch, new_ids: impl FnMut() -> VariantId, now: Timestamp) -> Result<ProductPlan, ProductError>;
pub fn plan_delete_product(state: &ProductState) -> Result<ProductPlan, ProductError>;
```

Aturan inti:

- **Slug dan SKU:** slug produk eksplisit yang bentrok → `SlugTaken`; otomatis → `unique_slug`. SKU eksplisit yang bentrok dengan Variant **lain** → `SkuTaken(daftar)`; SKU Variant sendiri (id sama) tidak dianggap bentrok. SKU kosong untuk varian baru → `generate_sku`; untuk varian lama dipertahankan.
- **Daftar lengkap varian:** cocokkan menurut `id`; `id` asing → `VariantNotOwned`. Varian lama yang tidak disebut masuk `variants_delete`. `position` diisi menurut urutan input.
- **Tanpa perubahan:** setelah normalisasi, jika produk, varian, dan gambar akhir identik dengan awal, hasilnya `ProductPlan` kosong tanpa event dan tanpa `updated_at` baru (R9.9). `updated_at` Variant hanya berubah pada varian yang berubah.
- **Harga ringkasan:** dihitung dari varian akhir dengan `price_range`.
- **Gambar:** `ImageRef` harus ada di `staged` atau sudah terlampir ke produk ini; id yang terlampir ke produk lain (`attached_elsewhere`), ganda, atau lebih dari 10 → `ImagesInvalid`. Gambar lama yang tidak disebut masuk `images_detach`.

**Kursor dan daftar publik (`listing.rs`):**

```rust
pub enum SortKey { Newest, PriceAsc, PriceDesc }
pub struct Cursor { /* sort, kunci urut (created_at | price_min), id */ }
pub fn encode_cursor(c: &Cursor) -> String;                 // base64url(JSON) + versi
pub fn decode_cursor(raw: &str, sort: SortKey) -> Result<Cursor, ValidationError>;
```

Kursor membawa jenis urutan; kursor milik urutan lain ditolak 422. Kunci urut `price_min` tidak pernah `NULL` di daftar publik karena Visible_Product wajib punya Variant aktif.

### C2. Gambar murni — R6, R7

```rust
pub enum ImageType { Jpeg, Png, Webp }
pub struct ImageInfo { pub kind: ImageType, pub width: u32, pub height: u32, pub has_alpha: bool }
pub struct ProcessedImage { pub bytes: Vec<u8>, pub width: u32, pub height: u32, pub content_type: &'static str /* image/jpeg | image/png */, pub ext: &'static str }

pub fn inspect_image(bytes: &[u8]) -> Result<ImageInfo, ImageError>;      // tipe dari byte awal; dimensi dari header; tolak > 4000 px sisi atau > 12 MP
pub fn process_image(bytes: &[u8]) -> Result<ProcessedImage, ImageError>; // decode, orientasi EXIF, kecilkan ≤ 2000 px, sandi ulang
```

Implementasi memakai crate `image` (fitur dibatasi `jpeg`, `png`, `webp`; tanpa `gif`, `avif`, `tiff`, dan lain-lain, menutup permukaan serangan) dengan `Limits` (`max_image_width/height`, `max_alloc`) sebagai sabuk kedua, dan `kamadak-exif` hanya untuk membaca orientasi. Sandi ulang tidak menyalin chunk tambahan sehingga EXIF, XMP, ICC, dan komentar hilang. `has_alpha` memilih PNG; selain itu JPEG q85. Gambar dengan alpha yang seluruhnya buram tetap PNG (sederhana dan deterministik). Versi dependensi dikonfirmasi saat implementasi dan harus lolos `cargo deny`.

Anggaran RAM: 12 MP × 4 byte = 48 MB untuk satu bitmap RGBA; proses butuh bitmap sumber dan hasil kecil, jadi puncak sekitar 50–60 MB di atas dasar. Dengan semafor 1 hanya satu puncak sekaligus. Ini mendekati anggaran puncak 80 MB (Q-08) bila bertepatan dengan beban baca; karena itu batas 12 MP adalah keputusan terbuka nomor 3 dan diukur (R15.7, tugas 22).

### C3. `file-store` — R1.2, R6.6

```rust
#[async_trait]   // atau fungsi async dalam trait bila dukungan toolchain memadai
pub trait FileStore: Send + Sync {
    async fn put(&self, key: &FileKey, bytes: Bytes) -> Result<(), FileStoreError>;       // atomik
    async fn get(&self, key: &FileKey) -> Result<Bytes, FileStoreError>;
    async fn delete(&self, key: &FileKey) -> Result<(), FileStoreError>;                  // idempoten
    async fn list(&self, prefix: &str) -> Result<Vec<FileMeta>, FileStoreError>;          // key, ukuran, modified_at
}
pub struct FileKey(String);   // dibangun lewat FileKey::new("catalog/images/<uuid>.jpg"); menolak "..", "/" di awal, "\", NUL
```

`LocalFileStore::new(root)` memakai `FILE_STORE_ROOT` (bawaan `/var/lib/shop/files`); `put` menulis ke berkas sementara di folder yang sama lalu `rename` (atomik), izin `0640`, pemilik pengguna layanan. `FileKey` tidak mungkin keluar dari root (tidak ada `..`, tidak ada tautan simbolik yang diikuti). API membaca `FILE_STORE_ROOT` di `main.rs`; jika tidak ada, folder dibuat saat start dan kegagalan menulis membuat `/api/v1/ready` gagal.

### C4. Aplikasi — R9, R10, R12

```rust
pub struct Products { pool: PgPool, clock: Arc<dyn Clock>, files: Arc<dyn FileStore> }
impl Products {
    pub async fn list(&self, filter: AdminProductFilter, page: Page) -> Result<ProductPage, CatalogError>;
    pub async fn get(&self, id: ProductId) -> Result<AdminProduct, CatalogError>;
    pub async fn create(&self, actor: AdminUserId, input: NewProduct) -> Result<AdminProduct, CatalogError>;
    pub async fn update(&self, actor: AdminUserId, id: ProductId, patch: ProductPatch) -> Result<AdminProduct, CatalogError>;
    pub async fn delete(&self, actor: AdminUserId, id: ProductId) -> Result<(), CatalogError>;
    pub async fn public_list(&self, q: PublicListQuery) -> Result<PublicPage, CatalogError>;
    pub async fn public_by_slug(&self, slug: &str) -> Result<PublicProduct, CatalogError>;
}
pub struct Images { /* pool, clock, files, semaphore */ }
impl Images {
    pub async fn upload(&self, actor: AdminUserId, bytes: Bytes) -> Result<StagedImage, CatalogError>;
    pub async fn staged(&self, id: ImageId) -> Result<(ImageMeta, Bytes), CatalogError>;
    pub async fn serve(&self, id: ImageId) -> Result<(ImageMeta, Bytes), CatalogError>;      // hanya yang terlampir
    pub async fn gc(&self) -> Result<GcReport, CatalogError>;
}
```

`Catalog` (pembungkus dari SPEC-010) menambah bidang `products: Products` dan `images: Images`. `app-worker` memanggil `catalog.images.gc()` dari pekerjaan `image_gc` di bawah supervisor (ADR-014) tiap 1 jam; kegagalan satu putaran tidak menghentikan pekerja.

**Pemetaan pelanggaran batasan** (`product_repo.rs`): `23505` pada indeks slug produk → `SlugTaken`; pada indeks SKU → `SkuTaken`; pada indeks kombinasi opsi → `VariantsInvalid`; `23503` pada kolom `category_id` saat insert/update → `CategoryMissing` (422); `23503` saat menghapus kategori (di `category_repo.rs`, sudah dipetakan SPEC-010) → `CATEGORY_NOT_EMPTY`.

`CatalogError` ditambah `ProductSlugTaken`, `SkuTaken(Vec<String>)`, `ProductInvalid(Vec<FieldError>)`, `ImageInvalid(reason)`, `ImageBusy`; katalog pesan Indonesia di `app-api/errors/catalog.rs`:

| Kode | Status | Pesan |
|------|--------|-------|
| `PRODUCT_SLUG_TAKEN` | 409 | "Alamat (slug) itu sudah dipakai produk lain." |
| `SKU_TAKEN` | 409 | "SKU sudah dipakai varian lain: {daftar}." |
| `IMAGE_INVALID` | 422 | "Berkas bukan gambar JPEG, PNG, atau WebP yang sah, atau ukurannya melebihi batas (maksimal 4.000 piksel per sisi dan 12 juta piksel)." |
| `SERVICE_UNAVAILABLE` (bawaan SPEC-005) | 503 | pesan bawaan; dipakai bila antrean pemrosesan gambar penuh |
| `PAYLOAD_TOO_LARGE` (bawaan) | 413 | gambar melebihi 5 MB |

### C5. Rute — R8, R11, R12

Admin (`admin_route`):

| Metode dan jalur | Izin | Masukan | Keluaran |
|------------------|------|---------|----------|
| `GET /admin/products` | `ProductsRead` | `q`, `category_id`, `active`, `limit`, `cursor` | `{ items: [AdminProductSummary], next_cursor }` |
| `GET /admin/products/{id}` | `ProductsRead` | — | `AdminProduct` |
| `POST /admin/products` | `ProductsWrite` | `CreateProductRequest` | 201 `AdminProduct` + `Location` |
| `PATCH /admin/products/{id}` | `ProductsWrite` | `UpdateProductRequest` | 200 `AdminProduct` |
| `DELETE /admin/products/{id}` | `ProductsWrite` | — | 204 |
| `POST /admin/uploads/images` | `ProductsWrite` | `multipart/form-data`, bagian `file` | 201 `StagedImage` |
| `GET /admin/uploads/images/{id}` | `ProductsRead` | — | berkas gambar (Staged_Image) |

`AdminProductSummary { id, name, slug, category_id, active, price_min, price_max, variant_count, image (utama) , updated_at }`. `AdminProduct` menambah `description`, `variants[]`, `images[]`, `created_at`. `UpdateProductRequest` memakai pola `Option<Option<T>>` untuk `description` seperti SPEC-010. Daftar admin memakai kursor keyset `(updated_at desc, id desc)`; pencarian `q` memakai `ILIKE` dengan karakter khusus di-escape pada nama atau SKU (cukup untuk ribuan produk; pencarian tingkat lanjut di SPEC-013).

Rute unggahan memasang lapisan batas badan sendiri (`DefaultBodyLimit` sekitar 5 MB + 64 KB) hanya pada rute itu; batas global SPEC-005 tidak dilonggarkan. Ekstraktor multipart membaca bagian `file` sebagai aliran dan berhenti begitu melewati 5 MB.

Publik (`x-permission: public`):

| Metode dan jalur | Keluaran |
|------------------|----------|
| `GET /products` | `{ items: [PublicProductCard], next_cursor }`; `category`, `sort`, `limit`, `cursor` |
| `GET /products/{slug}` | `PublicProduct` atau 404 |
| `GET /media/images/{id}` | berkas gambar dengan `Cache-Control: public, max-age=31536000, immutable`, `ETag`, `X-Content-Type-Options: nosniff`; 304 bila `If-None-Match` cocok |

Rute `media` menimpa header `no-store` bawaan hanya untuk dirinya dan tidak pernah menulis cookie. Id gambar adalah UUID v7 yang tidak dapat ditebak; gambar produk nonaktif atau Staged_Image tidak terlayani publik: yang terlampir ke produk nonaktif tetap dapat dibuka bila id diketahui (diperlukan agar pratinjau admin memakai URL yang sama), dan ini dianggap risiko rendah karena gambar katalog bukan data rahasia (dicatat di keputusan terbuka 4).

### C6. Event — R13

`ProdukDiubah` v1, aktor admin (kontrak di `context-map.md` 4 sudah menyebut `product_id, changes`; ditambah `action`, `variants`, dan `images`):

```json
{ "product_id": "…", "action": "updated",
  "changes": { "name": ["Kaos", "Kaos Polos"], "active": [true, false] },
  "variants": [
    { "variant_id": "…", "op": "changed", "sku": "KAOS-1",
      "changes": { "price": [100000, 120000] } },
    { "variant_id": "…", "op": "added", "sku": "KAOS-4" },
    { "variant_id": "…", "op": "removed", "sku": "KAOS-3" }
  ],
  "images": [["id-a", "id-b"], ["id-b", "id-a", "id-c"]] }
```

`created` memuat sebelum `null` pada kolom produk dan seluruh varian sebagai `added`; `deleted` memuat sesudah `null` dan seluruh varian sebagai `removed`. Harga di payload berupa bilangan bulat rupiah (`Rupiah` serialisasi bulat). Tidak ada data pribadi.

## Data Models

Migrasi `backend/migrations/<stempel>_catalog_create_products.sql`:

```sql
CREATE TABLE catalog_products (
    id           uuid        PRIMARY KEY,
    category_id  uuid        NOT NULL REFERENCES catalog_categories (id) ON DELETE RESTRICT,
    name         text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 120 AND name = btrim(name)),
    slug         text        NOT NULL CHECK (char_length(slug) BETWEEN 1 AND 80 AND slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$'),
    description  text        CHECK (description IS NULL OR char_length(description) <= 5000),
    active       boolean     NOT NULL DEFAULT true,
    price_min    bigint      CHECK (price_min > 0),
    price_max    bigint      CHECK (price_max >= price_min),
    created_at   timestamptz NOT NULL,
    updated_at   timestamptz NOT NULL,
    CHECK ((price_min IS NULL) = (price_max IS NULL))
);
CREATE UNIQUE INDEX catalog_products_slug_uidx ON catalog_products (slug);
CREATE INDEX catalog_products_category_idx ON catalog_products (category_id, id);
CREATE INDEX catalog_products_public_new_idx ON catalog_products (created_at DESC, id DESC) WHERE active AND price_min IS NOT NULL;
CREATE INDEX catalog_products_public_price_idx ON catalog_products (price_min, id) WHERE active AND price_min IS NOT NULL;
CREATE INDEX catalog_products_admin_idx ON catalog_products (updated_at DESC, id DESC);

CREATE TABLE catalog_variants (
    id            uuid        PRIMARY KEY,
    product_id    uuid        NOT NULL REFERENCES catalog_products (id) ON DELETE CASCADE,
    sku           text        NOT NULL CHECK (sku ~ '^[A-Z0-9][A-Z0-9._-]{0,39}$'),
    options       jsonb       NOT NULL CHECK (jsonb_typeof(options) = 'object'),
    options_key   text        NOT NULL,          -- bentuk kanonik untuk keunikan kombinasi (dihitung aplikasi)
    label         text        NOT NULL CHECK (char_length(label) BETWEEN 1 AND 200),
    price         bigint      NOT NULL CHECK (price > 0),
    weight_gram   integer     NOT NULL CHECK (weight_gram BETWEEN 1 AND 100000),
    active        boolean     NOT NULL DEFAULT true,
    position      integer     NOT NULL CHECK (position >= 0),
    created_at    timestamptz NOT NULL,
    updated_at    timestamptz NOT NULL
);
CREATE UNIQUE INDEX catalog_variants_sku_uidx ON catalog_variants (sku);
CREATE UNIQUE INDEX catalog_variants_options_uidx ON catalog_variants (product_id, options_key);
CREATE INDEX catalog_variants_product_idx ON catalog_variants (product_id, position);

CREATE TABLE catalog_images (
    id            uuid        PRIMARY KEY,
    product_id    uuid        REFERENCES catalog_products (id) ON DELETE CASCADE,   -- NULL = Staged_Image
    position      integer     CHECK (position >= 0),
    alt           text        CHECK (alt IS NULL OR char_length(alt) <= 125),
    content_type  text        NOT NULL CHECK (content_type IN ('image/jpeg', 'image/png')),
    file_key      text        NOT NULL,
    width         integer     NOT NULL CHECK (width BETWEEN 1 AND 2000),
    height        integer     NOT NULL CHECK (height BETWEEN 1 AND 2000),
    bytes         integer     NOT NULL CHECK (bytes > 0),
    uploaded_by   uuid        NOT NULL,          -- id admin; tanpa kunci asing lintas konteks
    created_at    timestamptz NOT NULL,
    CHECK ((product_id IS NULL) = (position IS NULL))
);
CREATE UNIQUE INDEX catalog_images_position_uidx ON catalog_images (product_id, position) WHERE product_id IS NOT NULL;
CREATE INDEX catalog_images_staged_idx ON catalog_images (created_at) WHERE product_id IS NULL;
```

Catatan:

- `Rupiah` disimpan sebagai `bigint` (rupiah utuh), sama dengan konvensi SPEC-002. `price_min`/`price_max` dihitung aplikasi; batasan `CHECK` hanya menjaga bentuknya.
- Indeks unik posisi gambar bisa bentrok sesaat saat menyusun ulang urutan dalam satu transaksi; `apply` menghapus lalu menyisipkan ulang baris lampiran (atau memakai `DEFERRABLE INITIALLY DEFERRED` pada batasan bila dipilih saat implementasi), dan keduanya dijaga uji.
- Indeks parsial publik memenuhi kueri daftar tanpa menyentuh produk tidak tampil. Visibilitas kategori (induk aktif) dievaluasi lewat `JOIN` pada tabel kategori yang kecil (≤ 500 baris).
- Tidak ada kunci asing dari `catalog_*` ke konteks lain, dan `uploaded_by` hanya id. Tabel kelak (`inventory_*`, `cart_*`) merujuk `VariantId` tanpa kunci asing lintas konteks sesuai `context-map.md`; penjaga penghapusan ditambahkan di spec masing-masing (R10.5).
- Migrasi murni penambahan (expand) dan lolos `gate-migrations`.
- Variabel lingkungan baru: `FILE_STORE_ROOT` (bawaan `/var/lib/shop/files`); didokumentasikan di `CLAUDE.md`, README, dan `deploy/` (SPEC-040) dengan izin folder dan inklusi dalam backup (SPEC-042).
- `AppState.catalog` bertambah `products` dan `images`; `app-worker` mendapat `catalog` dan `FileStore` yang sama untuk `image_gc`.

## Correctness Properties

Model referensi: `RefCatalog` menyimpan produk, varian, dan gambar sebagai struktur sederhana dan menerapkan operasi dengan aturan paling polos (tanpa optimasi). Uji menjalankan urutan operasi acak pada `RefCatalog` dan implementasi, lalu membandingkan hasil tiap langkah dan keadaan akhir.

- **P1 — Slug dan SKU unik (R3, R4.6, R4.7):** Untuk setiap `name`, himpunan slug terpakai, dan himpunan SKU terpakai, slug dan SKU hasil pembuatan otomatis cocok pola, panjang sah, tidak ada di himpunan terpakai, dan deterministik; deretan pemanggilan yang menambahkan hasil ke himpunan tidak pernah menghasilkan duplikat.
- **P2 — Validasi varian (R4.1–R4.5):** Untuk setiap daftar `VariantInput` acak, `validate_variants` sukses ⇔ 1–100 varian, himpunan nama pilihan sama, kombinasi unik tanpa membedakan huruf besar-kecil, nilai dalam batas, dan harga > 0; kalau gagal, jalur kesalahan menunjuk indeks yang benar dan jumlahnya sama dengan model referensi.
- **P3 — Harga ringkasan (R5):** Untuk setiap himpunan varian, `price_range` sama dengan (min, maks) harga varian aktif dan `None` bila tak ada yang aktif; setelah setiap operasi tulis yang berhasil, `price_min`/`price_max` produk sama dengan nilai itu (tidak pernah basi).
- **P4 — Invarian agregat (R2, R4, R9):** Untuk setiap urutan operasi acak (buat, ubah kolom, ganti daftar varian, ganti gambar, pindah kategori, hapus) lewat `plan_*`, setelah tiap langkah berhasil: (a) minimal satu varian; (b) SKU unik global dan slug unik global; (c) `position` varian dan gambar tepat `0..n−1`; (d) varian lama yang dipertahankan menjaga `id`; (e) kombinasi opsi unik; operasi yang ditolak tidak mengubah keadaan.
- **P5 — Setara model (R9, R10):** Hasil tiap langkah (berhasil atau jenis penolakan) dan keadaan akhir identik dengan `RefCatalog`.
- **P6 — Idempotensi PATCH (R9.9):** Untuk setiap produk dan patch yang tidak mengubah nilai (termasuk daftar varian identik dengan urutan sama), `plan_update_product` mengembalikan rencana kosong tanpa event; untuk patch yang mengubah, `changes`/`variants` memuat tepat perbedaannya dengan pasangan sebelum/sesudah yang benar, dan perubahan harga selalu muncul di `variants[].changes.price`.
- **P7 — Visibilitas publik (R12.4, R12.5, R12.7):** Untuk setiap himpunan produk dengan status aktif acak (produk, varian, kategori, induk), `is_visible` benar ⇔ produk aktif ∧ ada varian aktif ∧ kategori dan induk aktif; daftar publik memuat tepat Visible_Product; serialisasi JSON publik tidak memuat kolom internal.
- **P8 — Paginasi kursor (R12.1, R12.3):** Untuk setiap himpunan produk dan setiap `limit`, membaca halaman demi halaman mengikuti `next_cursor` menghasilkan setiap Visible_Product tepat sekali dalam urutan yang benar menurut `sort`; hasil tidak bergantung pada urutan masukan baris; `decode_cursor(encode_cursor(c)) = c`, dan masukan acak yang bukan kursor tidak pernah menyebabkan panik (selalu `Err`).
- **P9 — Gambar masuk, bersih keluar (R6):** Untuk setiap gambar sah dengan metadata acak (EXIF dengan GPS, XMP, ICC, komentar), `process_image` menghasilkan berkas yang (a) bertipe JPEG atau PNG sesuai alpha, (b) sisi terpanjang ≤ 2000 dan tidak membesar, (c) tidak memuat satu pun penanda metadata (APP1/EXIF/XMP, `iCCP`, `tEXt`/`iTXt`, komentar), (d) orientasinya sudah diterapkan; untuk setiap byte acak atau berkas nakal dari korpus, hasilnya `Err(ImageInvalid)` tanpa panik, tanpa alokasi melebihi batas.
- **P10 — Tipe dari isi (R6.1):** Untuk setiap berkas dengan ekstensi dan `Content-Type` apa pun, keputusan hanya bergantung pada byte isi; berkas non-gambar berekstensi `.jpg` selalu ditolak.
- **P11 — Gambar terlampir (R7):** Untuk setiap urutan unggah dan lampir acak, tiap gambar paling banyak terlampir ke satu produk; produk tak pernah punya > 10 gambar; lampir id yang sudah milik produk lain atau tak ada selalu ditolak tanpa perubahan.
- **P12 — GC aman (R7.6, R7.7):** Untuk setiap keadaan acak berkas dan baris (berbagai usia), `gc` tidak pernah menghapus berkas yang dirujuk sebuah baris, menghapus semua berkas yatim berusia > 24 jam dan semua Staged_Image berusia > 24 jam, tidak menyentuh yang lebih muda, dan menjalankannya dua kali sama dengan sekali.
- **P13 — Konkurensi (R9.6, R9.7, R14.6):** Untuk N pembuatan produk serentak dengan slug eksplisit sama, tepat satu berhasil dan N−1 menerima 409 `PRODUCT_SLUG_TAKEN`; untuk pembuatan serentak dengan SKU sama pada produk berbeda, tepat satu berhasil dan sisanya 409 `SKU_TAKEN`; untuk penghapusan kategori serentak dengan pembuatan produk di kategori itu, tepat salah satu berhasil; tidak ada 500.
- **P14 — Basis data menjaga sendiri (R14.1, R14.4):** Untuk setiap `INSERT`/`UPDATE` langsung (melewati aplikasi) yang melanggar panjang, pola slug, pola SKU, harga ≤ 0, berat di luar batas, `price_min > price_max`, SKU atau slug ganda, kombinasi opsi ganda, atau posisi gambar ganda, basis data menolaknya.
- **P15 — FileStore (R1.2):** Untuk setiap `FileKey` acak, jalur yang dipetakan `LocalFileStore` selalu di dalam root (tidak ada `..` atau jalur absolut yang lolos); `put` lalu `get` mengembalikan byte yang sama; `delete` idempoten; `put` yang gagal di tengah tidak meninggalkan berkas parsial pada kunci tujuan.
- **P16 — Pemetaan error (R11):** Untuk setiap `CatalogError`, status dan kode HTTP sesuai tabel C4; `id` bukan UUID menghasilkan 422, slug publik tak sah 404.

## Error Handling

| Situasi | Perilaku | Kode / status |
|---------|----------|---------------|
| Tanpa Session / izin kurang | Ditolak sebelum handler | 401 / 403 `FORBIDDEN` |
| Kolom tak sah (nama, deskripsi, varian, harga, berat, opsi, gambar) | Semua kesalahan dikumpulkan dengan jalur kolom | 422 |
| `category_id` tidak ada | Kesalahan kolom | 422 |
| Slug produk dipakai / SKU dipakai | Tidak ada perubahan | 409 `PRODUCT_SLUG_TAKEN` / `SKU_TAKEN` |
| `id` varian asing, gambar tak ada / milik produk lain / ganda / > 10 | Tidak ada perubahan | 422 |
| Produk tidak ada (admin, PATCH/DELETE/GET) | — | 404 `NOT_FOUND` |
| Tidak ada atau tak tampil (publik) | Respons sama persis untuk keduanya | 404 `NOT_FOUND` |
| Berkas bukan gambar sah, dimensi melebihi batas | Tidak ada yang disimpan | 422 `IMAGE_INVALID` |
| Berkas > 5 MB | Pembacaan dihentikan | 413 `PAYLOAD_TOO_LARGE` |
| Antrean pemrosesan gambar penuh (> 10 dtk) | Tidak ada yang disimpan | 503 `SERVICE_UNAVAILABLE` |
| `cursor` tidak sah | — | 422 (kolom `cursor`) |
| Hapus kategori yang masih dipakai produk | Tidak ada perubahan | 409 `CATEGORY_NOT_EMPTY` |
| Berkas gagal ditulis ke `FileStore` | Tidak ada baris dibuat | 500 `INTERNAL_ERROR` |
| INSERT baris gambar gagal setelah berkas ditulis | Berkas dihapus (upaya terbaik); sisa dibersihkan GC | 500 `INTERNAL_ERROR` |
| Kesalahan basis data / kegagalan menulis event | Transaksi dibatalkan | 500 `INTERNAL_ERROR` |

Prinsip: gagal tertutup dan atomik untuk data; berkas dan baris direkonsiliasi oleh GC sehingga kegagalan di antara keduanya tidak meninggalkan kebocoran permanen. Pesan untuk pengguna tidak membocorkan jalur berkas atau detail pustaka gambar.

## Testing Strategy

ID uji baru melanjutkan TC-125 dan ditambahkan ke `../../05-rencana-uji.md` saat implementasi.

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-126 | P1, P2: slug dan SKU otomatis, `validate_variants`, label | Unit (PBT) | R3, R4 |
| TC-127 | P3, P4, P5: harga ringkasan, invarian agregat, setara model referensi | Unit (PBT) | R2, R4, R5, R9, R10 |
| TC-128 | P6: PATCH tanpa perubahan tanpa event; isi `changes` dan `variants` | Unit (PBT) | R9.9, R13 |
| TC-129 | P7, P8: visibilitas publik, kartu dan detail tanpa kolom internal, kursor | Unit (PBT) | R12 |
| TC-130 | P9, P10: pemrosesan gambar (metadata hilang, ukuran, orientasi, tipe dari isi) | Unit (PBT + contoh) | R6 |
| TC-131 | Korpus berkas nakal: polyglot, SVG, GIF, `.jpg` palsu, bom dekompresi, terpotong, 0 byte, > 5 MB, `Content-Type` palsu | Integrasi | R6, R15.2 (TC-007) |
| TC-132 | P15: `FileStore` lokal dan memori (jalur aman, atomik, idempoten) | Unit (PBT) + integrasi | R1.2, R6.6 |
| TC-133 | CRUD admin dengan PostgreSQL: buat produk dengan 3 varian dan 2 gambar, ubah, ganti daftar varian, pindah kategori, hapus; respons dan `Location`; PATCH `null` vs tak ada | Integrasi | R9, R10, R11 |
| TC-134 | Aturan varian melalui API: opsi tak seragam, kombinasi ganda, SKU ganda, harga 0, > 100 varian, `id` varian asing; semua kesalahan kolom dikumpulkan dengan jalur benar | Integrasi | R4, R9.3, R11.2 |
| TC-135 | Gambar terlampir: lampir, urut ulang, lepas, gambar milik produk lain, > 10, id tak ada; P11 | Integrasi | R7 |
| TC-136 | P12: `gc` (Staged_Image > 24 jam, berkas yatim, berkas terlindungi, idempoten) dengan `ManualClock` | Integrasi | R7.6, R7.7 |
| TC-137 | Penyajian gambar: header cache, `ETag`/304, 404 seragam, Staged_Image tak terlayani publik, tanpa cookie | Integrasi | R8 |
| TC-138 | API publik: daftar per kategori (termasuk subkategori), urut `newest`/`price_*`, paginasi kursor, detail, 404 seragam, produk di kategori nonaktif menghilang lalu kembali | Integrasi | R12 |
| TC-139 | P13: pembuatan serentak slug/SKU sama; hapus kategori serentak dengan buat produk; tanpa 500 | Integrasi | R9.6, R9.7, R14.6 |
| TC-140 | P14: pelanggaran langsung ke tabel ditolak basis data; kunci asing `category_id`; TC-118 diperluas (hapus kategori yang punya produk → 409 `CATEGORY_NOT_EMPTY`); `gate-migrations` | Integrasi + CI | R14 |
| TC-141 | Otorisasi per peran untuk semua rute `/admin/products` dan `/admin/uploads` (Pemilik, Admin, Staf: baca saja) dan CSRF; P16 pemetaan error | Integrasi | R11.4, R11.5, R15.5 |
| TC-142 | Event `ProdukDiubah`: satu event per operasi, harga berubah tercatat, atomik dengan perubahan, kegagalan tulis event membatalkan | Integrasi | R13 |
| TC-143 | OpenAPI, Doc_Lint (termasuk multipart), uji arsitektur (`catalog_`, graf crate, `file-store`); `gate-openapi` | CI | R11.7, R15.4, R15.6 |
| TC-144 | Cakupan ≥ 90 % (`domain-catalog`, `file-store`), skor mutasi `domain/` ≥ 80 %, dokumentasi item `pub` | CI | R1.5, R15.3 |
| TC-145 | Pengukuran RAM puncak API saat memproses gambar 12 MP (laporan dalam PR) | Kinerja | R15.7, Q-08 |

TC-002 (pilih varian, E2E) dan TC-011 (tambah produk dengan 3 varian dan gambar, E2E) tetap milik SPEC-013 dan SPEC-014 karena memerlukan antarmuka; SPEC-011 menyediakan padanan tingkat API di TC-133 dan TC-138. TC-007 (unggah berkas bukan gambar atau terlalu besar) dipenuhi untuk gambar produk oleh TC-131 dan untuk bukti transfer oleh SPEC-024.

## Keputusan terbuka

Delapan keputusan menunggu persetujuan Neppo; usulan saya ada di tiap butir. Bagian ini harus kosong sebelum spec Disetujui.

1. **Bentuk pilihan varian.** Usulan: peta nama→nilai per varian (maksimal 3 pilihan, himpunan nama harus sama antarvarian), tanpa tabel definisi opsi. Alternatif: tabel opsi dan nilai terpisah (lebih rapi untuk menambah satu nilai baru, lebih banyak tabel dan sinkronisasi). Dampak: skema dan bentuk API admin.
2. **Penghapusan produk.** Usulan: hapus permanen (sesuai FR-030) dengan catatan bahwa pesanan lama aman karena menyalin data varian; penjaga (mis. reservasi stok aktif, produk di keranjang) ditambahkan oleh SPEC-012/020/022. Alternatif: arsip (`archived_at`, sembunyi dari semua tampilan, SKU tetap terpakai), yang lebih aman tetapi menambah status dan pemulihan di semua spec berikutnya.
3. **Batas gambar dan RAM.** Usulan: 5 MB, 4.000 piksel per sisi, 12 juta piksel, keluaran maksimal 2.000 piksel, 10 gambar per produk, satu pemrosesan sekaligus. 12 MP membutuhkan sekitar 50–60 MB RAM sesaat dan mendekati anggaran puncak 80 MB (Q-08) bila bersamaan dengan beban baca. Alternatif: batas 8 juta piksel (sekitar 32 MB; foto ponsel 12 MP harus dikecilkan dulu) atau mengizinkan puncak yang lebih besar khusus saat unggah. Hasil pengukuran (TC-145) bisa mengubah angka ini.
4. **Penyajian gambar.** Usulan: API menyajikan `/api/v1/media/images/{id}` dengan cache imutabel (cukup untuk sekarang; `next/image` mengambilnya, dan Caddy dapat menyajikan folder langsung kelak di SPEC-040 tanpa mengubah URL). Konsekuensinya gambar produk nonaktif dapat dibuka bila id diketahui (UUID v7, tidak dapat ditebak; gambar katalog bukan rahasia). Alternatif: Caddy langsung dari awal (butuh SPEC-040 lebih dulu) atau memeriksa status produk di setiap permintaan gambar.
5. **Produk di kategori nonaktif.** Usulan: otomatis tidak tampil di toko selama kategori atau induknya nonaktif, tanpa mengubah status produk (konsisten dengan SPEC-010 R6). Alternatif: tetap tampil lewat URL langsung.
6. **Format deskripsi.** Usulan: teks polos (baris baru dipertahankan; penampil meng-escape dan memecah paragraf), tanpa HTML atau Markdown di v1.0, sehingga tidak ada risiko XSS dan tidak perlu penyaring. Alternatif: Markdown terbatas (lebih kaya, menambah penyaring dan pustaka penampil).
7. **Pembagian lingkup.** Usulan: aksi massal `POST /admin/products/bulk` ditunda ke SPEC-014 dan pencarian/filter harga ke SPEC-013 (SPEC-011 hanya menyediakan daftar per kategori dan urutan); `module-map.md` dikoreksi. Alternatif: aksi massal ikut SPEC-011 (menambah sekitar satu wave).
8. **SKU otomatis dan crate baru.** Usulan: SKU boleh dikosongkan dan dibuat otomatis dari slug (`KAOS-POLOS-1`, `KAOS-POLOS-2`, …), dan penyimpanan berkas menjadi crate `file-store` terpisah yang dicatat sebagai ADR-017 (dipakai ulang bukti transfer SPEC-024; setara `secret-box`). Alternatif: SKU wajib diisi admin; atau `FileStore` ditaruh di `shared-kernel` (melanggar prinsip kernel minimal) atau di `domain-catalog` (dipakai pembayaran lewat katalog, melanggar batas konteks).

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-21 | Dibuat | Neppo, Claude |
