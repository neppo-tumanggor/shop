//! Visibilitas publik, kartu dan detail publik, serta kursor paginasi (SPEC-011 R12).
//!
//! Bentuk publik sengaja tidak memuat kolom internal (`active`, SKU, berat, `position`, tanggal).
//! Kursor membawa jenis urutan; kursor milik urutan lain ditolak.

use serde::Serialize;
use shared_kernel::{Cursor, FieldError, ProductId, Rupiah, Timestamp, ValidationError, VariantId};

use super::product::Product;
use super::search::PriceRange;
use super::variant::{OptionPair, Options};

/// Awalan URL gambar yang stabil (SPEC-011 Requirement 8.5).
pub const MEDIA_PREFIX: &str = "/api/v1/media/images/";

/// Produk tampil di toko: aktif, punya varian aktif, dan kategorinya beserta induk aktif.
#[must_use]
pub fn is_visible(product: &Product, category_chain_active: bool) -> bool {
    category_chain_active && has_public_content(product)
}

fn has_public_content(product: &Product) -> bool {
    product.active && product.variants.iter().any(|v| v.active)
}

/// Rujukan kategori untuk kartu dan jejak navigasi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CategoryRef {
    /// Nama kategori.
    pub name: String,
    /// Slug kategori.
    pub slug: String,
}

/// Gambar untuk toko.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicImage {
    /// URL relatif `/api/v1/media/images/{id}`.
    pub url: String,
    /// Teks alternatif; kosong berarti penampil memakai nama produk.
    pub alt: Option<String>,
    /// Lebar.
    pub width: u32,
    /// Tinggi.
    pub height: u32,
}

/// Kartu produk di daftar toko.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicProductCard {
    /// Id produk.
    pub id: ProductId,
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Harga terendah varian aktif.
    pub price_min: Rupiah,
    /// Harga tertinggi varian aktif.
    pub price_max: Rupiah,
    /// Gambar utama.
    pub image: Option<PublicImage>,
    /// Kategori.
    pub category: CategoryRef,
    /// Id varian aktif, untuk komposisi ketersediaan di lapisan API (SPEC-012); tidak
    /// diserialisasi ke JSON.
    #[serde(skip)]
    pub active_variant_ids: Vec<VariantId>,
}

/// Ringkasan varian untuk komposisi dengan konteks lain (daftar stok admin, SPEC-012).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantBrief {
    /// Id varian.
    pub variant_id: VariantId,
    /// Produk pemilik.
    pub product_id: ProductId,
    /// Nama produk.
    pub product_name: String,
    /// SKU varian.
    pub sku: String,
    /// Label tampilan varian.
    pub label: String,
    /// Status aktif varian.
    pub active: bool,
}

/// Satu sumbu pilihan beserta nilainya menurut urutan kemunculan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicOption {
    /// Nama pilihan.
    pub name: String,
    /// Nilai yang tersedia.
    pub values: Vec<String>,
}

/// Varian aktif untuk toko.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicVariant {
    /// Id varian.
    pub id: VariantId,
    /// Label tampilan.
    pub label: String,
    /// Pilihan.
    pub options: Vec<OptionPair>,
    /// Harga.
    pub price: Rupiah,
}

/// Detail produk untuk toko.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicProduct {
    /// Id produk.
    pub id: ProductId,
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Deskripsi teks polos.
    pub description: Option<String>,
    /// Harga terendah varian aktif.
    pub price_min: Rupiah,
    /// Harga tertinggi varian aktif.
    pub price_max: Rupiah,
    /// Gambar terurut.
    pub images: Vec<PublicImage>,
    /// Sumbu pilihan dari varian aktif.
    pub options: Vec<PublicOption>,
    /// Varian aktif terurut.
    pub variants: Vec<PublicVariant>,
    /// Kategori produk.
    pub category: CategoryRef,
    /// Induk kategori dari yang teratas (kosong untuk kategori utama).
    pub ancestors: Vec<CategoryRef>,
}

fn public_image(image: &super::image::ProductImage) -> PublicImage {
    PublicImage {
        url: format!("{MEDIA_PREFIX}{}", image.id),
        alt: image.alt.clone(),
        width: image.width,
        height: image.height,
    }
}

