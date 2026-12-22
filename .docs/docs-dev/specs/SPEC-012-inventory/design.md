# Design Document — SPEC-012 Inventori: Stok dan Reservasi

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | 2026-12-22 | Neppo, Claude | Ditinjau |

## Overview

Spec ini memakai pola yang sama dengan `domain-catalog` (domain murni → rencana → use case → event outbox), disesuaikan untuk kebutuhan stok: kebenaran di bawah persaingan. Inti rancangannya enam keputusan:

1. **Keadaan stok berupa angka di satu baris, dijaga kunci baris.** `inventory_stock` menyimpan `on_hand` dan `reserved` per varian; `available` adalah kolom turunan. Setiap operasi mengambil `SELECT … FOR UPDATE` atas baris yang terlibat, **selalu berurut menurut `variant_id`**, lalu menghitung rencana dengan fungsi murni dan menulisnya. Ini sesuai SAD (isolasi `READ COMMITTED` + kunci baris eksplisit) dan membuat TC-009 serta bebas-deadlock bisa dibuktikan.
2. **Reservasi adalah baris, bukan hanya angka.** Tabel `inventory_reservations` (pesanan, varian, jumlah, status) memberi idempotensi per `order_id`, mesin status yang bisa diuji (`reserved → committed | released`, `committed → restocked`), dan sumber kebenaran untuk memeriksa `reserved`. Angka `reserved` di baris stok adalah ringkasan yang dijaga invarian.
3. **Buku mutasi append-only.** Setiap perubahan menulis satu baris `inventory_movements` dengan nilai sesudahnya. Selisih stok bisa ditelusuri, dan "jumlah mutasi = keadaan" menjadi properti yang diuji (TR-01).
4. **Antarmuka `VariantLifecycle` memecah siklus dependensi.** SPEC-011 menjanjikan Katalog memanggil `Inventori::init_stock` (kontrak R3), tetapi graf crate yang berlaku mengizinkan `domain-inventory → domain-catalog` dan melarang siklus. Katalog mendefinisikan antarmuka `VariantLifecycle` (dua operasi, dipanggil di dalam transaksi tulis produk); Inventori mengimplementasikannya; `app-api` merakit keduanya. Atomisitas "varian dibuat ⇔ stok ada" tetap satu transaksi, tanpa mengubah arah dependensi (keputusan terbuka 1).
5. **Kontrak reservasi memakai transaksi pemanggil.** `reserve`, `commit_reservation`, `release_reservation`, dan `restock` menerima `&mut PgConnection` milik use case Penjualan (`context-map` R2, R10) agar pembuatan pesanan + reservasi dan konfirmasi pembayaran + pengurangan stok atomik. Semuanya idempoten per `order_id`.
6. **Komposisi di lapisan API, bukan join lintas konteks.** Daftar stok admin dan ketersediaan publik memerlukan nama produk, SKU, dan daftar varian dari Katalog; `app-api` memanggil Katalog dan Inventori lalu menggabungkan hasilnya. Tidak ada kueri yang menyentuh tabel konteks lain.

Memenuhi Requirement 1–15.

## Architecture

```
backend/crates/domain-inventory/src/
├── lib.rs                      # re-export publik: Inventory, kontrak R2, tipe, error
├── domain/
│   ├── quantity.rs             # Quantity (1..=1000), StockLevel (0..=1_000_000), batas             (R2, R4.2)
│   ├── stock.rs                # Stock, plan_adjust, threshold efektif, crossed_low               (R2, R7, R9)
│   ├── reservation.rs          # ReservationStatus + transisi sah, plan_commit/release/restock      (R5, R6)
│   ├── reserve_plan.rs         # merge_items, lock_order, plan_reserve → ReservePlan/InsufficientStock (R4)
│   ├── movement.rs             # MovementKind, Movement (nilai sesudah), ringkasan                  (R8)
│   └── events.rs               # StokDiubah, StokMenipis (payload)                                  (R13)
├── application/
│   ├── inventory.rs            # Inventory: reserve, commit_reservation, release_reservation, restock,
│   │                           #   available, adjust (batch), set_threshold, get, list, movements
│   └── lifecycle.rs            # impl VariantLifecycle for Inventory                                 (R3, R10)
└── infrastructure/
    └── stock_repo.rs           # SQLx: kunci baris berurut, muat/tulis, kueri daftar, pemetaan pelanggaran

backend/crates/domain-catalog/src/
└── application/lifecycle.rs    # BARU: trait VariantLifecycle, NoopVariantLifecycle, VariantLifecycleError
backend/crates/app-api/src/routes/
├── admin_inventory.rs          # /admin/inventory/* (admin_route; komposisi dengan Katalog)
└── catalog_products_public.rs  # DIUBAH: tambahkan `available` dan `in_stock` (R12)
backend/migrations/<stempel>_inventory_create_tables.sql
```

`domain-inventory` bergantung pada `shared-kernel`, `outbox`, dan `domain-catalog` (sudah diizinkan graf 5.1 `context-map.md`; dipakai untuk `VariantLifecycle` dan `variant_exists`). `domain-catalog` **tidak** bergantung pada Inventori.

