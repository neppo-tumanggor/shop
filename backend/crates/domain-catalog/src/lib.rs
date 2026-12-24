//! Konteks Katalog: produk, varian, kategori, gambar, pencarian.
//!
//! SPEC-010 mengisi bagian **kategori**, sekaligus menetapkan pola konteks ini:
//!
//! - [`domain`]: aturan murni (slug, hierarki dua tingkat, urutan, rencana perubahan, payload
//!   event) tanpa I/O;
//! - `application`: use case di atas `PostgreSQL`, satu transaksi dengan kunci penasihat dan
//!   event outbox di dalamnya;
//! - `infrastructure`: `SQLx` dan pemetaan pelanggaran batasan.
//!
//! SPEC-011 menambahkan **produk, varian, dan gambar** dengan pola yang sama:
//!
//! - agregat produk ditulis **utuh**: `variants` dan `images` pada `PATCH` adalah daftar
//!   lengkap, dan `plan_create_product`/`plan_update_product`/`plan_delete_product` (murni)
//!   menghasilkan [`ProductPlan`] berisi baris yang ditulis dan event `ProdukDiubah`;
//! - satu kunci penasihat (`catalog_products`) menserialkan semua penulisan produk, sehingga slug
//!   dan SKU unik tanpa deadlock, sementara pembacaan tidak terhalang;
//! - gambar: `Images::upload` memproses (dekode, orientasi, perkecil, sandi ulang tanpa metadata)
//!   di `spawn_blocking` dengan satu proses sekaligus, menyimpan berkas lewat `file-store`, lalu
//!   mencatat `Staged_Image`; `Images::gc` merekonsiliasi berkas dan baris tiap jam;
//! - kegagalan database dan berkas tidak pernah bocor ke pengguna: [`CatalogError`] memetakan
//!   semuanya ke `INTERNAL_ERROR`, sedangkan `app-api` memetakan 413 dan 503 secara khusus.
//!
//! # Contoh: menambah agregat baru (pola yang dipakai SPEC-011)
//!
//! 1. Buat tabel `catalog_<agregat>` di migrasi `<stempel>_catalog_<deskripsi>.sql`, dengan
//!    batasan `CHECK`/`UNIQUE` sebagai pengaman kedua.
//! 2. Tulis keputusan sebagai fungsi murni di `domain/<agregat>.rs` yang menerima keadaan dan
//!    mengembalikan sebuah rencana (baris yang ditulis ditambah event), lalu uji dengan
//!    `proptest` terhadap model referensi sederhana.
//! 3. Di `application/<agregat>.rs`: `begin`, kunci (bila ada aturan lintas-baris), muat
//!    keadaan, jalankan fungsi murni, tulis rencana, `outbox::write_event`, `commit`.
//! 4. Tambahkan varian ke `CatalogError` dan daftarkan struct use case di `Catalog`.
//! 5. Di `app-api`: rute lewat `admin_route` (admin) atau `x-permission: public`, kode error
//!    di `errors/catalog.rs`, lalu regenerasi `openapi.json`.

pub mod application;
pub mod domain;
mod error;
pub mod infrastructure;

pub use application::{
    Catalog, Categories, GcReport, ImageMeta, Images, NoopVariantLifecycle, Products, StagedUpload,
    VariantLifecycle, VariantLifecycleError,
};
pub use domain::category::{
    Category, CategoryPatch, DESCRIPTION_MAX, MAX_CATEGORIES, NAME_MAX, NewCategory,
    normalize_description, normalize_name,
};
pub use domain::events::{Action, CategoryEvent, FieldChange};
pub use domain::image::{
    ImageError, ImageInfo, ImageRef, ImageType, ProcessedImage, ProductImage, StagedImage,
    inspect_image, plan_images, process_image,
};
pub use domain::listing::{
    AdminProductFilter, AdminProductSummary, CategoryRef, ListCursor, ProductPage, PublicFilter,
    PublicPage, PublicProduct, PublicProductCard, SortKey, SummaryImage, VariantBrief,
    decode_cursor, encode_cursor, is_visible, public_card, public_product,
};
pub use domain::product::{
    NewProduct, PathError, Product, ProductError, ProductPatch, normalize_product_description,
    normalize_product_name,
};
pub use domain::product_events::ProductEvent;
pub use domain::product_plan::{
    PlanKind, ProductPlan, ProductState, plan_create_product, plan_delete_product,
    plan_update_product,
};
pub use domain::product_slug::product_slug;
pub use domain::search::{
    PriceRange, SearchQuery, normalize_text, prefix_pattern, relevance, relevance_value,
    split_relevance_value,
};
pub use domain::slug::{slugify, unique_slug, validate_slug};
pub use domain::tree::{
    AdminCategory, CategoryTree, Plan, PublicCategory, PublicCategoryDetail, PublicNode, TreeError,
    admin_list, admin_view, check_parent, plan_create, plan_delete, plan_reorder, plan_update,
    public_by_slug, public_tree,
};
pub use domain::variant::{
    Options, Variant, VariantInput, generate_sku, normalize_sku, price_range, validate_variants,
    variant_label,
};
pub use error::CatalogError;
pub use infrastructure::search_repo::{SitemapSlugs, Suggestion, Suggestions};

#[cfg(test)]
mod integration;
