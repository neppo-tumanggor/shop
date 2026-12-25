# Context Map — Platform Toko Online v1.0

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.6 | 2026-12-21 | Neppo | Draf |

> Rincian dari `domain-map.md` bagian 3. Dokumen ini menetapkan **siapa bergantung pada siapa**, **pola hubungannya**, **kontrak yang dipertukarkan**, dan **aturan dependensi kode** yang diperiksa otomatis.
>
> Konteks proyek: satu tim (Neppo + AI agent), satu repositori, satu basis data PostgreSQL. Batas konteks dijaga di tingkat kode (crate Rust dan skema/tabel), bukan dengan layanan terpisah.

## 1. Gambaran peta

```
                               [Frontend Next.js]
                                      │  OHS + PL (REST/OpenAPI)
                                      ▼
                                  [app-api] ── memanggil use case ──┐
                                                                     │
   U = upstream (hulu), D = downstream (hilir)                       ▼
                                                                     
  ┌──────────────┐ U        D ┌──────────────┐ D        U ┌──────────────┐
  │   Katalog    ├───CS──────►│  Penjualan   │◄─────CS────┤  Inventori   │
  └──────┬───────┘            │   (inti)     │            └──────▲───────┘
         │ U                  └┬───┬───┬───┬─┘                   │ D
         │ CS                  │   │   │   │                     │ CS (varian ada?)
         ▼ D                   │   │   │   │              ┌──────┴───────┐
  ┌──────────────┐  D◄──CS──U  │   │   │   └──CS──U───────┤   Katalog    │
  │  Keranjang   ├─────────────┘   │   │       Promosi    └──────────────┘
  └──────────────┘                 │   │
         Pengiriman U──CS──────────┘   └──CS (D)──► Pembayaran ──ACL──► [Penyedia pembayaran]
         Pelanggan  U──CS──► Penjualan

  Semua konteks ──PL (event via outbox)──► Notifikasi ──ACL──► [Server SMTP]
  Semua aksi admin ──PL (event)──► Audit
  Akses admin ──OHS──► app-api (pemeriksaan izin semua endpoint admin)
  Toko ──OHS──► semua konteks (pengaturan, baca saja)
  Penjualan, Katalog ──CF──► Pelaporan (model baca)
  shared-kernel ── SK ── dipakai semua konteks
```

Singkatan pola: **CS** Customer–Supplier, **ACL** Anticorruption Layer, **OHS** Open Host Service, **PL** Published Language, **CF** Conformist, **SK** Shared Kernel.

## 2. Daftar hubungan

| # | Hulu (U) | Hilir (D) | Pola | Sinkron/asinkron | Dalam transaksi yang sama? |
|---|----------|-----------|------|------------------|---------------------------|
| R1 | Katalog | Penjualan | CS | Sinkron (panggilan fungsi) | Baca saja, di dalam transaksi checkout |
| R2 | Inventori | Penjualan | CS | Sinkron | **Ya** (reservasi, pengurangan, pelepasan) |
| R3 | Inventori | Katalog | CS (antarmuka milik Katalog) | Sinkron | **Ya** (`VariantLifecycle`: stok awal dan penjaga hapus varian; SPEC-012) |
| R4 | Katalog | Keranjang | CS | Sinkron | Tidak |
| R5 | Keranjang | Penjualan | CS | Sinkron | Ya (keranjang dikosongkan setelah pesanan dibuat) |
| R6 | Pengiriman | Penjualan | CS | Sinkron | Ya (hitung ongkir saat checkout) |
| R7 | Promosi | Penjualan | CS | Sinkron | **Ya** (pemakaian kuota kupon) |
| R8 | Pelanggan | Penjualan | CS | Sinkron | Baca saja |
| R9 | Penjualan | Pembayaran | CS | Sinkron (buat tagihan) + event | Ya |
| R10 | Pembayaran | Penjualan | PL (event) + perintah | Sinkron dalam use case konfirmasi | **Ya** |
| R11 | Penyedia pembayaran luar | Pembayaran | **ACL** | Sinkron/webhook (1.x) | Tidak |
| R12 | Semua konteks | Notifikasi | **PL** (event outbox) | **Asinkron** | Event ditulis di transaksi sumber; dikirim belakangan |
| R13 | Notifikasi | Server SMTP | **ACL** | Asinkron, dengan coba ulang | Tidak |
| R14 | Semua aksi admin | Audit | **PL** (event outbox) | Asinkron (diproses cepat) | Event ditulis di transaksi sumber |
| R15 | Akses admin | app-api | **OHS** | Sinkron (middleware) | Tidak |
| R16 | Toko | Semua konteks | **OHS** | Sinkron (baca, di-cache di memori) | Tidak |
| R17 | Penjualan, Katalog | Pelaporan | **CF** | Baca langsung (view/kueri baca) | Tidak |
| R18 | app-api | Frontend Next.js | **OHS + PL** | Sinkron (HTTP/JSON) | Tidak |
| R19 | shared-kernel | Semua konteks | **SK** | — | — |

