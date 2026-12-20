# Design Document — SPEC-002 Shared kernel

| Versi | Tanggal | Penulis | Status |
|-------|---------|---------|--------|
| 0.1 | 2026-12-20 | Neppo | Ditinjau |

## Overview

`shared-kernel` adalah crate perpustakaan murni (tanpa I/O) yang berisi value object bersama: `Rupiah`, ID bertipe, `Clock`, `Address`, `NonEmptyString`, kontrak error dasar, dan paginasi kursor. Semua crate lain bergantung padanya (`../../context-map.md` 5.1), sedangkan crate ini tidak bergantung pada crate internal apa pun. Karena perubahan di sini berdampak ke semua konteks, API publiknya sengaja kecil, setiap tipe menjaga invariannya saat dibuat (*parse, don't validate*), dan pengujiannya paling ketat di repositori.

Memenuhi Requirement 1–9.

## Architecture

```
backend/crates/shared-kernel/
├── Cargo.toml          # [lints] workspace = true; fitur: serde (bawaan), sqlx (opsional)
└── src/
    ├── lib.rs          # re-export publik saja
    ├── money.rs        # Rupiah, BasisPoints, MoneyError          (Req 2)
    ├── ids.rs          # makro define_id!, semua ID agregat       (Req 3)
    ├── clock.rs        # Clock, SystemClock, ManualClock, Timestamp (Req 4)
    ├── address.rs      # Address, AddressInput, Phone, PostalCode, RegionKey (Req 5)
    ├── text.rs         # NonEmptyString                           (Req 6)
    ├── error.rs        # ErrorKind, DomainError, ValidationError  (Req 7)
    └── pagination.rs   # PageRequest, Page<T>, Cursor             (Req 8)
```

Posisi dalam peta: `../../domain-map.md` bagian 8 (`shared-kernel/`), `../../context-map.md` R19 (SK), `../../module-map.md` 2.2 baris pertama. Crate ini tidak punya tabel, rute, atau job.

Struktur domain/application/infrastructure dari `module-map.md` 2.1 **tidak** dipakai di sini, karena seluruh isinya adalah lapisan domain.

## Components and Interfaces

### Dependensi yang diizinkan (Req 1.3, 1.4)

| Crate | Fitur | Alasan |
|-------|-------|--------|
| `uuid` | `v7`, `serde` | ID UUID v7 |
| `thiserror` 2.x | — | Error bertipe |
| `serde` | `derive` | Serialisasi JSON (fitur `serde`, bawaan) |
| `chrono` | `serde`, tanpa `clock` di `domain` kecuali `SystemClock` | Waktu UTC; lihat Keputusan terbuka 2 |
| `chrono-tz` | — | Konversi ke `Asia/Jakarta` |
| `base64` | — | Kursor paginasi |
| `sqlx` | `postgres`, `uuid`, `chrono` (fitur opsional `sqlx`) | Lihat Keputusan terbuka 3 |
| `proptest` | dev-dependency | Uji berbasis properti |

Architecture_Test (SPEC-001 C3) ditambah satu aturan: daftar dependensi normal `shared-kernel` harus subset tabel di atas, dan tidak boleh ada dependensi ke crate workspace. Pesan gagal: `shared-kernel hanya boleh bergantung pada daftar izin SPEC-002 (context-map R19)`.

### C1. `money` (Req 2)

```rust
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Rupiah(i64);                        // invarian: 0 <= nilai

pub struct BasisPoints(u16);                   // invarian: 0..=10_000 (100,00 %)

impl Rupiah {
    pub const ZERO: Rupiah;
    pub fn new(value: i64) -> Result<Self, MoneyError>;          // MONEY_NEGATIVE
    pub fn value(self) -> i64;
    pub fn checked_add(self, other: Rupiah) -> Result<Self, MoneyError>;   // MONEY_OVERFLOW
    pub fn checked_sub(self, other: Rupiah) -> Result<Self, MoneyError>;   // MONEY_NEGATIVE
    pub fn saturating_sub(self, other: Rupiah) -> Self;          // minimal 0
    pub fn checked_mul_qty(self, qty: u32) -> Result<Self, MoneyError>;   // MONEY_OVERFLOW
    pub fn percent_off(self, rate: BasisPoints) -> Rupiah;       // floor(nilai * bp / 10_000), dihitung di i128
    pub fn sum<I: IntoIterator<Item = Rupiah>>(items: I) -> Result<Self, MoneyError>;
}
impl Display for Rupiah  // "Rp 1.250.000"
```

- Tidak ada `impl Add/Sub/Mul` (Req 2.6). `percent_off` memakai `i128` sementara agar perkalian tidak overflow, lalu hasilnya dijamin ≤ nilai asal sehingga aman kembali ke `i64`.
- Serde: `#[serde(try_from = "i64", into = "i64")]`, sehingga JSON negatif ditolak saat dibaca (Req 2.7).
- Nama kolom DB dan JSON memakai sufiks `_idr` (`engineering-standards.md` 2.5, 4); itu tanggung jawab pemakai, bukan crate ini.

### C2. `ids` (Req 3)

```rust
macro_rules! define_id { ($name:ident) => { /* newtype Uuid + new() v7 + parse + Display + serde + (opsional) sqlx */ } }

define_id!(ProductId); define_id!(VariantId); define_id!(CategoryId);
define_id!(CartId);    define_id!(OrderId);   define_id!(PaymentId);
define_id!(ShippingRateId); define_id!(ShipmentId); define_id!(CustomerId);
define_id!(AddressId); define_id!(CouponId);  define_id!(AdminUserId);
define_id!(AuditEntryId); define_id!(EventId);
```

- `XxxId::new()` memanggil `Uuid::now_v7()` (Req 3.2, 3.6). `StokVarian` memakai `VariantId` dan `PengaturanToko` adalah singleton, jadi keduanya tidak punya ID sendiri.
- `XxxId::parse(&str) -> Result<Self, IdError>` (`INVALID_ID`); `from_uuid(Uuid)` dan `as_uuid()` adalah satu-satunya jalan konversi (Req 3.4).
- `Display` dan serde memakai format hyphenated huruf kecil (Req 3.5).
- ID baru ditambah di sini saat spec konteks membutuhkannya; penambahan ID termasuk perubahan kecil (tidak mengubah tipe lain).

### C3. `clock` (Req 4)

```rust
pub type Timestamp = chrono::DateTime<chrono::Utc>;

pub trait Clock: Send + Sync + 'static { fn now(&self) -> Timestamp; }

pub struct SystemClock;                        // satu-satunya pemanggil Utc::now()
pub struct ManualClock { /* Arc<Mutex<Timestamp>> */ }
impl ManualClock {
    pub fn at(t: Timestamp) -> Self;
    pub fn set(&self, t: Timestamp);
    pub fn advance(&self, d: chrono::Duration);
}
pub fn to_jakarta(t: Timestamp) -> chrono::DateTime<chrono_tz::Tz>;
```

- `ManualClock` tersedia di build biasa (bukan hanya `cfg(test)`), agar uji integrasi crate lain bisa memakainya; kuncinya tidak dipegang melintasi `.await` karena `now()` sinkron.
- Req 4.5: `clippy.toml` (`disallowed-methods`) ditambah `chrono::Utc::now`, `chrono::Local::now`, dan `std::time::SystemTime::now` dengan alasan "pakai shared_kernel::Clock (SPEC-002)". `SystemClock` dan crate `app-*` diberi `#[allow]` setempat. `std::time::Instant` (jam monoton untuk mengukur durasi, timeout, dan backoff supervisor) tetap boleh, karena tidak dipakai untuk aturan bisnis.

### C4. `address` (Req 5)

```rust
pub struct AddressInput {                      // data mentah dari API, serde Deserialize
    pub recipient_name: String, pub phone: String, pub street: String,
    pub district: String, pub city: String, pub province: String,
    pub postal_code: String, pub notes: Option<String>,
}
pub struct Address { /* field privat, hanya dibuat lewat try_from */ }
impl TryFrom<AddressInput> for Address { type Error = ValidationError; }
pub struct Phone(String);       // "+628…", Debug: "+62****1234"
pub struct PostalCode(String);  // tepat 5 digit
pub struct RegionKey { province: String, city: String }   // dinormalkan
impl Address { pub fn region_key(&self) -> RegionKey; /* getter per kolom */ }
```

| Kolom | Wajib | Panjang maks (karakter) | Aturan |
|-------|-------|-------------------------|--------|
| `recipient_name` | Ya | 100 | dipangkas, spasi tunggal |
| `phone` | Ya | — | hapus spasi, `-`, `.`; `08…` → `+628…`, `628…` → `+628…`; 10–15 digit setelah `+` |
| `street` | Ya | 200 | |
| `district` (kecamatan) | Ya | 100 | |
| `city` (kota/kabupaten) | Ya | 100 | |
| `province` | Ya | 100 | |
| `postal_code` | Ya | 5 | tepat 5 digit `0-9` |
| `notes` | Tidak | 200 | kosong setelah dipangkas → `None` |

- Validasi mengumpulkan **semua** kesalahan sekaligus ke satu `ValidationError` (kode `ADDRESS_INVALID`), agar formulir bisa menandai semua kolom dalam satu kali kirim (fastpath, `ui-ux-design.md`).
- `RegionKey`: huruf kecil, spasi tunggal, tanpa spasi tepi. Pencocokan dengan tarif ongkir dilakukan konteks Pengiriman memakai kunci ini. Daftar master wilayah ada di luar spec ini (Keputusan terbuka 4).
- `Debug` untuk `Address` dan `Phone` menyamarkan ponsel; `Display` untuk `Phone` utuh (dipakai label kirim).

### C5. `text` (Req 6)

```rust
pub struct NonEmptyString(String);
impl NonEmptyString { pub fn new(s: &str, max_chars: usize) -> Result<Self, TextError>; pub fn as_str(&self) -> &str; }
```
Panjang dihitung dengan `chars().count()`, agar nama ber-emoji atau beraksara non-Latin tidak terpotong salah.

### C6. `error` (Req 7)

```rust
pub enum ErrorKind { Validation, NotFound, Conflict, Unauthorized, Forbidden, RateLimited, Internal }

pub trait DomainError: std::error::Error + Send + Sync + 'static {
    fn code(&self) -> &'static str;            // mis. "INSUFFICIENT_STOCK"
    fn kind(&self) -> ErrorKind;
}

pub struct FieldError { pub field: &'static str, pub code: &'static str }  // mis. ("postal_code", "INVALID_FORMAT")
pub struct ValidationError { pub code: &'static str, pub fields: Vec<FieldError> }  // kind = Validation
```

- `app-api` memetakan `ErrorKind` ke HTTP sesuai `sad.md` 8.3 (Validation→422, NotFound→404, Conflict→409, Unauthorized→401, Forbidden→403, RateLimited→429, Internal→500). Pemetaan itu **bukan** bagian crate ini.
- Error tidak menyimpan nilai masukan (mis. nomor ponsel yang salah), hanya nama kolom dan kode (Req 7.4).
- Kode error milik crate ini: `MONEY_NEGATIVE`, `MONEY_OVERFLOW`, `INVALID_ID`, `ADDRESS_INVALID`, `TEXT_INVALID`, `PAGINATION_INVALID`.

### C7. `pagination` (Req 8)

```rust
pub struct PageRequest { limit: u16, after: Option<Cursor> }    // bawaan 20, 1..=100
impl PageRequest { pub fn new(limit: Option<u16>, after: Option<&str>) -> Result<Self, PaginationError>; }
pub struct Cursor { /* sort key + id terakhir */ }
impl Cursor { pub fn encode(&self) -> String; pub fn decode(s: &str) -> Result<Self, PaginationError>; }
pub struct Page<T> { pub items: Vec<T>, pub next_cursor: Option<String> }
```

- Kursor = base64url (tanpa padding) dari `"<sort_key>|<uuid>"`. Urutan bawaan memakai ID UUID v7 (urut waktu), jadi `sort_key` boleh kosong. Kueri keyset (`WHERE id < $1 ORDER BY id DESC LIMIT $2+1`) ditulis di repositori tiap konteks.
- Kursor bukan rahasia dan tidak ditandatangani; isinya hanya posisi, dan otorisasi tetap dicek per kueri.

## Data Models

Tidak ada tabel. Pemetaan tipe ke kolom PostgreSQL yang wajib dipakai konteks lain:

| Tipe | Kolom PostgreSQL | Catatan |
|------|------------------|---------|
| `Rupiah` | `bigint NOT NULL CHECK (x >= 0)`, nama `<nama>_idr` | |
| `XxxId` | `uuid`, kunci utama `DEFAULT uuidv7()` | Aplikasi biasanya membuat ID sendiri (`XxxId::new()`) |
| `Timestamp` | `timestamptz` | Selalu UTC |
| `Address` | kolom datar `<prefix>_recipient_name`, `<prefix>_phone`, … atau `jsonb` snapshot di pesanan | Ditentukan di spec Pelanggan/Penjualan |

## Correctness Properties

Setiap properti diuji dengan `proptest` (minimal 1.000 kasus per properti di CI).

- **P1 (Req 2.1, 2.3):** Untuk setiap `a, b: Rupiah`, `a.checked_add(b)` berhasil tepat ketika `a + b ≤ i64::MAX` (dihitung di `i128`), dan hasilnya sama dengan `a + b`.
- **P2 (Req 2.4):** Untuk setiap `a, b: Rupiah`, `a.checked_sub(b)` berhasil tepat ketika `a ≥ b`; `a.saturating_sub(b) = max(a − b, 0)`; tidak ada operasi yang menghasilkan Rupiah negatif.
- **P3 (Req 2.3):** Untuk setiap `a, b, c: Rupiah` yang tidak overflow, penjumlahan komutatif dan asosiatif, dan `Rupiah::sum` sama dengan penjumlahan berantai.
- **P4 (Req 2.5):** Untuk setiap `a: Rupiah` dan `bp ∈ 0..=10_000`, `0 ≤ a.percent_off(bp) ≤ a`; `percent_off(0) = 0`; `percent_off(10_000) = a`; dan hasilnya monoton terhadap `bp`.
- **P5 (Req 2.3):** Untuk setiap `a: Rupiah` dan `q: u32`, `checked_mul_qty` berhasil tepat ketika `a × q ≤ i64::MAX`.
- **P6 (Req 2.7, 3.5):** Untuk setiap `Rupiah` dan setiap `XxxId`, serialisasi lalu deserialisasi JSON menghasilkan nilai yang sama; `XxxId::parse(id.to_string()) = id`.
- **P7 (Req 3.6):** Untuk setiap urutan ID yang dibuat berurutan dalam satu thread, urutan leksikografis string-nya sama dengan urutan pembuatan.
- **P8 (Req 5.4):** Untuk setiap nomor ponsel yang lolos validasi, normalisasi idempoten: menormalkan hasil normalisasi memberi hasil yang sama; tiga awalan (`08`, `62`, `+62`) untuk nomor yang sama memberi hasil yang sama.
- **P9 (Req 5.5):** Untuk setiap provinsi/kota, `RegionKey` tidak berubah oleh perbedaan huruf besar/kecil dan jumlah spasi.
- **P10 (Req 5.2, 5.6, 6.2):** Untuk setiap `AddressInput` acak (termasuk string kosong, spasi saja, teks sangat panjang, dan Unicode), `Address::try_from` tidak pernah panic, dan setiap `Address` yang berhasil dibuat memenuhi semua aturan tabel C4.
- **P11 (Req 8.4):** Untuk setiap string acak, `Cursor::decode` tidak pernah panic; untuk setiap `Cursor` sah, `decode(encode(c)) = c`.
- **P12 (Req 4.3):** Untuk setiap `ManualClock` dan durasi `d ≥ 0`, `now()` setelah `advance(d)` sama dengan `now()` sebelumnya ditambah `d`, dan `now()` tidak berubah tanpa `advance`/`set`.

## Error Handling

- Semua konstruktor yang bisa gagal mengembalikan `Result` dengan error bertipe (`thiserror`) yang mengimplementasikan `DomainError`. Tidak ada `panic`, `unwrap`, atau `expect` di kode produksi (Req 1.5); lint SPEC-001 menegakkannya.
- Masukan rusak (JSON negatif, UUID salah, kursor rusak) selalu menjadi error `Validation`, tidak pernah `Internal`.
- Tidak ada state global atau I/O, sehingga crate ini tidak punya mode gagal di luar nilai masukan; isolasi kegagalan ADR-014 tidak perlu ditangani di sini.

## Testing Strategy

| ID | Uji | Jenis | Memenuhi |
|----|-----|-------|----------|
| TC-036 | P1–P5: aritmetika `Rupiah` dan `percent_off` | PBT (`proptest`) | Req 2.1–2.6, 9.2 |
| TC-037 | Contoh tetap: `Rp 0`, `Rp 1.250.000`, `i64::MAX`, nilai negatif dari JSON ditolak | Unit | Req 2.2, 2.7, 2.8 |
| TC-038 | P6, P7: ID roundtrip, urutan v7, parse teks salah → `INVALID_ID` | PBT + unit | Req 3 |
| TC-039 | P12 dan konversi `Asia/Jakarta` (UTC 17:00 → 00:00 WIB hari berikutnya) | PBT + unit | Req 4.1–4.4 |
| TC-040 | Lint menolak `Utc::now()` di crate domain (PR percobaan) | Manual sekali | Req 4.5 |
| TC-041 | P8–P10 dan tabel contoh alamat (kode pos 4/6 digit, ponsel `0812…`, `+62 812-…`, kolom kosong ganda → semua kesalahan dilaporkan); `Debug` menyamarkan ponsel | PBT + unit | Req 5, 6 |
| TC-042 | P11 dan batas `limit` 0/1/100/101 | PBT + unit | Req 8 |
| TC-043 | Architecture_Test: dependensi di luar daftar izin dan dependensi ke crate workspace ditolak | Unit | Req 1.1–1.4 |
| TC-044 | Cakupan ≥ 95 % dan skor mutasi ≥ 80 % (`money`, `ids`, `address`) | CI | Req 9.1, 9.3 |

## Keputusan terbuka

Harus dijawab sebelum status **Disetujui**:

1. **ADR-010 (UUID v7 sebagai kunci utama)** masih berstatus Diusulkan. Spec ini bergantung padanya. Usulan: **setujui ADR-010** sekarang.
2. **Pustaka waktu:** `chrono` (didukung langsung oleh SQLx 0.9 dan paling umum) atau `jiff` (API lebih modern dan aman zona waktu, tetapi butuh crate pembungkus `jiff-sqlx` untuk SQLx). Usulan: **`chrono`**, karena dukungan langsung SQLx mengurangi satu dependensi dan risiko.
3. **Dukungan SQLx di shared kernel:** implementasi `sqlx::Type/Encode/Decode` untuk `Rupiah` dan `XxxId` di balik fitur opsional `sqlx` (fitur bawaan tetap tanpa SQLx), atau pemetaan manual di setiap repositori. Usulan: **fitur opsional `sqlx`**. Hanya lapisan `infrastructure` yang mengaktifkannya, sehingga `domain/` tetap bebas SQLx dan kode repositori tidak berulang.
4. **Kolom wilayah di `Address`:** teks bebas yang dinormalkan (provinsi, kota/kabupaten, kecamatan) atau kode wilayah resmi (Kemendagri). Usulan: **teks bebas yang dinormalkan untuk v1.0** dengan `RegionKey`. Admin mengatur tarif per provinsi/kota dengan teks yang sama, dan pembeli memilihnya dari daftar wilayah yang punya tarif. Kode resmi bisa ditambah nanti tanpa mengubah tipe lain.

## Riwayat perubahan

| Versi | Tanggal | Perubahan | Oleh |
|-------|---------|-----------|------|
| 0.1 | 2026-12-20 | Dibuat | Neppo, Claude |
