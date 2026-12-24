//! Repositori `SQLx` produk: kunci penasihat, muat dan tulis agregat, kueri daftar, dan pemetaan
//! pelanggaran batasan (SPEC-011 design C4). Pemetaan hanyalah jaring kedua; jalur normal sudah
//! ditolak fungsi murni.

use std::collections::{HashMap, HashSet};

use shared_kernel::{CategoryId, ImageId, ProductId, Rupiah, Timestamp, VariantId};
use sqlx::PgConnection;
use sqlx::types::Uuid;

use crate::domain::image::{ImageType, ProductImage, StagedImage};
use crate::domain::listing::{
    AdminProductFilter, AdminProductSummary, CategoryRef, ListCursor, ProductPage, PublicImage,
    PublicListQuery, PublicPage, PublicProductCard, SortKey, SummaryImage, VariantBrief,
    contains_pattern, encode_cursor, from_micros, sort_value,
};
use crate::domain::product::{PathError, Product};
use crate::domain::product_plan::{PlanKind, ProductPlan, ProductState};
use crate::domain::variant::{Options, Variant};
use crate::error::CatalogError;

/// SQLSTATE pelanggaran kunci unik.
const UNIQUE_VIOLATION: &str = "23505";
/// SQLSTATE pelanggaran kunci asing.
const FOREIGN_KEY_VIOLATION: &str = "23503";
/// SQLSTATE `ON DELETE RESTRICT` (PostgreSQL 18 melaporkan ini, bukan 23503).
const RESTRICT_VIOLATION: &str = "23001";
/// Penambah posisi sementara saat menyusun ulang gambar agar indeks unik tidak bentrok.
const POSITION_SHIFT: i32 = 1000;

pub(crate) fn corrupt(message: &str) -> CatalogError {
    CatalogError::Db(sqlx::Error::Decode(message.into()))
}

/// Mengambil SKU dari `detail` galat unik PostgreSQL: `Key (sku)=(ABC-1) already exists.`
fn conflicting_sku(detail: Option<&str>) -> Vec<String> {
    detail
        .and_then(|d| d.split_once("=("))
        .and_then(|(_, rest)| rest.split_once(')'))
        .map_or_else(Vec::new, |(sku, _)| vec![sku.to_owned()])
}

/// Memetakan kegagalan SQL ke [`CatalogError`].
pub(crate) fn map_db(error: sqlx::Error) -> CatalogError {
    let mapped = error.as_database_error().and_then(|db| {
        let code = db.code()?;
        match (code.as_ref(), db.constraint()) {
            (UNIQUE_VIOLATION, Some("catalog_products_slug_uidx")) => {
                Some(CatalogError::ProductSlugTaken)
            }
            (UNIQUE_VIOLATION, Some("catalog_variants_sku_uidx")) => {
                let detail = db
                    .try_downcast_ref::<sqlx::postgres::PgDatabaseError>()
                    .and_then(sqlx::postgres::PgDatabaseError::detail);
                Some(CatalogError::SkuTaken(conflicting_sku(detail)))
            }
            (UNIQUE_VIOLATION, Some("catalog_variants_options_uidx")) => {
                Some(CatalogError::ProductInvalid(vec![PathError::new(
                    "variants",
                    "DUPLICATE_COMBINATION",
                )]))
            }
            (
                FOREIGN_KEY_VIOLATION | RESTRICT_VIOLATION,
                Some("catalog_products_category_id_fkey"),
            ) => Some(CatalogError::ProductInvalid(vec![PathError::new(
                "category_id",
                "NOT_FOUND",
            )])),
            _ => None,
        }
    });
    mapped.unwrap_or(CatalogError::Db(error))
}