### Alur reservasi (dipanggil Penjualan, SPEC-022)

```
begin (milik Penjualan)
  ... baca VariantSnapshot dari Katalog, hitung total ...
  Inventory.reserve(conn, order_id, items)
      merge_items (jumlahkan varian sama, validasi Quantity)
      SELECT … FROM inventory_stock WHERE variant_id = ANY($1) ORDER BY variant_id FOR UPDATE
      SELECT … FROM inventory_reservations WHERE order_id = $2         -- DI SINI, setelah kunci (idempotensi serentak)
      plan_reserve(stocks, existing, items)
          ├─ existing sama persis → Ok(no-op)         existing berbeda → ReservationMismatch
          ├─ ada kekurangan       → Err(InsufficientStock{ semua Shortage })   (tanpa tulis)
          └─ cukup                → ReservePlan{ stock updates, reservations, movements, low_stock_events }
      apply (UPDATE stok, INSERT reservasi, INSERT mutasi) + write_event(StokMenipis)
  ... INSERT pesanan, outbox PesananDibuat ...
commit (milik Penjualan)
```

Pemeriksaan keberadaan reservasi dilakukan **setelah** kunci baris diambil. Dua permintaan serentak dengan `order_id` sama berebut kunci yang sama; yang kedua, setelah yang pertama commit, melihat reservasinya dan menjawab sukses tanpa mengubah apa pun.

### Alur konfirmasi, pelepasan, pengembalian

`commit_reservation`, `release_reservation`, dan `restock` memuat Reservation pesanan `FOR UPDATE`, mengunci baris Stock terkait berurut menurut `variant_id`, memanggil `plan_*` murni, lalu menulis. Mesin status menentukan no-op (sudah di status akhir yang sama) atau penolakan (`ReservationState`).

### Alur penyesuaian admin

`POST /admin/inventory/adjustments` → `begin` → kunci semua baris Stock berurut → `plan_adjust` per butir (semuanya diperiksa sebelum menulis apa pun) → tulis stok, mutasi `adjust`, event `StokDiubah` dan (bila melintasi batas) `StokMenipis` → `commit`.

### Penghubung dengan tulis produk (R3, R10)

```
Products.finish (transaksi tulis produk, sudah memegang kunci penasihat Katalog)
   apply produk/varian
   lifecycle.variants_created(conn, baru)     → INSERT inventory_stock (0,0) + mutasi `initial`
   lifecycle.variants_removing(conn, dihapus) → kunci baris Stock berurut; ada reservasi `reserved` → Err(InUse(ids)) → 409 VARIANT_IN_USE
                                                 selain itu → DELETE stok + mutasi `removed`
   write_event(ProdukDiubah)
   commit
```

Urutan kunci aman: kunci penasihat Katalog hanya diambil oleh penulisan produk, selalu **sebelum** kunci baris Stock; jalur reservasi dan penyesuaian tidak pernah mengambil kunci penasihat. Karena itu tidak ada siklus tunggu (R14.4).

### Alur baca publik

`GET /products/{slug}`: Katalog menghasilkan Public_Product (variants aktif), `app-api` memanggil `Inventory.available(variant_ids)` (satu kueri `WHERE variant_id = ANY($1)`) dan menambahkan `available` per varian. `GET /products`: kartu membawa daftar id varian aktif (tidak diserialisasi); satu panggilan `available` untuk seluruh halaman menghitung `in_stock` per kartu. Tidak ada N+1.

## Components and Interfaces

### C1. Domain murni — R2, R4–R9

```rust
pub struct Quantity(u32);                    // 1..=1_000 (R4.2); Quantity::new(u32) -> Result<_, ValidationError>
pub const MAX_RESERVE_QTY: u32 = 1_000;
pub const MAX_ON_HAND: u32 = 1_000_000;      // batas penyesuaian admin (R2.3)
pub const DEFAULT_LOW_STOCK_THRESHOLD: u32 = 5;

pub struct Stock {
    pub variant_id: VariantId,
    pub on_hand: u32, pub reserved: u32,
    pub low_stock_threshold: Option<u32>,
}
impl Stock {
    pub fn available(&self) -> u32;                         // on_hand - reserved (invarian: reserved <= on_hand)
    pub fn effective_threshold(&self) -> u32;               // R9.1
}

pub enum ReservationStatus { Reserved, Committed, Released, Restocked }
pub struct Reservation { pub order_id: OrderId, pub variant_id: VariantId, pub quantity: Quantity, pub status: ReservationStatus }

pub struct ReserveItem { pub variant_id: VariantId, pub quantity: u32 }   // masukan mentah, divalidasi
pub struct Shortage { pub variant_id: VariantId, pub requested: u32, pub available: u32 }
```

Fungsi murni inti (semua tanpa I/O):