## 3. Kontrak per hubungan

Kontrak ditulis sebagai fungsi layanan publik di crate hulu (gaya Rust, disederhanakan). Konteks hilir **hanya** memakai fungsi dan tipe ini, tidak menyentuh tabel atau struct internal hulu.

### R1 Katalog → Penjualan
```rust
fn get_variants_for_checkout(ids: &[VariantId]) -> Result<Vec<VariantSnapshot>>;
// VariantSnapshot { variant_id, product_id, product_name, variant_label, sku, price: Rupiah, weight_gram, active }
```
- Penjualan menyalin `VariantSnapshot` ke `OrderItem`. Perubahan produk sesudahnya tidak memengaruhi pesanan.
- Varian nonaktif atau tidak ditemukan → checkout ditolak dengan error yang menyebut varian mana.

### R2 Inventori → Penjualan
```rust
fn reserve(tx, order_id: OrderId, items: &[ReserveItem]) -> Result<(), InventoryError>;  // InsufficientStock | ReservationMismatch | ReservationState
fn commit_reservation(tx, order_id: OrderId) -> Result<(), InventoryError>;   // saat pembayaran dikonfirmasi
fn release_reservation(tx, order_id: OrderId) -> Result<(), InventoryError>;  // saat pesanan dibatalkan
fn restock(tx, order_id: OrderId) -> Result<(), InventoryError>;              // batal setelah dibayar
fn available(ids: &[VariantId]) -> Result<HashMap<VariantId, u32>, InventoryError>;  // baca saja
```
- Dipanggil dengan transaksi (`tx`) milik use case Penjualan, dengan kunci baris (`SELECT ... FOR UPDATE`) urut berdasarkan `VariantId` untuk mencegah deadlock.
- `InsufficientStock` membawa daftar varian dan sisa stok tersedia.
- Operasi idempoten per `order_id` (panggilan kedua dengan isi sama tidak mengubah apa pun; isi berbeda → `ReservationMismatch`, status tidak cocok → `ReservationState`, tanpa reservasi → `NoReservation`).
- `InventoryError` mengimplementasikan `DomainError`; pemanggil memetakan ke HTTP lewat `app-api`.

### R3 Inventori → Katalog (`VariantLifecycle`)
```rust
#[async_trait]
trait VariantLifecycle {                       // dimiliki domain-catalog, diimplementasi domain-inventory
    async fn variants_created(&self, tx, ids: &[VariantId]) -> Result<(), VariantLifecycleError>;   // stok awal 0 + mutasi `initial`
    async fn variants_removing(&self, tx, ids: &[VariantId]) -> Result<(), VariantLifecycleError>;  // tolak bila ada reservasi `reserved` (InUse)
}
```
Katalog memanggilnya di dalam transaksi tulis produk (perintah, bukan event), sehingga kegagalan membatalkan seluruh tulis produk. Antarmuka dimiliki Katalog agar tidak ada siklus dependensi (`domain-inventory → domain-catalog`; Katalog tidak mengenal Inventori). `AppState` merakit `Arc<dyn VariantLifecycle>`. Penjaga memetakan ke 409 `VARIANT_IN_USE`.

### R4 Katalog → Keranjang
```rust
fn get_variants_for_display(ids: &[VariantId]) -> Result<Vec<VariantDisplay>>;
```
Keranjang menyimpan hanya `VariantId` dan jumlah; harga selalu dibaca ulang dari Katalog.

### R5 Keranjang → Penjualan
```rust
fn take_items(cart_id) -> Result<Vec<(VariantId, Qty)>>;
fn clear(tx, cart_id) -> Result<()>;
```

### R6 Pengiriman → Penjualan
```rust
fn quote(destination: &Address) -> Result<ShippingQuote>;
// ShippingQuote::Fixed(Rupiah) | ShippingQuote::NeedsManual
fn set_manual_fee(tx, order_id, fee: Rupiah) -> Result<()>;
fn set_tracking(tx, order_id, courier, tracking_number) -> Result<()>;
```
- `NeedsManual` → Penjualan membuat pesanan dengan status "Menunggu ongkir" (BR-008).

