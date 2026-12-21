# Design Document — SPEC-010 Kategori

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | 2026-12-21 | Neppo | Ditinjau |

## Overview

Kategori adalah agregat paling sederhana di katalog, jadi spec ini sekaligus menetapkan pola `domain-catalog` yang akan dipakai SPEC-011 (produk): domain murni, use case di atas PostgreSQL, rute admin lewat `admin_route`, rute publik terdokumentasi, event lewat outbox.

Tiga keputusan desain:

1. **Pohon dua tingkat, disimpan sebagai daftar datar dengan `parent_id`.** Dua tingkat cukup untuk toko UMKM dan membuat semua aturan (siklus, kedalaman, pemindahan) menjadi pemeriksaan sederhana tanpa rekursi SQL. Pohon dirakit di memori dari paling banyak 500 baris.
2. **Satu kunci penasihat untuk semua penulisan kategori.** Penulisan kategori hanya dilakukan admin dan jarang. Satu `pg_advisory_xact_lock` membuat semua aturan lintas-baris (batas 500, nama saudara, kedalaman, urutan) bebas balapan tanpa mengatur urutan kunci baris, dan tidak mungkin deadlock. Batasan unik dan pemicu di basis data tetap dipasang sebagai pengaman kedua.
3. **Kebenaran dijaga dua lapis.** Fungsi murni menentukan keputusan dan menghasilkan kesalahan domain yang ramah; batasan basis data memastikan data tetap benar walau ada celah di kode. Uji properti membandingkan implementasi dengan model referensi sederhana.

Memenuhi Requirement 1–12.

## Architecture

```
backend/crates/domain-catalog/src/
├── lib.rs                      # hanya re-export
├── error.rs                    # CatalogError → DomainError (kind + code)
├── domain/                     # murni
│   ├── category.rs             # Category, NewCategory, CategoryPatch, validasi nama/deskripsi    (Req 2)
│   ├── slug.rs                 # slugify, unique_slug, validate_slug                               (Req 3)
│   ├── tree.rs                 # CategoryTree, check_parent, siblings, reorder, compact, public_tree (Req 4–6, 9)
│   └── events.rs               # KategoriDiubah (payload, changes)                                 (Req 10)
├── application/
│   └── categories.rs           # Categories: list, get, create, update, reorder, delete, public_tree, public_by_slug
└── infrastructure/
    └── category_repo.rs        # SQLx: query! terperiksa, kunci penasihat, pemetaan pelanggaran batasan

backend/crates/app-api/src/routes/
├── admin_categories.rs         # /admin/categories (admin_route)
└── catalog_public.rs           # /categories, /categories/{slug}
backend/migrations/<stempel>_catalog_create_categories.sql
```

Alur tulis (semua operasi): `begin` → `pg_advisory_xact_lock(hashtext('catalog_categories'))` → muat seluruh baris kategori (≤ 500) → fungsi murni memutuskan dan menghasilkan daftar perubahan → tulis perubahan → `write_event` → `commit`. Memuat semua baris dalam kunci membuat keputusan murni bekerja di atas data yang pasti konsisten, dan tetap murah (500 baris kecil).

Alur baca publik: satu `SELECT` aktif-saja untuk seluruh tabel lalu `public_tree` merakit dan menyaring induk tidak aktif.

## Components and Interfaces

### C1. Domain murni — R2, R3, R4, R5, R6

```rust
pub struct Category {
    pub id: CategoryId, pub parent_id: Option<CategoryId>,
    pub name: String, pub slug: String, pub description: Option<String>,
    pub position: i32, pub active: bool,
    pub created_at: Timestamp, pub updated_at: Timestamp,
}

pub struct NewCategory { pub name: String, pub slug: Option<String>, pub description: Option<String>, pub parent_id: Option<CategoryId>, pub active: bool }
pub struct CategoryPatch {
    pub name: Option<String>, pub slug: Option<String>,
    pub description: Option<Option<String>>,          // Some(None) = kosongkan
    pub parent_id: Option<Option<CategoryId>>,        // Some(None) = jadikan kategori utama
    pub active: Option<bool>,
}

pub fn normalize_name(raw: &str) -> Result<String, ValidationError>;                 // trim, NFC, 1–80, tanpa kontrol
pub fn normalize_description(raw: &str) -> Result<String, ValidationError>;          // ≤ 500, kontrol selain \n ditolak
```