```rust
pub fn merge_items(items: &[ReserveItem]) -> Result<Vec<(VariantId, Quantity)>, ValidationError>;  // R4.2: jumlahkan, urut menurut variant_id, 1..=1000 per hasil gabungan, tidak kosong
pub fn lock_order(ids: &[VariantId]) -> Vec<VariantId>;                                              // unik + naik (R4.4, R7.5, R14.4)
pub fn plan_reserve(stocks: &[Stock], existing: &[Reservation], order: OrderId, items: &[(VariantId, Quantity)])
    -> Result<ReservePlan, ReserveError>;           // InsufficientStock{shortages}, ReservationMismatch, ReservationState
pub fn plan_commit(stocks: &[Stock], existing: &[Reservation]) -> Result<CommitPlan, ReservationError>;     // NoReservation, ReservationState
pub fn plan_release(stocks: &[Stock], existing: &[Reservation]) -> Result<ReleasePlan, ReservationError>;
pub fn plan_restock(stocks: &[Stock], existing: &[Reservation]) -> Result<RestockPlan, ReservationError>;
pub fn plan_adjust(stocks: &[Stock], deltas: &[AdjustItem]) -> Result<AdjustPlan, AdjustError>;             // STOCK_BELOW_RESERVED, > MAX_ON_HAND, duplikat, 0, tidak ada
pub fn crossed_low(before_available: u32, after_available: u32, threshold: u32) -> bool;                    // before > threshold && after <= threshold (R9.2)
```

Setiap `*Plan` berisi: perubahan stok (`variant_id`, `delta_on_hand`, `delta_reserved`), perubahan status Reservation, daftar `Movement` baru (dengan nilai sesudah), dan daftar `LowStock{variant_id, available, threshold}`. Repositori hanya menerapkan rencana; ia tidak memutuskan. Tidak ada `if` aturan bisnis di SQL kecuali batasan `CHECK` sebagai pengaman kedua.

Tabel transisi mesin status (R5, R6):

| Operasi | `reserved` | `committed` | `released` | `restocked` |
|---------|-----------|-------------|-----------|-------------|
| `commit_reservation` | → `committed` | no-op | `ReservationState` | `ReservationState` |
| `release_reservation` | → `released` | `ReservationState` | no-op | `ReservationState` |
| `restock` | `ReservationState` | → `restocked` | `ReservationState` | no-op |

Pesanan dengan baris dalam status campuran: operasi memproses baris yang sah dan gagal bila ada baris dengan status yang tidak sah untuk operasi itu (tabel dibaca per baris; seluruh pesanan dievaluasi dulu, tidak ada penulisan sebagian). Reservation berstatus no-op tidak mengubah stok dan tidak menulis Movement.

### C2. Use case `Inventory` — R3–R10, R12

```rust
pub struct Inventory { pool: PgPool, clock: Arc<dyn Clock> }

impl Inventory {
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>) -> Self;

    // Kontrak R2 (context-map): dipanggil dengan transaksi milik Penjualan; tidak COMMIT.
    pub async fn reserve(&self, conn: &mut PgConnection, order_id: OrderId, items: &[ReserveItem]) -> Result<(), InventoryError>;
    pub async fn commit_reservation(&self, conn: &mut PgConnection, order_id: OrderId) -> Result<(), InventoryError>;
    pub async fn release_reservation(&self, conn: &mut PgConnection, order_id: OrderId) -> Result<(), InventoryError>;
    pub async fn restock(&self, conn: &mut PgConnection, order_id: OrderId) -> Result<(), InventoryError>;

    // Baca (tanpa kunci)
    pub async fn available(&self, ids: &[VariantId]) -> Result<HashMap<VariantId, u32>, InventoryError>;
    pub async fn get(&self, id: VariantId) -> Result<Option<Stock>, InventoryError>;
    pub async fn list(&self, filter: StockFilter, limit: Option<u16>, cursor: Option<&str>) -> Result<StockPage, InventoryError>;
    pub async fn movements(&self, id: VariantId, limit: Option<u16>, cursor: Option<&str>) -> Result<MovementPage, InventoryError>;

    // Admin (membuka transaksi sendiri)
    pub async fn adjust(&self, actor: AdminUserId, items: Vec<AdjustItem>) -> Result<Vec<Stock>, InventoryError>;
    pub async fn set_threshold(&self, actor: AdminUserId, id: VariantId, threshold: Option<u32>) -> Result<Stock, InventoryError>;
}

#[async_trait] impl VariantLifecycle for Inventory { /* R3, R10 */ }
```

Kesalahan (`InventoryError`): `Validation(Vec<FieldError>)`, `InsufficientStock(Vec<Shortage>)`, `ReservationMismatch`, `ReservationState`, `NoReservation`, `StockBelowReserved(Vec<VariantId>)`, `NotFound`, `Database`. Peta HTTP pada bagian Error Handling.

`set_threshold` tidak mengubah `on_hand`/`reserved` dan tidak menulis `StokMenipis` (R9.4); ia menulis Movement? Tidak: Movement hanya mencatat perubahan jumlah; perubahan batas hanya `updated_at`.

### C3. Antarmuka Katalog `VariantLifecycle` — R3, R10 (di `domain-catalog`)