/// Kartu publik; `None` bila produk tidak aktif atau tanpa varian aktif. Pemanggil memastikan
/// rantai kategori aktif (hanya kategori aktif yang diberikan sebagai `category`).
#[must_use]
pub fn public_card(product: &Product, category: CategoryRef) -> Option<PublicProductCard> {
    if !has_public_content(product) {
        return None;
    }
    let (price_min, price_max) = (product.price_min?, product.price_max?);
    Some(PublicProductCard {
        id: product.id,
        name: product.name.clone(),
        slug: product.slug.clone(),
        price_min,
        price_max,
        image: product.images.first().map(public_image),
        category,
        active_variant_ids: product
            .variants
            .iter()
            .filter(|v| v.active)
            .map(|v| v.id)
            .collect(),
    })
}

/// Detail publik; `None` bila produk tidak aktif atau tanpa varian aktif.
#[must_use]
pub fn public_product(
    product: &Product,
    category: CategoryRef,
    ancestors: Vec<CategoryRef>,
) -> Option<PublicProduct> {
    if !has_public_content(product) {
        return None;
    }
    let (price_min, price_max) = (product.price_min?, product.price_max?);
    let active: Vec<_> = product.variants.iter().filter(|v| v.active).collect();
    let mut options: Vec<PublicOption> = Vec::new();
    for variant in &active {
        for pair in variant.options.pairs() {
            let index = options
                .iter()
                .position(|o| o.name == pair.name)
                .unwrap_or_else(|| {
                    options.push(PublicOption {
                        name: pair.name.clone(),
                        values: Vec::new(),
                    });
                    options.len() - 1
                });
            let slot = &mut options[index];
            if !slot.values.contains(&pair.value) {
                slot.values.push(pair.value.clone());
            }
        }
    }
    Some(PublicProduct {
        id: product.id,
        name: product.name.clone(),
        slug: product.slug.clone(),
        description: product.description.clone(),
        price_min,
        price_max,
        images: product.images.iter().map(public_image).collect(),
        options,
        variants: active
            .iter()
            .map(|v| PublicVariant {
                id: v.id,
                label: v.label.clone(),
                options: Options::pairs(&v.options).to_vec(),
                price: v.price,
            })
            .collect(),
        category,
        ancestors,
    })
}

/// Urutan daftar publik.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortKey {
    /// Terbaru lebih dulu (bawaan).
    #[default]
    Newest,
    /// Harga terendah lebih dulu.
    PriceAsc,
    /// Harga tertinggi lebih dulu.
    PriceDesc,
    /// Paling relevan lebih dulu; hanya untuk pencarian (SPEC-013 Requirement 5.4).
    Relevance,
}

impl SortKey {
    /// Dari nilai parameter `sort`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "newest" => Some(Self::Newest),
            "price_asc" => Some(Self::PriceAsc),
            "price_desc" => Some(Self::PriceDesc),
            "relevance" => Some(Self::Relevance),
            _ => None,
        }
    }

    const fn tag(self) -> &'static str {
        match self {
            Self::Newest => "n",
            Self::PriceAsc => "a",
            Self::PriceDesc => "d",
            Self::Relevance => "r",
        }
    }
}

/// Posisi terakhir pada daftar publik.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListCursor {
    /// Urutan pemilik kursor.
    pub sort: SortKey,
    /// Nilai kunci urut: mikrodetik `created_at` (terbaru), `price_min` (harga), atau
    /// `skor × 2^56 + mikrodetik` (relevansi, lihat `search::relevance_value`).
    pub value: i64,
    /// Id produk terakhir.
    pub id: ProductId,
}

/// Nilai kunci urut sebuah produk untuk `sort`.
#[must_use]
pub fn sort_value(sort: SortKey, price_min: Rupiah, created_at: Timestamp) -> i64 {
    match sort {
        SortKey::PriceAsc | SortKey::PriceDesc => price_min.value(),
        // Relevansi: skornya hanya diketahui lapisan pencarian; di sini hanya bagian waktunya.
        SortKey::Newest | SortKey::Relevance => {
            i64::try_from(created_at.unix_timestamp_nanos() / 1000).unwrap_or(i64::MAX)
        }
    }
}

/// Apakah item dengan `(value, id)` berada sesudah `cursor` pada urutan `cursor.sort`
/// (cermin kondisi keyset di SQL).
#[must_use]
pub fn is_after(cursor: &ListCursor, value: i64, id: ProductId) -> bool {
    match cursor.sort {
        SortKey::PriceAsc => (value, id) > (cursor.value, cursor.id),
        SortKey::Newest | SortKey::PriceDesc | SortKey::Relevance => {
            (value, id) < (cursor.value, cursor.id)
        }
    }
}

/// Menyandikan kursor menjadi teks buram.
#[must_use]
pub fn encode_cursor(cursor: &ListCursor) -> String {
    Cursor::new(
        format!("{}:{}", cursor.sort.tag(), cursor.value),
        cursor.id.as_uuid(),
    )
    .encode()
}