### R7 Promosi → Penjualan
```rust
fn validate(code, subtotal: Rupiah, customer: Option<CustomerId>) -> Result<Discount, CouponError>;
fn redeem(tx, code, order_id) -> Result<()>;      // kurangi kuota, idempoten
fn revert(tx, order_id) -> Result<()>;            // saat batal
```

### R8 Pelanggan → Penjualan
```rust
fn get_checkout_profile(customer_id) -> Result<CheckoutProfile>; // nama, email, ponsel, alamat tersimpan
```
Pembeli tamu: data kontak disimpan di pesanan itu sendiri, bukan di Pelanggan.

### R9 Penjualan → Pembayaran
```rust
fn create_payment(tx, order_id, amount: Rupiah, method: PaymentMethod) -> Result<PaymentInstructions>;
fn update_amount(tx, order_id, amount: Rupiah) -> Result<()>; // setelah ongkir manual diisi
```

### R10 Pembayaran → Penjualan (konfirmasi)
Use case `ConfirmPayment` di lapisan aplikasi menjalankan dalam **satu transaksi**:
1. `Payment::confirm(by_admin)` — validasi status dan izin (BR-005)
2. `Order::mark_paid()` — transisi status sah
3. `Inventory::commit_reservation(order_id)`
4. Tulis event `PembayaranDikonfirmasi` ke outbox

Jika salah satu gagal, semuanya dibatalkan.

### R11 Penyedia pembayaran → Pembayaran (ACL)
```rust
trait PaymentProvider {
    const ID: &'static str;
    fn create_payment(&self, req: CreatePaymentRequest) -> Result<ProviderPayment>;
    fn handle_callback(&self, raw: RawCallback) -> Result<ProviderEvent>; // verifikasi tanda tangan di sini
    fn get_status(&self, provider_ref: &str) -> Result<ProviderStatus>;
    fn refund(&self, provider_ref: &str, amount: Rupiah) -> Result<()> { Err(NotSupported) }
}
```
- Plugin menerjemahkan istilah dan status penyedia ke `ProviderEvent` internal (`Paid`, `Failed`, `Expired`). Model penyedia tidak pernah bocor ke Penjualan.
- Plugin v1.0: `ManualTransfer` (bukti diunggah, dikonfirmasi admin).

### R12 dan R14 Event → Notifikasi dan Audit (PL)
Lihat katalog event di bagian 4. Pengiriman event: pola **transactional outbox**. Konsumen `Cache_Refresher` (`app-worker`, SPEC-013) menerima `ProdukDiubah`, `KategoriDiubah`, `StokDiubah`, dan `StokMenipis`, lalu memanggil `POST /internal/revalidate` pada Next.js lewat loopback (rahasia `REVALIDATE_SECRET`).
- Tabel `outbox_events`: definisi lengkap (kolom, indeks, batasan) ada di `specs/SPEC-004-outbox/design.md` bagian Data Models dan migrasi `backend/migrations/*_outbox_create_events.sql`; di sini hanya amplop event (bagian 4) yang menjadi kontrak antar konteks.
- Pekerja latar (`outbox_dispatch`) meminjam (Lease) event yang jatuh tempo, memanggil konsumen di luar transaksi, mencatat konsumen yang sudah berhasil (`delivered_to`), dan mencoba ulang dengan jeda `min(2 detik × 2^(n−1), 15 menit)` sampai usia event 72 jam, lalu event ditandai mati.
- Konsumen harus **idempoten** (memakai `event.id`); pengiriman minimal sekali.

### R13 Notifikasi → SMTP (ACL)
- Adaptor `Mailer` dengan satu operasi `send(EmailMessage)`. Detail SMTP (host, port, TLS) tersembunyi di adaptor.
- Gagal kirim → coba ulang hingga 5 kali (1, 5, 15, 60, 240 menit), lalu ditandai gagal dan tampil di admin.

### R15 Akses admin → app-api (OHS)
```rust
fn authenticate(session_token) -> Result<AdminPrincipal>;
fn authorize(principal: &AdminPrincipal, permission: Permission) -> Result<()>;
```
- Setiap rute admin menyatakan `Permission` yang dibutuhkan (mis. `OrdersConfirmPayment`). Diperiksa satu middleware.

### R16 Toko → semua konteks (OHS)
```rust
fn settings() -> Arc<StoreSettings>; // di-cache, disegarkan saat PengaturanDiubah
```