**`domain/slug.rs`:**

```rust
pub fn slugify(name: &str) -> String;                              // R3.1
pub fn validate_slug(slug: &str) -> Result<(), ValidationError>;   // pola R3.3
pub fn unique_slug(base: &str, taken: &HashSet<String>) -> String; // base, base-2, base-3, … (R3.2); memotong base agar total ≤ 80
```

`slugify`: normalisasi NFKD, buang tanda diakritik (kategori Unicode Mn), `ß`→`ss`, `æ`→`ae`, `ø`→`o`, `đ`→`d`, huruf besar → kecil, semua urutan karakter di luar `[a-z0-9]` menjadi satu `-`, potong tanda hubung di tepi, batas 80 (dipotong lalu dibersihkan lagi dari `-` di ujung), kosong → `kategori`. Tabel pemetaan huruf khusus kecil dan tetap (tanpa pustaka transliterasi), cukup untuk nama Latin; aksara non-Latin menjadi `kategori` (+ akhiran), yang bisa diperbaiki admin dengan slug eksplisit. `unique_slug` menyisakan ruang akhiran (`-NNN`) saat memotong.

**`domain/tree.rs`:**

```rust
pub struct CategoryTree { /* indeks id→Category dan induk→anak terurut */ }
impl CategoryTree {
    pub fn new(all: Vec<Category>) -> Self;
    pub fn siblings(&self, parent: Option<CategoryId>) -> Vec<&Category>;     // terurut (R5.4)
}

pub enum TreeError { ParentMissing, ParentInvalid, LimitReached, NameTaken, SlugTaken, OrderMismatch, NotEmpty, NotFound }

/// Hasil keputusan: baris yang harus ditulis (termasuk pemadatan urutan) dan event.
pub struct Plan { pub upserts: Vec<Category>, pub delete: Option<CategoryId>, pub event: Option<CategoryEvent> }

pub fn plan_create(tree: &CategoryTree, input: NewCategory, id: CategoryId, now: Timestamp) -> Result<Plan, TreeError>;
pub fn plan_update(tree: &CategoryTree, id: CategoryId, patch: CategoryPatch, now: Timestamp) -> Result<Plan, TreeError>;
pub fn plan_reorder(tree: &CategoryTree, parent: Option<CategoryId>, ids: &[CategoryId], now: Timestamp) -> Result<Plan, TreeError>;
pub fn plan_delete(tree: &CategoryTree, id: CategoryId) -> Result<Plan, TreeError>;   // anak → NotEmpty; produk ditegakkan basis data (R7.3)
pub fn public_tree(all: &[Category]) -> Vec<PublicCategory>;
pub fn public_by_slug(all: &[Category], slug: &str) -> Option<PublicCategoryDetail>;
```

Aturan inti, semuanya murni dan diuji terhadap model referensi:

- **`check_parent(tree, moving: Option<&Category>, parent_id)`**: induk harus ada; induk harus kategori utama (`parent.parent_id == None`); induk bukan dirinya; bila `moving` punya anak maka tidak boleh diberi induk (menjaga kedalaman 2).
- **Nama saudara**: dibandingkan `to_lowercase()` setelah NFC; untuk pembaruan, dirinya dikecualikan.
- **Pemadatan**: setelah memindah atau menghapus, saudara di induk asal dipadatkan menjadi 0..n−1 mengikuti urutan lama; kategori yang dipindah ke induk baru ditaruh di posisi n.
- **Tanpa perubahan**: `plan_update` membandingkan nilai akhir dengan nilai awal; bila identik, `Plan` kosong dan `event = None` (R10.5).
- **`public_tree`**: menyaring `active`, membuang turunan dari induk tidak aktif, mengurutkan per R5.4; keluaran hanya `PublicCategory { id, name, slug, description, children }`.