/// Membaca kursor untuk urutan `sort`.
///
/// # Errors
///
/// [`ValidationError`] pada kolom `cursor` (`INVALID`) bila teks rusak atau milik urutan lain.
pub fn decode_cursor(raw: &str, sort: SortKey) -> Result<ListCursor, ValidationError> {
    let invalid = || {
        ValidationError::new(
            "VALIDATION_FAILED",
            vec![FieldError {
                field: "cursor",
                code: "INVALID",
            }],
        )
    };
    let cursor = Cursor::decode(raw).map_err(|_| invalid())?;
    let (tag, value) = cursor.sort_key().split_once(':').ok_or_else(invalid)?;
    if tag != sort.tag() {
        return Err(invalid());
    }
    let value: i64 = value.parse().map_err(|_| invalid())?;
    Ok(ListCursor {
        sort,
        value,
        id: ProductId::from_uuid(cursor.id()),
    })
}

/// Gambar utama untuk daftar admin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SummaryImage {
    /// Id gambar.
    pub id: shared_kernel::ImageId,
    /// URL relatif stabil.
    pub url: String,
    /// Teks alternatif.
    pub alt: Option<String>,
}

/// Ringkasan produk di daftar admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminProductSummary {
    /// Id produk.
    pub id: ProductId,
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Kategori.
    pub category_id: shared_kernel::CategoryId,
    /// Aktif.
    pub active: bool,
    /// Harga terendah varian aktif.
    pub price_min: Option<Rupiah>,
    /// Harga tertinggi varian aktif.
    pub price_max: Option<Rupiah>,
    /// Jumlah varian.
    pub variant_count: i64,
    /// Gambar utama.
    pub image: Option<SummaryImage>,
    /// Waktu terakhir diubah.
    pub updated_at: Timestamp,
}

/// Penyaring daftar admin (Requirement 11.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AdminProductFilter {
    /// Substring nama atau SKU tanpa membedakan huruf.
    pub q: Option<String>,
    /// Kategori; kategori utama mencakup subkategorinya.
    pub category_id: Option<shared_kernel::CategoryId>,
    /// Hanya aktif atau tidak aktif.
    pub active: Option<bool>,
}

/// Satu halaman daftar admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductPage {
    /// Ringkasan produk.
    pub items: Vec<AdminProductSummary>,
    /// Kursor halaman berikutnya (`None` bila habis); nilainya mikrodetik `updated_at`.
    pub next_cursor: Option<String>,
}

/// Satu halaman daftar publik.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicPage {
    /// Kartu produk.
    pub items: Vec<PublicProductCard>,
    /// Kursor halaman berikutnya (`None` bila habis).
    pub next_cursor: Option<String>,
}

/// Penyaring daftar dan pencarian publik, dalam bentuk mentah dari alamat (divalidasi use case).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublicFilter {
    /// Slug kategori; kategori utama mencakup subkategori aktifnya.
    pub category: Option<String>,
    /// Harga terendah (inklusif) yang harus dimiliki sedikitnya satu varian aktif.
    pub price_min: Option<i64>,
    /// Harga tertinggi (inklusif).
    pub price_max: Option<i64>,
}

impl PublicFilter {
    /// Hanya menyaring kategori.
    #[must_use]
    pub fn category(slug: &str) -> Self {
        Self {
            category: Some(slug.to_owned()),
            ..Self::default()
        }
    }
}

/// Parameter daftar publik (Requirement 12.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublicListQuery {
    /// Slug kategori; kategori utama mencakup subkategori aktifnya.
    pub category: Option<String>,
    /// Urutan.
    pub sort: SortKey,
    /// Jumlah per halaman.
    pub limit: u16,
    /// Kursor sesudah halaman sebelumnya.
    pub after: Option<ListCursor>,
    /// Filter harga: sedikitnya satu varian aktif dalam rentang (SPEC-013 Requirement 4).
    pub price: PriceRange,
}

/// Menyiapkan pola `ILIKE` "mengandung": karakter khusus `\`, `%`, dan `_` di-escape
/// (dipakai dengan `ESCAPE '\'`).
#[must_use]
pub fn contains_pattern(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('%');
    for c in raw.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

/// Waktu dari mikrodetik sejak epoch Unix (kebalikan [`sort_value`] untuk urutan waktu).
#[must_use]
pub fn from_micros(micros: i64) -> Option<Timestamp> {
    Timestamp::from_unix_timestamp_nanos(i128::from(micros) * 1000).ok()
}