### R17 Pelaporan (CF)
- Membaca lewat view PostgreSQL `report_sales_daily`, `report_top_products`. Tidak menulis apa pun.

### R18 app-api → Frontend (OHS + PL)
- REST/JSON dengan skema **OpenAPI 3** yang dihasilkan dari kode Rust (mis. `utoipa`). Frontend memakai klien bertipe yang dihasilkan dari skema itu.
- Versi API di path (`/api/v1`). Perubahan yang merusak hanya di versi baru.
- Format error seragam: `{ "code": "INSUFFICIENT_STOCK", "message": "...", "details": {...} }`.

### R19 shared-kernel (SK)
Hanya berisi: `Rupiah` (bilangan bulat, operasi aman), ID bertipe (`OrderId`, `VariantId`, ...), `Clock` (waktu yang bisa disimulasikan untuk uji), tipe error dasar, `Address`. Perubahan di sini dianggap perubahan besar dan wajib ditinjau.

## 4. Katalog event (published language)

Semua event punya amplop yang sama:
```json
{ "id": "uuid", "type": "PembayaranDikonfirmasi", "version": 1,
  "occurred_at": "2026-12-20T08:00:00Z", "actor": { "kind": "admin|customer|system", "id": "uuid|null" },
  "payload": { ... } }
```

| Event | Versi | Isi payload | Produsen | Konsumen |
|-------|-------|-------------|----------|----------|
| `PesananDibuat` | 1 | order_id, order_number, total, status, customer_email | Penjualan | Notifikasi |
| `PesananMenungguOngkir` | 1 | order_id, order_number | Penjualan | Notifikasi |
| `OngkirDiisi` | 1 | order_id, shipping_fee, new_total | Pengiriman | Notifikasi, Audit |
| `BuktiPembayaranDiunggah` | 1 | order_id, payment_id | Pembayaran | Notifikasi |
| `PembayaranDikonfirmasi` | 1 | order_id, payment_id, amount, confirmed_by | Pembayaran | Notifikasi, Audit |
| `PembayaranDitolak` | 1 | order_id, payment_id, reason, rejected_by | Pembayaran | Notifikasi, Audit |
| `PesananDikirim` | 1 | order_id, courier, tracking_number | Pengiriman | Notifikasi, Audit |
| `PesananSelesai` | 1 | order_id, completed_by (admin/system) | Penjualan | Audit |
| `PesananDibatalkan` | 1 | order_id, reason (timeout/admin/customer), cancelled_by | Penjualan | Notifikasi, Audit |
| `StokMenipis` | 1 | variant_id, available, threshold | Inventori | Notifikasi |
| `StokDiubah` | 1 | variant_id, kind, delta_on_hand, delta_reserved, on_hand, reserved (tanpa `note`) | Inventori | Audit, Pelaporan |
| `ProdukDiubah` | 1 | product_id, action (created/updated/deleted), changes (kolom produk: [sebelum, sesudah]), variants (added/removed/changed dengan sku dan perubahan price, weight_gram, active, sku, options), images ([sebelum, sesudah] daftar id) | Katalog | Audit |
| `KategoriDiubah` | 1 | category_id, action (created/updated/moved/reordered/deleted), changes (kolom: [sebelum, sesudah]); `reordered`: parent_id dan order | Katalog | Audit |
| `PelangganMemintaHapusData` | 1 | customer_id | Pelanggan | Audit |
| `AdminMasuk` | 1 | admin_id, ip_masked, user_agent | Akses admin | Audit |
| `AdminGagalMasuk` | 1 | email_masked, ip_masked, user_agent, reason | Akses admin | Audit |
| `AdminKeluar` | 1 | admin_id | Akses admin | Audit |
| `AdminDibuat` | 1 | admin_id, email_masked, role | Akses admin | Audit |
| `AdminDiubah` | 1 | admin_id, changes (peran, aktif) | Akses admin | Audit |
| `AdminKataSandiDiubah` | 1 | admin_id, by (self/owner_reset) | Akses admin | Audit |
| `AdminTotpDiubah` | 1 | admin_id, action (enrolled/reset) | Akses admin | Audit |
| `PengaturanDiubah` | 1 | section, changes | Toko | Audit, Toko (segarkan cache) |

Aturan versi event:
- Menambah kolom opsional → versi tetap.
- Mengubah atau menghapus kolom → versi naik; konsumen mendukung versi lama sampai semua event lama selesai diproses.
- Payload **tidak** berisi data pribadi lengkap selain yang dibutuhkan konsumen (mis. email untuk Notifikasi).

