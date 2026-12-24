//! Use case produk: setiap penulisan satu transaksi dengan satu kunci penasihat, keputusan murni,
//! penulisan, dan event outbox (SPEC-011 Requirement 9, 10, 12, 13).

use std::sync::Arc;

use shared_kernel::{AdminUserId, Clock, ProductId, VariantId};
use sqlx::PgPool;

use crate::application::lifecycle::VariantLifecycle;
use crate::domain::listing::{
    AdminProductFilter, ListCursor, ProductPage, PublicFilter, PublicListQuery, PublicPage,
    PublicProduct, SortKey, VariantBrief, decode_cursor, public_product,
};
use crate::domain::product::{NewProduct, Product, ProductError, ProductPatch};
use crate::domain::product_plan::{
    ProductPlan, ProductState, plan_create_product, plan_delete_product, plan_update_product,
};
use crate::domain::product_slug::FALLBACK_PRODUCT_SLUG;
use crate::domain::search::{PriceRange, SearchQuery};
use crate::domain::slug::{slugify_with_fallback, validate_slug};
use crate::domain::variant::VariantInput;
use crate::error::CatalogError;
use crate::infrastructure::product_repo::{self as repo, StateQuery};
use crate::infrastructure::search_repo::{self, SearchParams, SitemapSlugs, Suggestions};

/// Batas bawaan dan maksimum daftar admin.
const ADMIN_DEFAULT_LIMIT: u16 = 25;
const ADMIN_MAX_LIMIT: u16 = 100;
/// Batas bawaan dan maksimum daftar publik.
const PUBLIC_DEFAULT_LIMIT: u16 = 24;
const PUBLIC_MAX_LIMIT: u16 = 60;

/// Use case produk.
#[derive(Clone)]
pub struct Products {
    pool: PgPool,
    clock: Arc<dyn Clock>,
    lifecycle: Arc<dyn VariantLifecycle>,
}

impl std::fmt::Debug for Products {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Products(..)")
    }
}

fn skus_of(variants: &[VariantInput]) -> Vec<String> {
    variants
        .iter()
        .filter_map(|v| v.sku.as_deref())
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect()
}