/// Mengambil kunci penasihat transaksi untuk semua penulisan produk; dilepas saat `COMMIT` atau
/// `ROLLBACK`. Satu kunci membuat slug dan SKU unik bebas balapan dan bebas deadlock.
///
/// # Errors
///
/// Kesalahan database.
pub async fn lock(conn: &mut PgConnection) -> Result<(), CatalogError> {
    sqlx::query!("SELECT pg_advisory_xact_lock(hashtext('catalog_products'))::text AS \"locked!\"")
        .fetch_one(&mut *conn)
        .await?;
    Ok(())
}

async fn load_variants(
    conn: &mut PgConnection,
    id: ProductId,
) -> Result<Vec<Variant>, CatalogError> {
    let rows = sqlx::query!(
        "SELECT id, sku, options, label, price, weight_gram, active, position, created_at, updated_at
         FROM catalog_variants WHERE product_id = $1 ORDER BY position",
        id.as_uuid()
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(Variant {
                id: VariantId::from_uuid(r.id),
                sku: r.sku,
                options: serde_json::from_value::<Options>(r.options)
                    .map_err(|_| corrupt("opsi varian rusak"))?,
                label: r.label,
                price: Rupiah::new(r.price).map_err(|_| corrupt("harga varian rusak"))?,
                weight_gram: u32::try_from(r.weight_gram)
                    .map_err(|_| corrupt("berat varian rusak"))?,
                active: r.active,
                position: r.position,
                created_at: r.created_at,
                updated_at: r.updated_at,
            })
        })
        .collect()
}

async fn load_images(
    conn: &mut PgConnection,
    id: ProductId,
) -> Result<Vec<ProductImage>, CatalogError> {
    let rows = sqlx::query!(
        "SELECT id, alt, position AS \"position!\", width, height, content_type
         FROM catalog_images WHERE product_id = $1 ORDER BY position",
        id.as_uuid()
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(ProductImage {
                id: ImageId::from_uuid(r.id),
                alt: r.alt,
                position: r.position,
                width: u32::try_from(r.width).map_err(|_| corrupt("lebar gambar rusak"))?,
                height: u32::try_from(r.height).map_err(|_| corrupt("tinggi gambar rusak"))?,
                kind: ImageType::from_content_type(&r.content_type)
                    .ok_or_else(|| corrupt("tipe gambar rusak"))?,
            })
        })
        .collect()
}

/// Memuat satu produk beserta varian dan gambarnya; `None` bila tidak ada.
///
/// # Errors
///
/// Kesalahan database atau baris yang rusak.
pub async fn load_product(
    conn: &mut PgConnection,
    id: ProductId,
) -> Result<Option<Product>, CatalogError> {
    let Some(r) = sqlx::query!(
        "SELECT id, category_id, name, slug, description, active, price_min, price_max,
                created_at, updated_at
         FROM catalog_products WHERE id = $1",
        id.as_uuid()
    )
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    let price = |value: Option<i64>| {
        value
            .map(|v| Rupiah::new(v).map_err(|_| corrupt("harga produk rusak")))
            .transpose()
    };
    Ok(Some(Product {
        id: ProductId::from_uuid(r.id),
        category_id: CategoryId::from_uuid(r.category_id),
        name: r.name,
        slug: r.slug,
        description: r.description,
        active: r.active,
        price_min: price(r.price_min)?,
        price_max: price(r.price_max)?,
        variants: load_variants(conn, id).await?,
        images: load_images(conn, id).await?,
        created_at: r.created_at,
        updated_at: r.updated_at,
    }))
}

/// Petunjuk untuk memuat keadaan yang relevan dengan satu penulisan.
#[derive(Debug, Clone, Default)]
pub struct StateQuery {
    /// Produk yang diubah; `None` untuk pembuatan.
    pub target: Option<ProductId>,
    /// Kategori tujuan yang perlu diperiksa keberadaannya.
    pub category: Option<CategoryId>,
    /// Dasar slug: slug eksplisit, atau hasil `slugify` nama (slug otomatis dan akhirannya).
    pub slug_base: String,
    /// SKU eksplisit pada masukan (sudah huruf besar).
    pub explicit_skus: Vec<String>,
    /// Id gambar yang disebut masukan.
    pub image_ids: Vec<ImageId>,
}