### C2. Aplikasi dan infrastruktur — R7, R10, R11

```rust
pub struct Categories { pool: PgPool, clock: Arc<dyn Clock> }
impl Categories {
    pub async fn list(&self) -> Result<Vec<AdminCategory>, CatalogError>;
    pub async fn get(&self, id: CategoryId) -> Result<AdminCategory, CatalogError>;
    pub async fn create(&self, actor: AdminUserId, input: NewCategory) -> Result<AdminCategory, CatalogError>;
    pub async fn update(&self, actor: AdminUserId, id: CategoryId, patch: CategoryPatch) -> Result<AdminCategory, CatalogError>;
    pub async fn reorder(&self, actor: AdminUserId, parent: Option<CategoryId>, ids: Vec<CategoryId>) -> Result<Vec<AdminCategory>, CatalogError>;
    pub async fn delete(&self, actor: AdminUserId, id: CategoryId) -> Result<(), CatalogError>;
    pub async fn public_tree(&self) -> Result<Vec<PublicCategory>, CatalogError>;
    pub async fn public_by_slug(&self, slug: &str) -> Result<PublicCategoryDetail, CatalogError>;
}
```

`category_repo.rs`: `lock(tx)`, `load_all(tx|pool)`, `apply(tx, plan)` (upsert per baris yang berubah dengan `INSERT … ON CONFLICT (id) DO UPDATE`, satu per satu dalam urutan id; `DELETE` untuk hapus). Pemetaan pelanggaran: `23505` pada indeks slug → `SlugTaken`; pada indeks nama saudara → `NameTaken`; `23503` pada `DELETE` (kunci asing dari anak atau, kelak, produk) → `NotEmpty`; pemicu kedalaman (`P0001` dengan pesan tetap) → `ParentInvalid`. Penulis event memakai `outbox::write_event` dalam transaksi yang sama, jenis aktor `admin`. Pengaman ini hanya jaring kedua: karena kunci penasihat dan pemeriksaan murni, jalur normal tidak pernah menyentuhnya.

`CatalogError` memetakan ke `ErrorKind` (`Conflict` untuk `CATEGORY_*`, `NotFound`, `Validation` untuk kesalahan kolom, `Internal` untuk SQL) dan kode stabil; katalog pesan Indonesia di `app-api/errors/catalog.rs` ditambah:

| Kode | Status | Pesan |
|------|--------|-------|
| `CATEGORY_NAME_TAKEN` | 409 | "Sudah ada kategori dengan nama itu di tingkat yang sama." |
| `CATEGORY_SLUG_TAKEN` | 409 | "Alamat (slug) itu sudah dipakai kategori lain." |
| `CATEGORY_PARENT_INVALID` | 409 | "Kategori induk tidak sah. Subkategori tidak boleh punya subkategori lagi." |
| `CATEGORY_NOT_EMPTY` | 409 | "Kategori masih punya subkategori atau produk. Pindahkan atau hapus dulu, atau nonaktifkan saja." |
| `CATEGORY_LIMIT_REACHED` | 409 | "Jumlah kategori sudah mencapai batas 500." |

### C3. Rute — R8, R9

Admin (`routes/admin_categories.rs`, semuanya lewat `admin_route`):

| Metode dan jalur | Izin | Masukan | Keluaran |
|------------------|------|---------|----------|
| `GET /admin/categories` | `ProductsRead` | — | `{ items: [AdminCategory] }` (datar, terurut: kategori utama terurut, masing-masing diikuti anaknya) |
| `GET /admin/categories/{id}` | `ProductsRead` | — | `AdminCategory` |
| `POST /admin/categories` | `ProductsWrite` | `CreateCategoryRequest` | 201 `AdminCategory` + `Location` |
| `PATCH /admin/categories/{id}` | `ProductsWrite` | `UpdateCategoryRequest` | 200 `AdminCategory` |
| `PUT /admin/categories/order` | `ProductsWrite` | `{ parent_id: Uuid \| null, ids: [Uuid] }` | 200 `{ items: [AdminCategory] }` (saudara terurut baru) |
| `DELETE /admin/categories/{id}` | `ProductsWrite` | — | 204 |