```rust
#[async_trait]
pub trait VariantLifecycle: Send + Sync {
    /// Dipanggil dalam transaksi tulis produk setelah varian baru ditulis.
    async fn variants_created(&self, conn: &mut PgConnection, ids: &[VariantId]) -> Result<(), VariantLifecycleError>;
    /// Dipanggil sebelum varian dihapus; boleh menolak (InUse) atau membersihkan data konteks lain.
    async fn variants_removing(&self, conn: &mut PgConnection, ids: &[VariantId]) -> Result<(), VariantLifecycleError>;
}
pub enum VariantLifecycleError { InUse(Vec<VariantId>), Database(sqlx::Error) }
pub struct NoopVariantLifecycle;     // untuk uji domain-catalog
```

`Products::new(pool, clock, lifecycle: Arc<dyn VariantLifecycle>)` menggantikan fungsi kosong `init_stock`. `CatalogError` mendapat varian `VariantInUse(Vec<VariantId>)` (409 `VARIANT_IN_USE`, `details` memuat id varian). Konsumen lain (Keranjang di SPEC-020, dll.) bisa menambah implementasi lewat komposisi bila kelak perlu; spec ini hanya memasang satu.

### C4. Tambahan baca di Katalog — R11.2, R12

```rust
pub struct VariantBrief { pub variant_id: VariantId, pub product_id: ProductId, pub product_name: String, pub sku: String, pub label: String, pub active: bool }
impl Catalog { // di Products atau fungsi bebas yang dipakai app-api
    pub async fn variant_briefs(&self, ids: &[VariantId]) -> Result<Vec<VariantBrief>, CatalogError>;
    pub async fn variant_ids_of_product(&self, product_id: ProductId) -> Result<Vec<VariantId>, CatalogError>;
}
```

`PublicProductCard` mendapat `active_variant_ids: Vec<VariantId>` bertanda `#[serde(skip)]` (tidak keluar ke JSON). Perubahan ini tambahan dan tidak mengubah kontrak publik SPEC-011.

### C5. Event — R13

Dua jenis baru ditambahkan di `../../context-map.md` 4:

| Event | Versi | Isi payload | Produsen | Konsumen |
|-------|-------|-------------|----------|----------|
| `StokDiubah` | 1 | variant_id, delta, on_hand_before, on_hand_after | Inventori | Audit |
| `StokMenipis` | 1 | variant_id, available, threshold | Inventori | Notifikasi |

`StokMenipis` sudah tercantum di peta; spec ini menetapkan kapan ia ditulis (R9). Aktor `StokMenipis` adalah `system` untuk reservasi/pelepasan dan admin untuk penyesuaian.

### C6. API HTTP — R11, R12

Semua di bawah `/api/v1`, `admin_route`; izin `ProductsRead`/`ProductsWrite` (module-map 2.3: "Admin: produk ... catalog, inventory | `Products*`"). Tidak ada izin baru, jadi `role.rs` tidak berubah.

| Method | Path | Izin | Isi |
|--------|------|------|-----|
| GET | `/admin/inventory/stock` | `ProductsRead` | query `product_id?`, `status?` (`low`/`out`), `limit?`, `cursor?` → `{ items: [StockView], next_cursor }` |
| GET | `/admin/inventory/stock/{variant_id}` | `ProductsRead` | `StockView` |
| PATCH | `/admin/inventory/stock/{variant_id}` | `ProductsWrite` | `{ low_stock_threshold: int \| null }` → `StockView` |
| POST | `/admin/inventory/adjustments` | `ProductsWrite` | `{ items: [{ variant_id, delta, note? }] }` (1–100) → `{ items: [StockView] }` |
| GET | `/admin/inventory/stock/{variant_id}/movements` | `ProductsRead` | query `limit?`, `cursor?` → `{ items: [MovementView], next_cursor }` |

```json
// StockView
{ "variant_id": "…", "on_hand": 12, "reserved": 3, "available": 9,
  "low_stock_threshold": null, "effective_threshold": 5, "low": false,
  "updated_at": "2026-12-22T08:00:00Z",
  "sku": "KAOS-M-HITAM", "label": "M / Hitam", "variant_active": true,
  "product": { "id": "…", "name": "Kaos Polos" } }
// MovementView
{ "id": "…", "kind": "adjust", "delta_on_hand": 10, "delta_reserved": 0,
  "on_hand_after": 12, "reserved_after": 3, "order_id": null, "admin_id": "…", "note": "Barang masuk", "created_at": "…" }
```

Daftar: `app-api` memanggil `Inventory.list` (dengan `variant_ids` dari `Catalog.variant_ids_of_product` bila `product_id` diberikan), lalu `Catalog.variant_briefs` untuk halaman itu. Varian yang Stock-nya ada tetapi Katalog tidak lagi mengenalnya (tidak seharusnya terjadi) ditampilkan tanpa keterangan, bukan error.

Kursor daftar stok: opak, memuat (`available`, `variant_id`) kunci keyset; kursor mutasi memuat (`created_at`, `id`).

Tambahan publik (R12): `GET /products/{slug}` → setiap elemen `variants[]` mendapat `available: int`; `GET /products` → setiap kartu mendapat `in_stock: bool`. Doc_Lint dan klien TypeScript diregenerasi.