/// Memuat keadaan di bawah kunci penasihat: slug dan SKU yang relevan, keberadaan kategori,
/// `Staged_Image` (dikunci agar pembersihan tidak menghapusnya di tengah transaksi), dan gambar
/// yang terlampir ke produk lain. `product` diisi pemanggil.
///
/// # Errors
///
/// Kesalahan database atau baris yang rusak.
pub async fn load_state(
    conn: &mut PgConnection,
    query: &StateQuery,
) -> Result<ProductState, CatalogError> {
    let slug_like = format!("{}-%", query.slug_base);
    let slugs = sqlx::query_scalar!(
        "SELECT slug FROM catalog_products WHERE slug = $1 OR slug LIKE $2",
        query.slug_base,
        slug_like
    )
    .fetch_all(&mut *conn)
    .await?;
    let sku_prefix: String = query
        .slug_base
        .to_ascii_uppercase()
        .chars()
        .take(28)
        .collect();
    let sku_like = format!("{sku_prefix}%");
    let skus = sqlx::query!(
        "SELECT id, sku FROM catalog_variants
         WHERE sku = ANY($1) OR sku LIKE $2 OR product_id = $3",
        &query.explicit_skus,
        sku_like,
        query.target.map(|t| t.as_uuid())
    )
    .fetch_all(&mut *conn)
    .await?;
    let category_exists = match query.category {
        None => true,
        Some(id) => {
            sqlx::query_scalar!(
                "SELECT EXISTS (SELECT 1 FROM catalog_categories WHERE id = $1) AS \"exists!\"",
                id.as_uuid()
            )
            .fetch_one(&mut *conn)
            .await?
        }
    };
    let wanted: Vec<Uuid> = query.image_ids.iter().map(ImageId::as_uuid).collect();
    let staged_rows = sqlx::query!(
        "SELECT id, content_type, width, height FROM catalog_images
         WHERE id = ANY($1) AND product_id IS NULL FOR UPDATE",
        &wanted
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut staged = HashMap::new();
    for r in staged_rows {
        let id = ImageId::from_uuid(r.id);
        staged.insert(
            id,
            StagedImage {
                id,
                kind: ImageType::from_content_type(&r.content_type)
                    .ok_or_else(|| corrupt("tipe gambar rusak"))?,
                width: u32::try_from(r.width).map_err(|_| corrupt("lebar gambar rusak"))?,
                height: u32::try_from(r.height).map_err(|_| corrupt("tinggi gambar rusak"))?,
            },
        );
    }
    let elsewhere = sqlx::query_scalar!(
        "SELECT id FROM catalog_images
         WHERE id = ANY($1) AND product_id IS NOT NULL AND product_id IS DISTINCT FROM $2",
        &wanted,
        query.target.map(|t| t.as_uuid())
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(ProductState {
        product: None,
        taken_slugs: slugs.into_iter().collect(),
        taken_skus: skus
            .into_iter()
            .map(|r| (r.sku, VariantId::from_uuid(r.id)))
            .collect(),
        category_exists,
        staged,
        attached_elsewhere: elsewhere
            .into_iter()
            .map(ImageId::from_uuid)
            .collect::<HashSet<_>>(),
    })
}

async fn write_product_row(
    conn: &mut PgConnection,
    plan: &ProductPlan,
) -> Result<(), CatalogError> {
    let p = &plan.product;
    sqlx::query!(
        "INSERT INTO catalog_products
            (id, category_id, name, slug, description, active, price_min, price_max,
             created_at, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         ON CONFLICT (id) DO UPDATE SET
            category_id = EXCLUDED.category_id, name = EXCLUDED.name, slug = EXCLUDED.slug,
            description = EXCLUDED.description, active = EXCLUDED.active,
            price_min = EXCLUDED.price_min, price_max = EXCLUDED.price_max,
            updated_at = EXCLUDED.updated_at",
        p.id.as_uuid(),
        p.category_id.as_uuid(),
        p.name,
        p.slug,
        p.description,
        p.active,
        p.price_min.map(Rupiah::value),
        p.price_max.map(Rupiah::value),
        p.created_at,
        p.updated_at,
    )
    .execute(&mut *conn)
    .await
    .map_err(map_db)?;
    Ok(())
}

async fn write_variants(conn: &mut PgConnection, plan: &ProductPlan) -> Result<(), CatalogError> {
    let ids: Vec<Uuid> = plan
        .variants_delete
        .iter()
        .map(VariantId::as_uuid)
        .collect();
    sqlx::query!("DELETE FROM catalog_variants WHERE id = ANY($1)", &ids)
        .execute(&mut *conn)
        .await?;
    for v in &plan.variants_upsert {
        let options =
            serde_json::to_value(&v.options).map_err(|_| corrupt("opsi tak terserialisasi"))?;
        sqlx::query!(
            "INSERT INTO catalog_variants
                (id, product_id, sku, options, options_key, label, price, weight_gram, active,
                 position, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
             ON CONFLICT (id) DO UPDATE SET
                sku = EXCLUDED.sku, options = EXCLUDED.options, options_key = EXCLUDED.options_key,
                label = EXCLUDED.label, price = EXCLUDED.price, weight_gram = EXCLUDED.weight_gram,
                active = EXCLUDED.active, position = EXCLUDED.position,
                updated_at = EXCLUDED.updated_at",
            v.id.as_uuid(),
            plan.product.id.as_uuid(),
            v.sku,
            options,
            v.options.key(),
            v.label,
            v.price.value(),
            i32::try_from(v.weight_gram).map_err(|_| corrupt("berat terlalu besar"))?,
            v.active,
            v.position,
            v.created_at,
            v.updated_at,
        )
        .execute(&mut *conn)
        .await
        .map_err(map_db)?;
    }
    Ok(())
}

async fn write_images(conn: &mut PgConnection, plan: &ProductPlan) -> Result<(), CatalogError> {
    let product = plan.product.id.as_uuid();
    let detach: Vec<Uuid> = plan.images_detach.iter().map(ImageId::as_uuid).collect();
    sqlx::query!("DELETE FROM catalog_images WHERE id = ANY($1)", &detach)
        .execute(&mut *conn)
        .await?;
    // Geser dulu semua posisi agar urutan baru tidak bentrok dengan indeks unik.
    sqlx::query!(
        "UPDATE catalog_images SET position = position + $2 WHERE product_id = $1",
        product,
        POSITION_SHIFT
    )
    .execute(&mut *conn)
    .await?;
    for image in &plan.images_attach {
        let done = sqlx::query!(
            "UPDATE catalog_images SET product_id = $1, position = $2, alt = $3 WHERE id = $4",
            product,
            image.position,
            image.alt,
            image.id.as_uuid()
        )
        .execute(&mut *conn)
        .await?;
        if done.rows_affected() != 1 {
            return Err(CatalogError::ProductInvalid(vec![PathError::new(
                "images",
                "NOT_FOUND",
            )]));
        }
    }
    Ok(())
}

/// Menulis rencana: produk, lalu varian (hapus lebih dulu agar SKU yang dibebaskan bisa dipakai
/// ulang), lalu gambar. Penghapusan produk cukup menghapus barisnya (varian dan gambar ikut).
///
/// # Errors
///
/// [`CatalogError::ProductSlugTaken`], [`CatalogError::SkuTaken`],
/// [`CatalogError::ProductInvalid`] (pelanggaran batasan), atau kesalahan database.
pub async fn apply(conn: &mut PgConnection, plan: &ProductPlan) -> Result<(), CatalogError> {
    if plan.kind == PlanKind::Delete {
        sqlx::query!(
            "DELETE FROM catalog_products WHERE id = $1",
            plan.product.id.as_uuid()
        )
        .execute(&mut *conn)
        .await?;
        return Ok(());
    }
    write_product_row(conn, plan).await?;
    write_variants(conn, plan).await?;
    if plan.images_changed {
        write_images(conn, plan).await?;
    }
    Ok(())
}

/// Daftar admin: urut `updated_at` menurun lalu `id`, kursor keyset, `limit + 1` baris dibaca
/// untuk mengetahui ada halaman berikutnya (Requirement 11.1).
///
/// # Errors
///
/// Kesalahan database atau baris yang rusak.
pub async fn admin_list(
    conn: &mut PgConnection,
    filter: &AdminProductFilter,
    limit: u16,
    after: Option<&ListCursor>,
) -> Result<ProductPage, CatalogError> {
    let pattern = filter.q.as_deref().map(contains_pattern);
    let after_ts = after.and_then(|c| from_micros(c.value));
    let after_id = after.map(|c| c.id.as_uuid());
    let rows = sqlx::query!(
        "SELECT p.id, p.name, p.slug, p.category_id, p.active, p.price_min, p.price_max, p.updated_at,
                (SELECT count(*) FROM catalog_variants v WHERE v.product_id = p.id) AS \"variant_count!\",
                i.id AS \"image_id?\", i.alt AS image_alt
         FROM catalog_products p
         LEFT JOIN catalog_images i ON i.product_id = p.id AND i.position = 0
         WHERE ($1::text IS NULL
                OR p.name ILIKE $1 ESCAPE '\\'
                OR EXISTS (SELECT 1 FROM catalog_variants v WHERE v.product_id = p.id AND v.sku ILIKE $1 ESCAPE '\\'))
           AND ($2::uuid IS NULL OR p.category_id = $2
                OR p.category_id IN (SELECT id FROM catalog_categories WHERE parent_id = $2))
           AND ($3::boolean IS NULL OR p.active = $3)
           AND ($4::timestamptz IS NULL OR (p.updated_at, p.id) < ($4, $5))
         ORDER BY p.updated_at DESC, p.id DESC
         LIMIT $6",
        pattern,
        filter.category_id.map(|c| c.as_uuid()),
        filter.active,
        after_ts,
        after_id,
        i64::from(limit) + 1,
    )
    .fetch_all(&mut *conn)
    .await?;
    let has_more = rows.len() > usize::from(limit);
    let mut items = Vec::with_capacity(rows.len());
    for r in rows.into_iter().take(usize::from(limit)) {
        let price = |value: Option<i64>| {
            value
                .map(|v| Rupiah::new(v).map_err(|_| corrupt("harga produk rusak")))
                .transpose()
        };
        items.push(AdminProductSummary {
            id: ProductId::from_uuid(r.id),
            name: r.name,
            slug: r.slug,
            category_id: CategoryId::from_uuid(r.category_id),
            active: r.active,
            price_min: price(r.price_min)?,
            price_max: price(r.price_max)?,
            variant_count: r.variant_count,
            image: r.image_id.map(|id| SummaryImage {
                id: ImageId::from_uuid(id),
                url: format!("{}{id}", crate::domain::listing::MEDIA_PREFIX),
                alt: r.image_alt.clone(),
            }),
            updated_at: r.updated_at,
        });
    }
    let next_cursor = if has_more {
        items.last().map(|last| {
            encode_cursor(&ListCursor {
                sort: SortKey::Newest,
                value: sort_value(SortKey::Newest, Rupiah::ZERO, last.updated_at),
                id: last.id,
            })
        })
    } else {
        None
    };
    Ok(ProductPage { items, next_cursor })
}

/// Baris kartu publik sebelum gambar utama dipasang.
pub(crate) struct CardRow {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    pub(crate) slug: String,
    pub(crate) price_min: i64,
    pub(crate) price_max: i64,
    pub(crate) created_at: Timestamp,
    pub(crate) category_name: String,
    pub(crate) category_slug: String,
}

/// Baris kartu untuk satu halaman (satu lebih banyak dari batas, penanda halaman berikutnya).
async fn public_rows(
    conn: &mut PgConnection,
    query: &PublicListQuery,
) -> Result<Vec<CardRow>, CatalogError> {
    let limit = i64::from(query.limit) + 1;
    let category = query.category.as_deref();
    let (after_value, after_id) = query
        .after
        .map_or((None, None), |c| (Some(c.value), Some(c.id.as_uuid())));
    let after_ts = after_value.and_then(from_micros);
    let price_min = query.price.min.map(Rupiah::value);
    let price_max = query.price.max.map(Rupiah::value);
    let rows: Vec<CardRow> = match query.sort {
        // Relevansi hanya untuk pencarian (`search_repo`); use case menolaknya sebelum sampai sini.
        SortKey::Newest | SortKey::Relevance => sqlx::query_as!(
            CardRow,
            "SELECT p.id, p.name, p.slug, p.price_min AS \"price_min!\", p.price_max AS \"price_max!\",
                    p.created_at, c.name AS category_name, c.slug AS category_slug
             FROM catalog_products p
             JOIN catalog_categories c ON c.id = p.category_id
             LEFT JOIN catalog_categories parent ON parent.id = c.parent_id
             WHERE p.active AND p.price_min IS NOT NULL AND c.active AND (parent.id IS NULL OR parent.active)
               AND ($1::text IS NULL OR c.slug = $1 OR parent.slug = $1)
               AND (($5::bigint IS NULL AND $6::bigint IS NULL) OR EXISTS (
                    SELECT 1 FROM catalog_variants v WHERE v.product_id = p.id AND v.active
                      AND v.price >= coalesce($5::bigint, 0)
                      AND v.price <= coalesce($6::bigint, 9223372036854775807)))
               AND ($2::timestamptz IS NULL OR (p.created_at, p.id) < ($2, $3))
             ORDER BY p.created_at DESC, p.id DESC LIMIT $4",
            category,
            after_ts,
            after_id,
            limit,
            price_min,
            price_max
        )
        .fetch_all(&mut *conn)
        .await?,
        SortKey::PriceAsc => sqlx::query_as!(
            CardRow,
            "SELECT p.id, p.name, p.slug, p.price_min AS \"price_min!\", p.price_max AS \"price_max!\",
                    p.created_at, c.name AS category_name, c.slug AS category_slug
             FROM catalog_products p
             JOIN catalog_categories c ON c.id = p.category_id
             LEFT JOIN catalog_categories parent ON parent.id = c.parent_id
             WHERE p.active AND p.price_min IS NOT NULL AND c.active AND (parent.id IS NULL OR parent.active)
               AND ($1::text IS NULL OR c.slug = $1 OR parent.slug = $1)
               AND (($5::bigint IS NULL AND $6::bigint IS NULL) OR EXISTS (
                    SELECT 1 FROM catalog_variants v WHERE v.product_id = p.id AND v.active
                      AND v.price >= coalesce($5::bigint, 0)
                      AND v.price <= coalesce($6::bigint, 9223372036854775807)))
               AND ($2::bigint IS NULL OR (p.price_min, p.id) > ($2, $3))
             ORDER BY p.price_min ASC, p.id ASC LIMIT $4",
            category,
            after_value,
            after_id,
            limit,
            price_min,
            price_max
        )
        .fetch_all(&mut *conn)
        .await?,
        SortKey::PriceDesc => sqlx::query_as!(
            CardRow,
            "SELECT p.id, p.name, p.slug, p.price_min AS \"price_min!\", p.price_max AS \"price_max!\",
                    p.created_at, c.name AS category_name, c.slug AS category_slug
             FROM catalog_products p
             JOIN catalog_categories c ON c.id = p.category_id
             LEFT JOIN catalog_categories parent ON parent.id = c.parent_id
             WHERE p.active AND p.price_min IS NOT NULL AND c.active AND (parent.id IS NULL OR parent.active)
               AND ($1::text IS NULL OR c.slug = $1 OR parent.slug = $1)
               AND (($5::bigint IS NULL AND $6::bigint IS NULL) OR EXISTS (
                    SELECT 1 FROM catalog_variants v WHERE v.product_id = p.id AND v.active
                      AND v.price >= coalesce($5::bigint, 0)
                      AND v.price <= coalesce($6::bigint, 9223372036854775807)))
               AND ($2::bigint IS NULL OR (p.price_min, p.id) < ($2, $3))
             ORDER BY p.price_min DESC, p.id DESC LIMIT $4",
            category,
            after_value,
            after_id,
            limit,
            price_min,
            price_max
        )
        .fetch_all(&mut *conn)
        .await?,
    };
    Ok(rows)
}

/// Daftar publik: hanya produk yang tampil (aktif, punya varian aktif, kategori dan induk aktif),
/// urut dan kursor keyset menurut `query.sort`; gambar utama diambil dengan satu kueri
/// (Requirement 12.1 sampai 12.3).
///
/// # Errors
///
/// Kesalahan database atau baris yang rusak.
pub async fn public_list(
    conn: &mut PgConnection,
    query: &PublicListQuery,
) -> Result<PublicPage, CatalogError> {
    let rows = public_rows(&mut *conn, query).await?;
    let has_more = rows.len() > usize::from(query.limit);
    let rows: Vec<CardRow> = rows.into_iter().take(usize::from(query.limit)).collect();
    let next_cursor = if has_more {
        rows.last().map(|last| {
            encode_cursor(&ListCursor {
                sort: query.sort,
                value: sort_value(
                    query.sort,
                    Rupiah::new(last.price_min).unwrap_or(Rupiah::ZERO),
                    last.created_at,
                ),
                id: ProductId::from_uuid(last.id),
            })
        })
    } else {
        None
    };
    build_page(conn, rows, next_cursor).await
}

/// Melengkapi baris kartu dengan gambar utama dan id varian aktif (dua kueri untuk seluruh
/// halaman), lalu menyusun halaman. Dipakai daftar dan pencarian.
///
/// # Errors
///
/// Kesalahan database atau baris yang rusak.
pub(crate) async fn build_page(
    conn: &mut PgConnection,
    rows: Vec<CardRow>,
    next_cursor: Option<String>,
) -> Result<PublicPage, CatalogError> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let images = sqlx::query!(
        "SELECT product_id AS \"product_id!\", id, alt, width, height
         FROM catalog_images WHERE product_id = ANY($1) AND position = 0",
        &ids
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut by_product: HashMap<Uuid, PublicImage> = HashMap::new();
    for r in images {
        by_product.insert(
            r.product_id,
            PublicImage {
                url: format!("{}{}", crate::domain::listing::MEDIA_PREFIX, r.id),
                alt: r.alt,
                width: u32::try_from(r.width).map_err(|_| corrupt("lebar gambar rusak"))?,
                height: u32::try_from(r.height).map_err(|_| corrupt("tinggi gambar rusak"))?,
            },
        );
    }
    let mut active_ids: HashMap<Uuid, Vec<VariantId>> = HashMap::new();
    for r in sqlx::query!(
        "SELECT product_id, id FROM catalog_variants
         WHERE product_id = ANY($1) AND active ORDER BY position",
        &ids
    )
    .fetch_all(&mut *conn)
    .await?
    {
        active_ids
            .entry(r.product_id)
            .or_default()
            .push(VariantId::from_uuid(r.id));
    }
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        items.push(PublicProductCard {
            id: ProductId::from_uuid(r.id),
            name: r.name,
            slug: r.slug,
            price_min: Rupiah::new(r.price_min).map_err(|_| corrupt("harga produk rusak"))?,
            price_max: Rupiah::new(r.price_max).map_err(|_| corrupt("harga produk rusak"))?,
            image: by_product.remove(&r.id),
            category: CategoryRef {
                name: r.category_name,
                slug: r.category_slug,
            },
            active_variant_ids: active_ids.remove(&r.id).unwrap_or_default(),
        });
    }
    Ok(PublicPage { items, next_cursor })
}

/// Ringkasan varian menurut id (varian yang tidak ada dilewati), urut menurut id.
///
/// # Errors
///
/// Kesalahan database.
pub async fn variant_briefs(
    conn: &mut PgConnection,
    ids: &[VariantId],
) -> Result<Vec<VariantBrief>, CatalogError> {
    let ids: Vec<Uuid> = ids.iter().map(VariantId::as_uuid).collect();
    let rows = sqlx::query!(
        "SELECT v.id, v.product_id, p.name AS product_name, v.sku, v.label, v.active
         FROM catalog_variants v JOIN catalog_products p ON p.id = v.product_id
         WHERE v.id = ANY($1) ORDER BY v.id",
        &ids
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| VariantBrief {
            variant_id: VariantId::from_uuid(r.id),
            product_id: ProductId::from_uuid(r.product_id),
            product_name: r.product_name,
            sku: r.sku,
            label: r.label,
            active: r.active,
        })
        .collect())
}

/// Id semua varian satu produk (kosong bila produk tidak ada), urut menurut posisi.
///
/// # Errors
///
/// Kesalahan database.
pub async fn variant_ids_of_product(
    conn: &mut PgConnection,
    product: ProductId,
) -> Result<Vec<VariantId>, CatalogError> {
    let rows = sqlx::query_scalar!(
        "SELECT id FROM catalog_variants WHERE product_id = $1 ORDER BY position",
        product.as_uuid()
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(VariantId::from_uuid).collect())
}

/// Produk yang tampil menurut slug beserta kategori dan induknya; `None` bila slug tidak ada atau
/// produk tidak tampil (kedua kasus tidak dibedakan).
///
/// # Errors
///
/// Kesalahan database atau baris yang rusak.
pub async fn public_lookup(
    conn: &mut PgConnection,
    slug: &str,
) -> Result<Option<(Product, CategoryRef, Vec<CategoryRef>)>, CatalogError> {
    let Some(r) = sqlx::query!(
        "SELECT p.id, c.name AS category_name, c.slug AS category_slug,
                parent.name AS \"parent_name?\", parent.slug AS \"parent_slug?\"
         FROM catalog_products p
         JOIN catalog_categories c ON c.id = p.category_id
         LEFT JOIN catalog_categories parent ON parent.id = c.parent_id
         WHERE p.slug = $1 AND p.active AND p.price_min IS NOT NULL
           AND c.active AND (parent.id IS NULL OR parent.active)",
        slug
    )
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    let Some(product) = load_product(conn, ProductId::from_uuid(r.id)).await? else {
        return Ok(None);
    };
    let ancestors = match (r.parent_name, r.parent_slug) {
        (Some(name), Some(slug)) => vec![CategoryRef { name, slug }],
        _ => Vec::new(),
    };
    Ok(Some((
        product,
        CategoryRef {
            name: r.category_name,
            slug: r.category_slug,
        },
        ancestors,
    )))
}

#[cfg(test)]
mod corrupt_tests {
    use super::corrupt;
    use crate::CatalogError;

    #[test]
    fn corrupt_rows_become_database_decode_errors() {
        assert!(matches!(
            corrupt("rusak"),
            CatalogError::Db(sqlx::Error::Decode(_))
        ));
    }
}