`AdminCategory { id, parent_id, name, slug, description, position, active, children_count, created_at, updated_at }`. Pembedaan `null` dan "tidak ada kolom" pada PATCH memakai `Option<Option<T>>` dengan `#[serde(default, deserialize_with = ...)]` (pola `double_option`), didokumentasikan di OpenAPI (`nullable`). Jalur `/admin/categories/order` didaftarkan sebelum `/{id}` agar tidak tertukar; `order` tidak dapat berbentuk UUID sehingga tidak ambigu.

Publik (`routes/catalog_public.rs`, `x-permission: public`):

| Metode dan jalur | Keluaran |
|------------------|----------|
| `GET /categories` | `{ items: [PublicCategory] }` pohon aktif |
| `GET /categories/{slug}` | `PublicCategoryDetail { category, ancestors: [PublicCategory (tanpa children)], children: [PublicCategory (tanpa children)] }` atau 404 |

Doc_Lint SPEC-005 mewajibkan respons 401/403 hanya untuk operasi non-publik; operasi publik cukup 200 dan 404.

### C4. Event — R10

`KategoriDiubah` v1, aktor admin:

```json
{ "category_id": "…", "action": "updated",
  "changes": { "name": ["Baju", "Pakaian"], "active": [true, false] } }
```

`changes` hanya memuat kolom yang berubah (pasangan `[sebelum, sesudah]`; `parent_id` berisi id atau `null`). `created` memuat sebelum `null`; `deleted` memuat sesudah `null`; `reordered` memuat `{ "parent_id": …, "order": [ids] }` tanpa `changes`. Payload tidak memuat data pribadi. Konsumen: Audit (SPEC-035). Ditambahkan ke katalog event `../../context-map.md` bagian 4 saat spec disetujui.

## Data Models

Migrasi `backend/migrations/<stempel>_catalog_create_categories.sql`:

```sql
CREATE TABLE catalog_categories (
    id           uuid        PRIMARY KEY,
    parent_id    uuid        REFERENCES catalog_categories (id) ON DELETE RESTRICT,
    name         text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80 AND name = btrim(name)),
    slug         text        NOT NULL CHECK (char_length(slug) BETWEEN 1 AND 80 AND slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$'),
    description  text        CHECK (description IS NULL OR char_length(description) <= 500),
    position     integer     NOT NULL CHECK (position >= 0),
    active       boolean     NOT NULL DEFAULT true,
    created_at   timestamptz NOT NULL,
    updated_at   timestamptz NOT NULL,
    CHECK (parent_id IS DISTINCT FROM id)
);
CREATE UNIQUE INDEX catalog_categories_slug_uidx ON catalog_categories (slug);
CREATE UNIQUE INDEX catalog_categories_sibling_name_uidx
    ON catalog_categories (COALESCE(parent_id, '00000000-0000-0000-0000-000000000000'::uuid), lower(name));
CREATE INDEX catalog_categories_parent_idx ON catalog_categories (parent_id, position, id);

-- Pengaman kedalaman: induk harus kategori utama, dan kategori yang punya anak tidak boleh berinduk.
CREATE FUNCTION catalog_categories_check_depth() RETURNS trigger AS $$
BEGIN
    IF NEW.parent_id IS NOT NULL THEN
        IF EXISTS (SELECT 1 FROM catalog_categories WHERE id = NEW.parent_id AND parent_id IS NOT NULL) THEN
            RAISE EXCEPTION 'catalog_category_depth' USING ERRCODE = 'P0001';
        END IF;
        IF EXISTS (SELECT 1 FROM catalog_categories WHERE parent_id = NEW.id) THEN
            RAISE EXCEPTION 'catalog_category_depth' USING ERRCODE = 'P0001';
        END IF;
    END IF;
    RETURN NEW;
END $$ LANGUAGE plpgsql;
CREATE TRIGGER catalog_categories_depth BEFORE INSERT OR UPDATE OF parent_id ON catalog_categories
    FOR EACH ROW EXECUTE FUNCTION catalog_categories_check_depth();
```