## Data Models

Migrasi `backend/migrations/<stempel>_inventory_create_tables.sql`:

```sql
CREATE TABLE inventory_stock (
    variant_id           uuid        PRIMARY KEY,                                   -- tanpa kunci asing lintas konteks
    on_hand              integer     NOT NULL DEFAULT 0 CHECK (on_hand >= 0 AND on_hand <= 100000000),
    reserved             integer     NOT NULL DEFAULT 0 CHECK (reserved >= 0),
    available            integer     GENERATED ALWAYS AS (on_hand - reserved) STORED,
    low_stock_threshold  integer     CHECK (low_stock_threshold IS NULL OR low_stock_threshold BETWEEN 0 AND 100000),
    created_at           timestamptz NOT NULL,
    updated_at           timestamptz NOT NULL,
    CONSTRAINT inventory_stock_reserved_le_on_hand CHECK (reserved <= on_hand)
);
CREATE INDEX inventory_stock_available_idx ON inventory_stock (available, variant_id);

CREATE TABLE inventory_reservations (
    id           uuid        PRIMARY KEY,
    order_id     uuid        NOT NULL,                                              -- tanpa kunci asing ke konteks Penjualan
    variant_id   uuid        NOT NULL,
    quantity     integer     NOT NULL CHECK (quantity BETWEEN 1 AND 1000),
    status       text        NOT NULL CHECK (status IN ('reserved', 'committed', 'released', 'restocked')),
    created_at   timestamptz NOT NULL,
    updated_at   timestamptz NOT NULL,
    CONSTRAINT inventory_reservations_order_variant_uidx UNIQUE (order_id, variant_id)
);
CREATE INDEX inventory_reservations_open_idx ON inventory_reservations (variant_id) WHERE status = 'reserved';

CREATE TABLE inventory_movements (
    id              uuid        PRIMARY KEY,                                        -- UUID v7 (urutan waktu)
    variant_id      uuid        NOT NULL,                                           -- sengaja tanpa kunci asing: riwayat bertahan setelah stok dihapus
    kind            text        NOT NULL CHECK (kind IN ('initial', 'adjust', 'reserve', 'release', 'commit', 'restock', 'removed')),
    delta_on_hand   integer     NOT NULL,
    delta_reserved  integer     NOT NULL,
    on_hand_after   integer     NOT NULL CHECK (on_hand_after >= 0),
    reserved_after  integer     NOT NULL CHECK (reserved_after >= 0),
    order_id        uuid,
    admin_id        uuid,
    note            text        CHECK (note IS NULL OR char_length(note) <= 200),
    created_at      timestamptz NOT NULL
);
CREATE INDEX inventory_movements_variant_idx ON inventory_movements (variant_id, created_at DESC, id DESC);

-- Data awal: stok 0 untuk setiap varian yang sudah ada (R3.5, R14.3). Satu-satunya tempat migrasi ini
-- membaca tabel konteks lain; ia hanya menyalin id dan tidak membuat kunci asing.
INSERT INTO inventory_stock (variant_id, created_at, updated_at)
SELECT id, now(), now() FROM catalog_variants;
INSERT INTO inventory_movements (id, variant_id, kind, delta_on_hand, delta_reserved, on_hand_after, reserved_after, created_at)
SELECT gen_random_uuid(), id, 'initial', 0, 0, 0, 0, now() FROM catalog_variants;
```

Catatan:

- `available` dibuat kolom turunan tersimpan agar bisa diurutkan dan diindeks (`status=low`/`out`, pengurutan Available menaik) tanpa menghitung ulang; PostgreSQL menjaga konsistensinya sehingga tidak ada celah "basi" (berbeda dengan harga ringkasan di Katalog).
- `reserved <= on_hand` dan `on_hand <= 100000000` di basis data adalah pagar longgar (pengaman kedua); batas bisnis 1.000.000 untuk penyesuaian admin dijaga aplikasi (R2.3). Pengembalian stok (`restock`) tidak dibatasi 1.000.000 agar tidak pernah gagal karena batas penyesuaian.
- `inventory_reservations` menyimpan baris riwayat tanpa batas umur (satu per varian per pesanan); ukurannya sebanding dengan jumlah pesanan. Pembersihan arsip bukan bagian spec ini.
- `inventory_movements` tanpa kunci asing dan tanpa `UPDATE`/`DELETE` dari aplikasi; uji arsitektur/SQL tidak mengizinkan keduanya di kode (R8.2).
- Migrasi membaca `catalog_variants` hanya sekali untuk data awal. Kueri aplikasi `domain-inventory` tidak pernah menyentuh tabel `catalog_` (uji lint awalan SQL). Bila lint awalan CI menandai berkas migrasi, pengecualian eksplisit untuk satu pernyataan `INSERT … SELECT` ini dicatat di uji arsitektur.
- Murni penambahan (expand): lolos `gate-migrations`.
- Tidak ada variabel lingkungan baru. `AppState` mendapat `inventory: Inventory`, dan `Products` dirakit dengan `Arc<dyn VariantLifecycle>` yang sama; `app-worker` mendapat `Inventory` yang sama untuk dipakai SPEC-023 (kontrak, belum ada job).