## 5. Arah dependensi crate

### 5.1 Graf yang diizinkan
```
app-api ──────► semua crate domain + notification + reporting
app-worker ───► domain-sales, domain-inventory, domain-payment, notification, domain-audit,
                domain-admin-access (job pembersihan sesi), domain-catalog (job `image_gc`, SPEC-011)

domain-sales ─► domain-catalog, domain-inventory, domain-cart, domain-shipping,
                domain-promotion, domain-customer, domain-payment
domain-cart ──► domain-catalog
domain-inventory ─► domain-catalog
payment-manual ─► domain-payment
reporting ────► (hanya basis data, tanpa crate domain)

semua crate ──► shared-kernel
domain-admin-access, domain-store ──► secret-box (enkripsi rahasia; secret-box ──► shared-kernel)
semua crate domain ──► outbox (hanya untuk menulis event)
domain-catalog ──► file-store (penyimpanan berkas gambar; ADR-017); app-api, app-worker merakit `FileStore`
app-api, app-worker ──► supervisor (crate domain tidak bergantung pada supervisor)
notification, domain-audit ──► outbox (membaca event)
```

### 5.2 Larangan
- Crate domain **tidak boleh** bergantung pada `app-api`, `app-worker`, `axum`, atau kode HTTP.
- `domain-catalog`, `domain-payment`, `domain-shipping`, `domain-promotion`, `domain-customer` **tidak boleh** bergantung pada `domain-sales` (arah selalu ke Penjualan, bukan dari Penjualan ke hulu).
- Tidak ada konteks yang bergantung pada `notification` atau `domain-audit`; keduanya hanya mendengarkan event.
- Tidak ada siklus dependensi.
- Kueri SQL di sebuah crate hanya menyentuh tabel milik konteksnya (awalan nama tabel per konteks, mis. `catalog_products`, `sales_orders`).

### 5.3 Penegakan otomatis
- Uji arsitektur di CI membaca `cargo metadata` dan gagal bila ada dependensi di luar graf 5.1.
- Lint SQL sederhana di CI memeriksa awalan tabel per crate.
- Pelanggaran hanya boleh lewat ADR baru di `../04-arsitektur.md`.

## 6. Sistem luar

| Sistem luar | Konteks yang berhubungan | Pola | Catatan |
|-------------|--------------------------|------|---------|
| Server SMTP klien | Notifikasi | ACL | Kredensial terenkripsi (Toko) |
| Penyedia pembayaran (1.x) | Pembayaran | ACL | Lewat trait `PaymentProvider` |
| API kurir (1.x) | Pengiriman | ACL | Implementasi baru untuk `quote` |
| Bank (mutasi rekening) | — | Manual | Admin mencocokkan sendiri (RISK-007) |
| Penyimpanan file lokal | Pembayaran, Katalog | Adaptor `FileStore` | Bisa diganti object storage nanti |

## 7. Evolusi

- Jika suatu hari dipecah menjadi layanan terpisah, batas hubungan di dokumen ini menjadi batas layanan: panggilan sinkron menjadi API, outbox menjadi antrean pesan.
- Hubungan R2 dan R10 (transaksi bersama) adalah yang paling sulit dipisah; keduanya sengaja dibiarkan dalam satu basis data di v1.x.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
| 0.2 | 2026-12-20 | Tambah crate infrastruktur outbox ke graf dependensi (dari module map) | Neppo, Claude |
| 0.3 | 2026-12-20 | Isolasi kegagalan ala Erlang/OTP (ADR-014) | Neppo, Claude |
| 0.4 | 2026-12-20 | R12: definisi tabel outbox diganti rujukan ke SPEC-004 (selaras implementasi) | Claude |
| 0.5 | 2026-12-20 | SPEC-006: katalog event admin, graf `secret-box` dan `app-worker → domain-admin-access` (ADR-015) | Neppo, Claude |
| 0.6 | 2026-12-21 | SPEC-011: `ProdukDiubah` lengkap, crate `file-store`, `app-worker → domain-catalog` (job `image_gc`) | Claude |
| 0.7 | 2026-12-22 | SPEC-012: R3 menjadi antarmuka `VariantLifecycle`; R2 mencantumkan `OrderId`, tipe galat, idempoten; event `StokDiubah` dan aturan `StokMenipis` (hanya saat melintasi batas) | Claude |
| 0.8 | 2026-12-25 | SPEC-013: konsumen `Cache_Refresher` untuk event katalog dan stok | Claude |