Catatan:

- `char_length` menghitung titik kode, sama dengan `chars().count()` di Rust.
- Pemicu hanya pagar kedua; keputusan sebenarnya di fungsi murni di bawah kunci penasihat. Pemicu tidak melindungi dari dua transaksi tanpa kunci; itu sebabnya semua penulisan lewat kunci.
- Batas 500 hanya di aplikasi (di bawah kunci), karena batasan jumlah baris tidak ada di SQL standar.
- Kunci utama UUID v7 dibuat aplikasi (`CategoryId::new()`), waktu dari `Clock`, tanpa `DEFAULT now()`.
- Migrasi ini murni penambahan (expand) dan lolos `gate-migrations`. SPEC-011 menambahkan `catalog_products.category_id REFERENCES catalog_categories (id) ON DELETE RESTRICT`.
- `AppState` mendapat `catalog: Arc<Catalog>` (struct pembungkus `Categories`; SPEC-011 menambahkan produk di struct yang sama). `app-worker` tidak berubah.

## Correctness Properties

Model referensi: `RefModel` menyimpan peta id → (induk, nama, slug, urutan, aktif) dan menerapkan operasi dengan aturan paling sederhana (tanpa optimasi); uji menjalankan urutan operasi acak pada `RefModel` dan implementasi, lalu membandingkan keadaan akhir dan hasil tiap langkah.

- **P1 — Slug (R3.1, R3.3, R3.6):** Untuk setiap string `s`, `slugify(s)` cocok pola slug (atau `kategori`), panjang 1–80, dan tidak berubah bila diterapkan lagi (`slugify(slugify(s)) = slugify(s)`); `validate_slug(slugify(s))` selalu sukses; `slugify` deterministik.
- **P2 — Slug unik (R3.2, R3.4):** Untuk setiap `base` sah dan himpunan `taken`, `unique_slug(base, taken)` ∉ `taken`, cocok pola, panjang ≤ 80, dan bila `base ∉ taken` hasilnya `base`; deretan pemanggilan yang menambahkan hasil ke `taken` tidak pernah menghasilkan duplikat.
- **P3 — Invarian pohon (R2.4, R4, R5):** Untuk setiap urutan operasi acak (buat, ubah nama, pindah induk, atur ulang, aktif/nonaktif, hapus) yang diterapkan lewat `plan_*`, setelah setiap langkah berhasil: (a) tidak ada Category yang induknya dirinya; (b) kedalaman ≤ 2; (c) slug unik; (d) nama unik per saudara tanpa membedakan huruf; (e) `position` tiap kelompok saudara tepat `0..n−1` tanpa lubang atau ganda; (f) jumlah ≤ 500; operasi yang ditolak tidak mengubah keadaan.
- **P4 — Setara model (R4, R5, R7):** Hasil tiap langkah (berhasil atau jenis penolakan) dan keadaan akhir identik dengan `RefModel`.
- **P5 — Urutan deterministik (R5.4, R9.6):** Untuk setiap himpunan Category, `siblings` dan `public_tree` tidak bergantung pada urutan masukan baris (permutasi acak menghasilkan keluaran identik).
- **P6 — Reorder (R5.2, R5.3):** Untuk setiap permutasi himpunan anak, `plan_reorder` berhasil dan menghasilkan `position` sesuai urutan; untuk daftar yang kurang, lebih, atau ganda, selalu `OrderMismatch` tanpa perubahan.
- **P7 — Visibilitas publik (R6, R9):** Untuk setiap pohon dengan status aktif acak, `public_tree` memuat tepat Category yang aktif dan semua leluhurnya aktif; `public_by_slug(s)` mengembalikan data ⇔ Category dengan slug `s` ada di `public_tree`; keluaran tidak memuat kolom internal (diperiksa pada JSON hasil serialisasi).
- **P8 — Tanpa perubahan, tanpa event (R10.5):** Untuk setiap Category dan `CategoryPatch` yang tidak mengubah nilai, `plan_update` mengembalikan `Plan` kosong tanpa event; untuk patch yang mengubah, `changes` memuat tepat kolom yang berbeda dengan pasangan sebelum/sesudah yang benar.
- **P9 — Konkurensi (R11.3, R11.4):** Untuk N pembuatan serentak dengan slug eksplisit sama, tepat satu berhasil dan N−1 menerima 409 `CATEGORY_SLUG_TAKEN`; untuk pindah-induk serentak yang kombinasinya melanggar kedalaman 2 (A→B dan C→A), hasil akhir tetap memenuhi P3(b) dan paling banyak satu berhasil; tidak ada 500.
- **P10 — Basis data menjaga sendiri (R11.1, R11.2):** Untuk setiap `INSERT`/`UPDATE` langsung (melewati aplikasi) yang melanggar panjang, pola slug, induk-diri, kedalaman, slug ganda, atau nama saudara ganda, basis data menolaknya.
- **P11 — Pemetaan error (R7, R8.5):** Untuk setiap `CatalogError`, status dan kode HTTP sesuai tabel C2; `id` bukan UUID menghasilkan 422 dan slug publik tak sah 404.