## Correctness Properties

Model referensi: `RefInventory` menyimpan, per varian, daftar mutasi dan reservasi sebagai struktur sederhana dan menghitung `on_hand`, `reserved`, `available` dengan penjumlahan langsung (tanpa optimasi). Uji menjalankan urutan operasi acak pada `RefInventory` dan pada `plan_*` + penerapan di memori, lalu membandingkan hasil tiap langkah dan keadaan akhir.

- **P1 — Invarian stok (R2.2, R14.2):** Untuk setiap urutan operasi acak (penyesuaian, reservasi, konfirmasi, pelepasan, pengembalian, ganti batas), setelah setiap langkah, berhasil atau ditolak, untuk semua varian: `0 ≤ reserved ≤ on_hand` dan `available = on_hand − reserved ≥ 0`. Langkah yang ditolak tidak mengubah keadaan.
- **P2 — Reservasi semua-atau-tidak (R4.1–R4.3):** Untuk setiap himpunan stok dan daftar baris, `plan_reserve` sukses ⇔ untuk setiap varian jumlah gabungan ≤ Available; bila gagal, himpunan `Shortage` sama persis dengan himpunan varian yang kekurangan (dengan `requested` hasil penggabungan dan `available` benar, 0 bila Stock tidak ada), dan tidak ada perubahan stok yang direncanakan.
- **P3 — Penggabungan baris (R4.2):** Untuk setiap daftar baris, `merge_items` tidak bergantung pada urutan masukan, menjumlahkan varian sama, dan `plan_reserve([(v,a),(v,b)])` setara `plan_reserve([(v,a+b)])`; masukan kosong, Quantity 0, atau gabungan > 1.000 ditolak.
- **P4 — Idempotensi (R4.5, R5.2, R6.3):** Untuk setiap operasi dan keadaan, menerapkan operasi yang sama untuk `order_id` yang sama dua kali menghasilkan keadaan yang sama dengan sekali (rencana kedua kosong), kecuali `reserve` dengan himpunan baris berbeda yang selalu `ReservationMismatch`.
- **P5 — Mesin status (R5.3, R6.4):** Untuk setiap status awal dan operasi, hasil sesuai tabel transisi; operasi yang ditolak tidak mengubah apa pun; tidak ada urutan operasi yang dapat memulihkan Reservation `released`/`restocked` menjadi `reserved` atau `committed`.
- **P6 — Konservasi (R5.1, R6, R8.3):** Untuk setiap urutan operasi acak, untuk setiap varian: `on_hand = Σ delta_on_hand` seluruh Movement dan `reserved = Σ delta_reserved` seluruh Movement, dan `reserved` sama dengan jumlah Quantity Reservation berstatus `reserved`; setiap `on_hand_after`/`reserved_after` Movement sama dengan keadaan sesudah operasi itu.
- **P7 — Efek tiap operasi pada Available (R5, R6):** `commit` tidak mengubah Available; `release` menambah Available sebesar Quantity; `restock` menambah Available dan On_Hand sebesar Quantity; `reserve` mengurangi Available sebesar Quantity.
- **P8 — Penyesuaian (R7):** Untuk setiap himpunan stok dan daftar butir, `plan_adjust` sukses ⇔ semua butir bukan nol, ≤ batas mutlak, varian unik dan ada, `on_hand + delta ≥ reserved`, dan `≤ 1.000.000`; bila ada satu butir gagal, tidak ada butir yang direncanakan (atomik) dan kesalahan menunjuk indeks yang benar.
- **P9 — Stok menipis (R9):** Untuk setiap (before, after, threshold), `crossed_low` benar ⇔ `before > threshold ∧ after ≤ threshold`; untuk setiap urutan operasi acak, jumlah event `StokMenipis` per varian sama dengan jumlah lintasan turun yang dihitung model, tidak pernah dua kali berturut-turut tanpa Available naik di atas batas di antaranya, dan `commit` tidak pernah menghasilkannya.
- **P10 — Urutan kunci (R4.4, R7.5, R14.4):** Untuk setiap himpunan id acak (termasuk duplikat), `lock_order` unik, terurut naik, dan permutasi masukan; dua pesanan yang memuat himpunan sama dalam urutan berbeda menghasilkan urutan kunci yang sama.
- **P11 — Setara model (semua):** Hasil tiap langkah (berhasil atau jenis penolakan) dan keadaan akhir identik dengan `RefInventory`.
- **P12 — Penjaga hapus (R10):** Untuk setiap keadaan reservasi, `variants_removing` gagal ⇔ ada varian dengan Reservation `reserved`; bila sukses, Stock varian hilang, Movement `removed` mencatat `on_hand` yang dibuang, dan Reservation tetap.
- **P13 — Konkurensi (integrasi, bukan PBT murni):** Untuk N transaksi serentak yang masing-masing mereservasi sejumlah unit dari himpunan varian (urutan acak), jumlah Quantity yang berhasil ≤ stok awal tiap varian, tidak ada `deadlock_detected`, dan keadaan akhir sama dengan salah satu urutan serial.