impl Products {
    /// Merakit dari pool, jam, dan hook siklus hidup varian (stok, SPEC-012).
    #[must_use]
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>, lifecycle: Arc<dyn VariantLifecycle>) -> Self {
        Self {
            pool,
            clock,
            lifecycle,
        }
    }

    /// Menulis rencana dalam transaksi yang sudah memegang kunci, lalu event, lalu commit.
    async fn finish(
        &self,
        mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
        actor: AdminUserId,
        plan: &ProductPlan,
    ) -> Result<(), CatalogError> {
        if let Some(event) = &plan.event {
            repo::apply(&mut tx, plan).await?;
            if !plan.variants_created.is_empty() {
                self.lifecycle
                    .variants_created(&mut tx, &plan.variants_created)
                    .await?;
            }
            if !plan.variants_delete.is_empty() {
                self.lifecycle
                    .variants_removing(&mut tx, &plan.variants_delete)
                    .await?;
            }
            let new = event.to_new_event(self.clock.as_ref(), actor)?;
            outbox::write_event(&mut tx, new).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Daftar admin (Requirement 11.1): urut `updated_at` menurun lalu `id`.
    ///
    /// # Errors
    ///
    /// [`CatalogError::ProductInvalid`] (kolom `limit` atau `cursor`); kesalahan database.
    pub async fn list(
        &self,
        filter: AdminProductFilter,
        limit: Option<u16>,
        cursor: Option<&str>,
    ) -> Result<ProductPage, CatalogError> {
        let limit = limit.unwrap_or(ADMIN_DEFAULT_LIMIT);
        if limit == 0 || limit > ADMIN_MAX_LIMIT {
            return Err(field_error("limit", "OUT_OF_RANGE"));
        }
        let after = parse_cursor(cursor, SortKey::Newest)?;
        let mut conn = self.pool.acquire().await?;
        repo::admin_list(&mut conn, &filter, limit, after.as_ref()).await
    }

    /// Satu produk lengkap.
    ///
    /// # Errors
    ///
    /// [`CatalogError::NotFound`]; kesalahan database.
    pub async fn get(&self, id: ProductId) -> Result<Product, CatalogError> {
        let mut conn = self.pool.acquire().await?;
        repo::load_product(&mut conn, id)
            .await?
            .ok_or(CatalogError::NotFound)
    }

    /// Membuat produk beserta varian dan gambar secara atomik (Requirement 9.1).
    ///
    /// # Errors
    ///
    /// [`CatalogError::ProductInvalid`] (semua kesalahan kolom), [`CatalogError::ProductSlugTaken`],
    /// [`CatalogError::SkuTaken`]; kesalahan database atau event.
    pub async fn create(
        &self,
        actor: AdminUserId,
        input: NewProduct,
    ) -> Result<Product, CatalogError> {
        let now = self.clock.now();
        let slug_base = match input.slug.as_deref() {
            Some(slug) if validate_slug(slug).is_ok() => slug.to_owned(),
            _ => slugify_with_fallback(&input.name, FALLBACK_PRODUCT_SLUG),
        };
        let query = StateQuery {
            target: None,
            category: Some(input.category_id),
            slug_base,
            explicit_skus: skus_of(&input.variants),
            image_ids: input.images.iter().map(|i| i.id).collect(),
        };
        let mut tx = self.pool.begin().await?;
        repo::lock(&mut tx).await?;
        let state = repo::load_state(&mut tx, &query).await?;
        let plan = plan_create_product(&state, input, ProductId::new(), VariantId::new, now)?;
        self.finish(tx, actor, &plan).await?;
        Ok(plan.product)
    }

    /// Mengubah produk; `variants` dan `images` bila disertakan adalah daftar lengkap. Tanpa
    /// perubahan nilai tidak menulis apa pun dan tanpa event (Requirement 9.9).
    ///
    /// # Errors
    ///
    /// [`CatalogError::NotFound`], dan sama dengan [`Products::create`] untuk aturan lain.
    pub async fn update(
        &self,
        actor: AdminUserId,
        id: ProductId,
        patch: ProductPatch,
    ) -> Result<Product, CatalogError> {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        repo::lock(&mut tx).await?;
        let old = repo::load_product(&mut tx, id)
            .await?
            .ok_or(CatalogError::NotFound)?;
        let slug_base = match patch.slug.as_deref() {
            Some(slug) if validate_slug(slug).is_ok() => slug.to_owned(),
            _ => old.slug.clone(),
        };
        let query = StateQuery {
            target: Some(id),
            category: patch.category_id.filter(|c| *c != old.category_id),
            slug_base,
            explicit_skus: patch.variants.as_deref().map_or_else(Vec::new, skus_of),
            image_ids: patch.images.iter().flatten().map(|i| i.id).collect(),
        };
        let mut state = repo::load_state(&mut tx, &query).await?;
        state.product = Some(old);
        let plan = plan_update_product(&state, patch, VariantId::new, now)?;
        self.finish(tx, actor, &plan).await?;
        Ok(plan.product)
    }

    /// Menghapus produk, varian, dan baris gambarnya secara permanen (Requirement 10).
    ///
    /// # Errors
    ///
    /// [`CatalogError::NotFound`]; kesalahan database atau event.
    pub async fn delete(&self, actor: AdminUserId, id: ProductId) -> Result<(), CatalogError> {
        let mut tx = self.pool.begin().await?;
        repo::lock(&mut tx).await?;
        let old = repo::load_product(&mut tx, id)
            .await?
            .ok_or(CatalogError::NotFound)?;
        let state = ProductState {
            product: Some(old),
            ..ProductState::default()
        };
        let plan = plan_delete_product(&state).map_err(CatalogError::from)?;
        self.finish(tx, actor, &plan).await
    }

    /// Ringkasan varian untuk komposisi lintas konteks (SPEC-012 Requirement 11.2); varian yang
    /// tidak dikenal dilewati.
    ///
    /// # Errors
    ///
    /// Kesalahan database.
    pub async fn variant_briefs(
        &self,
        ids: &[VariantId],
    ) -> Result<Vec<VariantBrief>, CatalogError> {
        let mut conn = self.pool.acquire().await?;
        repo::variant_briefs(&mut conn, ids).await
    }

    /// Id semua varian satu produk; kosong bila produk tidak ada (SPEC-012 Requirement 11.1).
    ///
    /// # Errors
    ///
    /// Kesalahan database.
    pub async fn variant_ids_of_product(
        &self,
        product_id: ProductId,
    ) -> Result<Vec<VariantId>, CatalogError> {
        let mut conn = self.pool.acquire().await?;
        repo::variant_ids_of_product(&mut conn, product_id).await
    }

    /// Daftar publik produk yang tampil (Requirement 12.1), dengan filter harga (SPEC-013 R4).
    ///
    /// # Errors
    ///
    /// [`CatalogError::ProductInvalid`] (kolom `cursor`, `limit`, `sort`); [`CatalogError::Invalid`]
    /// (kolom `price_min` atau `price_max`); kesalahan database.
    pub async fn public_list(
        &self,
        filter: PublicFilter,
        sort: Option<&str>,
        limit: Option<u16>,
        cursor: Option<&str>,
    ) -> Result<PublicPage, CatalogError> {
        let sort = match sort {
            None => SortKey::default(),
            // Relevansi hanya ada pada pencarian.
            Some(text) => SortKey::parse(text)
                .filter(|s| *s != SortKey::Relevance)
                .ok_or_else(|| field_error("sort", "INVALID"))?,
        };
        let limit = public_limit(limit)?;
        let after = parse_cursor(cursor, sort)?;
        let price = PriceRange::new(filter.price_min, filter.price_max)?;
        let query = PublicListQuery {
            category: filter.category,
            sort,
            limit,
            after,
            price,
        };
        let mut conn = self.pool.acquire().await?;
        repo::public_list(&mut conn, &query).await
    }

    /// Pencarian publik (SPEC-013 Requirement 5): urutan bawaan `relevance`.
    ///
    /// # Errors
    ///
    /// [`CatalogError::Invalid`] (kolom `q`, `price_min`, `price_max`); [`CatalogError::ProductInvalid`]
    /// (kolom `cursor`, `limit`, `sort`); kesalahan database.
    pub async fn search(
        &self,
        q: &str,
        filter: PublicFilter,
        sort: Option<&str>,
        limit: Option<u16>,
        cursor: Option<&str>,
    ) -> Result<PublicPage, CatalogError> {
        let query = SearchQuery::parse(q)?;
        let sort = match sort {
            None => SortKey::Relevance,
            Some(text) => SortKey::parse(text).ok_or_else(|| field_error("sort", "INVALID"))?,
        };
        let limit = public_limit(limit)?;
        let after = parse_cursor(cursor, sort)?;
        let price = PriceRange::new(filter.price_min, filter.price_max)?;
        let mut conn = self.pool.acquire().await?;
        search_repo::search(
            &mut conn,
            &SearchParams {
                query: &query,
                category: filter.category.as_deref(),
                price,
                sort,
                limit,
                after,
            },
        )
        .await
    }

    /// Saran saat mengetik: paling banyak 6 produk dan 3 kategori (SPEC-013 Requirement 6.1).
    ///
    /// # Errors
    ///
    /// [`CatalogError::Invalid`] (kolom `q`); kesalahan database.
    pub async fn suggest(&self, q: &str) -> Result<Suggestions, CatalogError> {
        let query = SearchQuery::parse(q)?;
        let mut conn = self.pool.acquire().await?;
        search_repo::suggest(&mut conn, &query).await
    }

    /// Slug kategori dan produk yang tampil untuk sitemap (SPEC-013 Requirement 11.5).
    ///
    /// # Errors
    ///
    /// Kesalahan database.
    pub async fn sitemap(&self) -> Result<SitemapSlugs, CatalogError> {
        let mut conn = self.pool.acquire().await?;
        search_repo::sitemap(&mut conn).await
    }

    /// Detail publik menurut slug. Slug tidak sah, tidak ada, atau tidak tampil semuanya
    /// [`CatalogError::NotFound`] (Requirement 12.4, 12.6).
    ///
    /// # Errors
    ///
    /// [`CatalogError::NotFound`]; kesalahan database.
    pub async fn public_by_slug(&self, slug: &str) -> Result<PublicProduct, CatalogError> {
        if validate_slug(slug).is_err() {
            return Err(CatalogError::NotFound);
        }
        let mut conn = self.pool.acquire().await?;
        let (product, category, ancestors) = repo::public_lookup(&mut conn, slug)
            .await?
            .ok_or(CatalogError::NotFound)?;
        public_product(&product, category, ancestors).ok_or(CatalogError::NotFound)
    }
}

fn public_limit(limit: Option<u16>) -> Result<u16, CatalogError> {
    let limit = limit.unwrap_or(PUBLIC_DEFAULT_LIMIT);
    if limit == 0 || limit > PUBLIC_MAX_LIMIT {
        return Err(field_error("limit", "OUT_OF_RANGE"));
    }
    Ok(limit)
}

fn field_error(path: &str, code: &'static str) -> CatalogError {
    CatalogError::from(ProductError::Invalid(vec![
        crate::domain::product::PathError::new(path, code),
    ]))
}

fn parse_cursor(raw: Option<&str>, sort: SortKey) -> Result<Option<ListCursor>, CatalogError> {
    raw.map(|text| decode_cursor(text, sort))
        .transpose()
        .map_err(|_| field_error("cursor", "INVALID"))
}