## Error Handling

| Situasi | Perilaku | Kode / status |
|---------|----------|---------------|
| Tanpa Session / izin kurang | Ditolak sebelum handler | 401 / 403 `FORBIDDEN` |
| Nama atau deskripsi tak sah, slug tak sah | Kesalahan kolom | 422 |
| Induk tidak ada | Kesalahan kolom `parent_id` | 422 |
| Induk tidak sah (berinduk, diri sendiri, pindah yang punya anak) | Tidak ada perubahan | 409 `CATEGORY_PARENT_INVALID` |
| Nama kembar di saudara / slug dipakai | Tidak ada perubahan | 409 `CATEGORY_NAME_TAKEN` / `CATEGORY_SLUG_TAKEN` |
| Batas 500 | Tidak ada perubahan | 409 `CATEGORY_LIMIT_REACHED` |
| Daftar urutan tidak cocok | Tidak ada perubahan | 422 (kolom `ids`) |
| Hapus dengan anak atau produk | Tidak ada perubahan | 409 `CATEGORY_NOT_EMPTY` |
| Tidak ada atau tak tampil (publik) | Respons sama persis untuk keduanya | 404 `NOT_FOUND` |
| Kesalahan basis data / kegagalan menulis event | Transaksi dibatalkan | 500 `INTERNAL_ERROR` |

Prinsip: gagal tertutup dan atomik. Perubahan dan event satu transaksi; kegagalan apa pun membatalkan semuanya.

## Testing Strategy

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-112 | P1, P2: `slugify`, `validate_slug`, `unique_slug` | Unit (PBT) | R3 |
| TC-113 | P3, P4, P6: invarian pohon, kesetaraan dengan model referensi, urutan ulang | Unit (PBT) | R2, R4, R5 |
| TC-114 | P5, P7: urutan deterministik dan visibilitas publik (termasuk turunan dari induk tak aktif) | Unit (PBT) | R5.4, R6, R9 |
| TC-115 | P8: tanpa perubahan tanpa event; isi `changes` | Unit (PBT) | R10 |
| TC-116 | CRUD admin dengan PostgreSQL: buat, ubah, pindah, aktifkan, urutkan, hapus; respons dan `Location`; PATCH `null` vs tak ada | Integrasi | R2, R8 |
| TC-117 | Aturan hierarki melalui API: induk tidak ada, diri sendiri, kedalaman, pindah yang punya anak, batas 500, nama dan slug kembar | Integrasi | R2.4, R2.5, R3, R4 |
| TC-118 | Hapus: dengan anak (409), tanpa anak (204), tidak ada (404), pemadatan urutan; kunci asing produk (di SPEC-011) | Integrasi | R5.5, R7 |
| TC-119 | P9: pembuatan dan pemindahan serentak (`tokio::join!` banyak koneksi) | Integrasi | R11.3, R11.4 |
| TC-120 | P10: pelanggaran langsung ke tabel ditolak basis data; `gate-migrations` | Integrasi + CI | R11.1, R11.2 |
| TC-121 | API publik: pohon, detail dengan `ancestors` dan `children`, 404 seragam untuk tak aktif/tak ada/slug tak sah, tanpa kolom internal, tanpa cookie | Integrasi | R6, R9 |
| TC-122 | Otorisasi per peran untuk semua rute `/admin/categories` (Pemilik, Admin, Staf: baca saja) dan CSRF; P11 pemetaan error | Integrasi | R8.4, R8.5, R12.4 |
| TC-123 | Event: satu event per operasi dalam transaksi yang sama, `reordered` satu event, kegagalan tulis event membatalkan perubahan | Integrasi | R10 |
| TC-124 | OpenAPI dan Doc_Lint (`x-permission`, contoh, respons) serta uji arsitektur (`catalog_` dan graf crate); `gate-openapi` | CI | R8.6, R12.3, R12.5 |
| TC-125 | Cakupan ≥ 90 %, skor mutasi modul `domain/` ≥ 80 %, dokumentasi item `pub` | CI | R1.4, R12.2 |