## Error Handling

| Situasi | Perilaku | Kode / status |
|---------|----------|---------------|
| Tanpa Session / izin kurang | Ditolak sebelum handler | 401 / 403 `FORBIDDEN` |
| Kolom tak sah (`delta` 0 atau di luar batas, `note` panjang, butir > 100, varian ganda, ambang di luar batas) | Semua kesalahan dikumpulkan dengan jalur kolom | 422 |
| `variant_id` pada butir penyesuaian tidak punya Stock | Tidak ada perubahan | 422 (kolom `items[i].variant_id`, kode `NOT_FOUND`) |
| Penyesuaian membuat `on_hand` < `reserved` | Tidak ada perubahan; menyebut varian | 409 `STOCK_BELOW_RESERVED` |
| Hasil penyesuaian > 1.000.000 | Tidak ada perubahan | 422 (kolom `items[i].delta`) |
| `variant_id` pada jalur tidak punya Stock | — | 404 `NOT_FOUND` |
| Hapus/ubah daftar varian atau hapus produk bila ada reservasi `reserved` | Tidak ada perubahan; `details` memuat `variant_id` | 409 `VARIANT_IN_USE` |
| `reserve`: stok kurang | Tidak ada perubahan; semua Shortage | `InsufficientStock` → 409 `INSUFFICIENT_STOCK` (dipetakan Penjualan, `details.shortages`) |
| `reserve`: daftar kosong / Quantity tak sah | — | `Validation` → 422 |
| `reserve`: `order_id` sama, baris berbeda | Tidak ada perubahan | `ReservationMismatch` → 500 `INTERNAL_ERROR` (bug pemanggil; dicatat berisi id) |
| Operasi pada status reservasi tak sah | Tidak ada perubahan | `ReservationState` → 409 `CONFLICT` (pemanggil menentukan pesan) |
| `commit`/`release`/`restock` untuk pesanan tanpa reservasi | Tidak ada perubahan | `NoReservation` → 409 `CONFLICT` |
| `cursor` tidak sah | — | 422 (kolom `cursor`) |
| Kesalahan basis data / kegagalan menulis event | Transaksi dibatalkan | 500 `INTERNAL_ERROR` |
| `deadlock_detected` (seharusnya mustahil) | Transaksi dibatalkan; satu percobaan ulang otomatis untuk penyesuaian admin; jalur reservasi dikembalikan sebagai 500 dan dicatat | 500 `INTERNAL_ERROR` |

Prinsip: gagal tertutup dan atomik untuk data; tidak ada penulisan sebagian. Pesan untuk pengguna tidak membocorkan nama tabel atau SQL. Kegagalan di Inventori tidak boleh menyebabkan penjualan menyimpan pesanan tanpa reservasi karena keduanya satu transaksi pemanggil (ADR-014 tidak relevan: ini jalur sinkron, bukan pekerja).

## Testing Strategy

ID uji baru melanjutkan TC-145 dan ditambahkan ke `../../05-rencana-uji.md`.

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-146 | P1, P2, P3: invarian, reservasi semua-atau-tidak, penggabungan baris | Unit (PBT) | R2, R4 |
| TC-147 | P4, P5, P7: idempotensi, mesin status, efek tiap operasi | Unit (PBT) | R5, R6 |
| TC-148 | P6, P11: konservasi/buku mutasi dan kesetaraan dengan `RefInventory` | Unit (PBT) | R8, semua |
| TC-149 | P8, P9, P10: penyesuaian batch, stok menipis, urutan kunci | Unit (PBT) | R7, R9, R4.4 |
| TC-150 | TC-009 (integrasi): N transaksi serentak berebut stok terakhir (dan N lebih kecil dari stok); tepat sesuai stok yang berhasil, stok tidak negatif, `reserved` sama dengan jumlah reservasi | Integrasi (`#[sqlx::test]`) | R4.3, R4.4, R15.2 |
| TC-151 | P13: pesanan multi-varian dengan urutan varian berlawanan serentak (tanpa deadlock); reservasi serentak dengan penyesuaian, pelepasan, dan penghapusan varian | Integrasi | R4.4, R7.5, R10.5, R14.4 |
| TC-152 | Siklus hidup dengan PostgreSQL: reserve → commit → restock; reserve → release; idempotensi panggilan ganda dan serentak; `ReservationMismatch`/`State`/`NoReservation`; padanan tingkat-inventori TC-008 (reservasi mengurangi Available, konfirmasi menjadi pengurangan permanen) dan TC-026 (pelepasan) | Integrasi | R4–R6 |
| TC-153 | Penyesuaian admin lewat API: batch atomik (satu butir gagal → tidak ada yang berubah), `STOCK_BELOW_RESERVED`, batas, varian tak ada, catatan, Movement dan event `StokDiubah`; PATCH ambang; riwayat berpaginasi | Integrasi (HTTP) | R7, R8, R11, R13 |
| TC-154 | Stok menipis: event hanya saat melintasi batas turun, tidak berulang, tidak saat `commit`, batas bawaan dan khusus, atomik dengan perubahan (kegagalan tulis event membatalkan) | Integrasi | R9, R13 |
| TC-155 | `VariantLifecycle` dengan `Products`: buat produk 3 varian → 3 Stock 0; tambah varian lewat PATCH; hapus varian/produk saat ada reservasi → 409 `VARIANT_IN_USE` tanpa perubahan; hapus tanpa reservasi → Stock hilang dan Movement `removed`; kegagalan hook membatalkan penulisan produk; data awal migrasi | Integrasi | R3, R10 |
| TC-156 | API publik: `available` per varian dan `in_stock` per kartu mengikuti stok; produk habis tetap tampil; tidak ada `on_hand`/`reserved` di JSON | Integrasi | R12 |
| TC-157 | Otorisasi per peran untuk semua rute `/admin/inventory` (Pemilik, Admin, Staf: baca saja), CSRF, kesalahan kolom bersarang, pemetaan error | Integrasi | R11.3–R11.5, R15.5 |
| TC-158 | Pelanggaran langsung ke tabel ditolak basis data (`reserved > on_hand`, negatif, reservasi ganda, status tak sah, mutasi dengan kind tak sah); `gate-migrations` | Integrasi + CI | R14 |
| TC-159 | OpenAPI, Doc_Lint, klien TypeScript; uji arsitektur (`inventory_`, graf crate: `domain-catalog` tidak bergantung pada `domain-inventory`); `gate-openapi` | CI | R11.7, R15.4, R15.6 |
| TC-160 | Cakupan ≥ 95 % (modul `domain/` 100 %), skor mutasi `domain/` ≥ 90 %, dokumentasi item `pub` | CI | R1.5, R15.3 |
| TC-161 | Kinerja ringan: `reserve` 10 baris dengan 50 transaksi serentak (laporan p95 di PR) | Kinerja | R15.7 |

TC-008 (E2E: buat pesanan lalu konfirmasi pembayaran) memerlukan checkout dan pembayaran sehingga dipenuhi SPEC-022/024/026 di tingkat E2E; SPEC-012 menyediakan padanan tingkat inventori di TC-152. TC-009 dipenuhi langsung di tingkat integrasi oleh TC-150. TC-026 (pembatalan otomatis melepas reservasi) diselesaikan SPEC-023, dengan `release_reservation` diuji di TC-152.

## Keputusan terbuka

Enam keputusan menunggu Neppo. Tiap butir punya usulan (yang dipakai dokumen ini bila disetujui).

1. **Cara Katalog menyiapkan stok varian baru tanpa siklus dependensi.** Usulan: antarmuka `VariantLifecycle` di `domain-catalog`, diimplementasikan `domain-inventory`, dirakit di `app-api`/`app-worker` (C3); atomik dan graf crate tidak berubah. Alternatif: baris stok dibuat malas saat pertama disentuh (tanpa antarmuka, tetapi tak ada penjaga hapus yang andal dan "varian tanpa stok" jadi keadaan umum), atau mengizinkan `domain-catalog → domain-inventory` dan mengubah arah `inventory → catalog` (membutuhkan ADR dan mengubah graf yang sudah berlaku).
2. **Aturan penjaga penghapusan.** Usulan: hapus varian atau produk **ditolak hanya bila ada reservasi aktif** (pesanan belum dibayar); sisa On_Hand dibuang dengan Movement `removed` (R10.3). Alternatif: ditolak juga bila `on_hand > 0` (lebih aman, tetapi admin wajib mengosongkan stok dulu dengan penyesuaian −N sebelum menghapus).
3. **Seberapa banyak stok diperlihatkan ke pembeli.** Usulan: jumlah tepat (`available`) per varian di detail produk (US-02 menyebut "stok varian") dan `in_stock` di kartu. Alternatif: hanya status (`in_stock` / `low` / `out`) atau jumlah dibatasi (mis. "10+") untuk menyamarkan angka asli.
4. **Batas stok menipis.** Usulan: per varian, kosong berarti bawaan tetap 5, bisa diubah lewat `PATCH`. Alternatif: satu batas global di pengaturan toko (menunggu SPEC-033), atau batas per produk.
5. **Stok awal varian baru.** Usulan: 0 (varian belum bisa dibeli sampai stok diisi lewat `POST /admin/inventory/adjustments`, yang menerima banyak varian sekaligus); layar admin SPEC-014 memanggilnya setelah produk dibuat. Alternatif: tambahkan kolom `stock` pada `VariantInput` produk (satu kirim, tetapi mengubah API SPEC-011 dan membuat Katalog tahu soal stok).
6. **Produk yang stoknya habis.** Usulan: tetap tampil di toko dengan tanda "Habis" (`in_stock = false`; tampilan di SPEC-013) agar halaman dan tautan tidak hilang. Alternatif: disembunyikan dari daftar dan detail publik sampai stok kembali.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-22 | Dibuat | Neppo, Claude |