## Keputusan terbuka

Harus dijawab sebelum status **Disetujui**:

1. **Kedalaman hierarki.** Usulan: **dua tingkat** (kategori dan subkategori). Cukup untuk toko UMKM, menjaga menu toko dan layar admin sederhana (fastpath), dan membuat aturan siklus/kedalaman murah. Alternatif: tiga tingkat atau tak terbatas (butuh kueri rekursif, jejak navigasi lebih panjang, UI admin lebih rumit); bila kelak perlu, batas bisa dinaikkan lewat spec baru karena data tersimpan datar.
2. **Perilaku hapus.** Usulan: **hapus permanen hanya bila kosong** (tanpa anak dan tanpa produk), selain itu ditolak 409 dengan saran menonaktifkan; tidak ada hapus lunak. Alternatif: hapus lunak (`deleted_at`) atau memindahkan produk otomatis ke "Tanpa kategori" (menambah status dan jalur data yang harus dijaga semua kueri).
3. **Slug.** Usulan: **dibuat otomatis dari nama, unik global, boleh disunting, tidak ikut berubah saat nama diubah, tanpa riwayat slug dan tanpa pengalihan 301 di v1.0** (tautan lama ke kategori yang slug-nya diganti menjadi 404; peringatan ditampilkan di layar admin, SPEC-014). Alternatif: simpan riwayat slug dan alihkan permanen (lebih baik untuk SEO, tetapi menambah tabel dan aturan; ditunda ke 1.x).
4. **Bentuk API publik.** Usulan: **satu endpoint pohon lengkap** (`GET /categories`, ≤ 500 baris, tanpa paginasi) ditambah `GET /categories/{slug}` untuk halaman kategori dengan jejak dan anak; caching oleh Next.js lewat `revalidate` pendek (60 detik) di SPEC-013, header API tetap `no-store`. Alternatif: daftar datar berhalaman (lebih banyak panggilan, tanpa manfaat pada skala ini) atau cache HTTP di API dengan ETag (menambah logika dan membingungkan aturan `no-store` global).
5. **Event audit.** Usulan: **event baru `KategoriDiubah`** (bukan menggabungkannya ke `ProdukDiubah`), satu event per operasi dan satu untuk pengaturan ulang urutan, dengan pasangan sebelum/sesudah untuk kolom yang berubah. Alternatif: tidak ada event untuk kategori (log audit tidak lengkap, bertentangan dengan FR-039 dan RISK-016).
6. **Penegakan "hapus karena ada produk".** Usulan: **kunci asing `ON DELETE RESTRICT` yang ditambahkan SPEC-011** dan repositori memetakan pelanggarannya ke `CATEGORY_NOT_EMPTY`; uji penghapusan dengan produk (TC-118) dilengkapi SPEC-011. Alternatif: antarmuka pemeriksa lintas-modul sekarang (menambah port yang akan dihapus lagi saat produk ada di crate yang sama).

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-21 | Dibuat | Neppo, Claude |
