//! Repositori pencarian, saran, dan sitemap toko (SPEC-013 C1, Requirement 5, 6, dan 11.5).
//!
//! Kueri pencarian disusun dari potongan teks tetap (tidak pernah dari masukan pengguna; semua nilai
//! diikat sebagai parameter) dan dijalankan dengan `.persistent(false)`: tanpa itu PostgreSQL beralih
//! ke rencana generik sejak eksekusi keenam pada koneksi yang sama dan kueri melambat belasan kali
//! lipat (percobaan SPEC-013 C1).

use shared_kernel::{ProductId, Rupiah, Timestamp};
use sqlx::types::Uuid;
use sqlx::{PgConnection, Row};

use super::product_repo::{CardRow, build_page};
use crate::domain::listing::{
    ListCursor, PublicPage, SortKey, encode_cursor, from_micros, sort_value,
};
use crate::domain::search::{PriceRange, SearchQuery, relevance_value, split_relevance_value};
use crate::error::CatalogError;

/// Jumlah produk dan kategori pada saran (Requirement 6.1).
const SUGGEST_PRODUCTS: i64 = 6;
const SUGGEST_CATEGORIES: i64 = 3;
/// Batas produk di sitemap (batas protokol sitemap 50.000 URL dikurangi ruang untuk kategori).
pub const SITEMAP_PRODUCT_LIMIT: i64 = 45_000;

/// Teks gabungan yang dicocokkan: nama produk, kategori, dan kategori induknya.
const HAYSTACK: &str =
    "(p.name_search || ' ' || c.name_search || ' ' || coalesce(pa.name_search, ''))";

/// Produk yang tampil dengan kata kunci cocok. `$1` pola kata, `$2` pola awalan, `$3` kategori,
/// `$4` dan `$5` rentang harga.
const MATCHING_PRODUCTS: &str = "
    SELECT p.id, p.name, p.slug, p.price_min, p.price_max, p.created_at,
           c.name AS category_name, c.slug AS category_slug,
           CASE WHEN p.name_search LIKE $2 THEN 2
                WHEN p.name_search LIKE ALL ($1::text[]) THEN 1 ELSE 0 END AS score
    FROM catalog_products p
    JOIN catalog_categories c ON c.id = p.category_id
    LEFT JOIN catalog_categories pa ON pa.id = c.parent_id
    WHERE p.active AND p.price_min IS NOT NULL AND c.active AND (pa.id IS NULL OR pa.active)
      AND ($3::text IS NULL OR c.slug = $3 OR pa.slug = $3)
      AND HAYSTACK LIKE ALL ($1::text[])
      AND (($4::bigint IS NULL AND $5::bigint IS NULL) OR EXISTS (
           SELECT 1 FROM catalog_variants v WHERE v.product_id = p.id AND v.active
             AND v.price >= coalesce($4::bigint, 0)
             AND v.price <= coalesce($5::bigint, 9223372036854775807)))";

fn matching_products() -> String {
    MATCHING_PRODUCTS.replace("HAYSTACK", HAYSTACK)
}

/// Parameter pencarian.
#[derive(Debug, Clone)]
pub struct SearchParams<'a> {
    /// Kata kunci.
    pub query: &'a SearchQuery,
    /// Slug kategori (mencakup subkategori aktifnya).
    pub category: Option<&'a str>,
    /// Filter harga.
    pub price: PriceRange,
    /// Urutan.
    pub sort: SortKey,
    /// Jumlah per halaman.
    pub limit: u16,
    /// Kursor halaman sebelumnya.
    pub after: Option<ListCursor>,
}

fn row_to_card(row: &sqlx::postgres::PgRow) -> Result<(CardRow, i32), sqlx::Error> {
    Ok((
        CardRow {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            slug: row.try_get("slug")?,
            price_min: row.try_get("price_min")?,
            price_max: row.try_get("price_max")?,
            created_at: row.try_get("created_at")?,
            category_name: row.try_get("category_name")?,
            category_slug: row.try_get("category_slug")?,
        },
        row.try_get("score")?,
    ))
}

/// Pencarian: produk yang tampil dan cocok, menurut `sort`, dengan kursor keyset.
///
/// # Errors
///
/// Kesalahan database atau baris yang rusak.
pub async fn search(
    conn: &mut PgConnection,
    params: &SearchParams<'_>,
) -> Result<PublicPage, CatalogError> {
    let (keyset, order) = match params.sort {
        SortKey::Relevance => (
            "($7::int IS NULL OR (score, created_at, id) < ($7::int, $8::timestamptz, $9::uuid))",
            "score DESC, created_at DESC, id DESC",
        ),
        SortKey::Newest => (
            "($7::timestamptz IS NULL OR (created_at, id) < ($7::timestamptz, $8::uuid))",
            "created_at DESC, id DESC",
        ),
        SortKey::PriceAsc => (
            "($7::bigint IS NULL OR (price_min, id) > ($7::bigint, $8::uuid))",
            "price_min ASC, id ASC",
        ),
        SortKey::PriceDesc => (
            "($7::bigint IS NULL OR (price_min, id) < ($7::bigint, $8::uuid))",
            "price_min DESC, id DESC",
        ),
    };
    let sql = format!(
        "SELECT * FROM ({}) t WHERE {keyset} ORDER BY {order} LIMIT $6",
        matching_products()
    );
    let mut query = sqlx::query(sqlx::AssertSqlSafe(sql))
        .persistent(false)
        .bind(params.query.word_patterns())
        .bind(params.query.prefix())
        .bind(params.category)
        .bind(params.price.min.map(Rupiah::value))
        .bind(params.price.max.map(Rupiah::value))
        .bind(i64::from(params.limit) + 1);
    let after = params.after;
    query = match (params.sort, after) {
        (SortKey::Relevance, Some(c)) => {
            let (score, micros) = split_relevance_value(c.value);
            query
                .bind(Some(i32::from(score)))
                .bind(from_micros(micros))
                .bind(Some(c.id.as_uuid()))
        }
        (SortKey::Relevance, None) => query
            .bind(None::<i32>)
            .bind(None::<Timestamp>)
            .bind(None::<Uuid>),
        (SortKey::Newest, Some(c)) => query.bind(from_micros(c.value)).bind(Some(c.id.as_uuid())),
        (SortKey::Newest, None) => query.bind(None::<Timestamp>).bind(None::<Uuid>),
        (_, Some(c)) => query.bind(Some(c.value)).bind(Some(c.id.as_uuid())),
        (_, None) => query.bind(None::<i64>).bind(None::<Uuid>),
    };
    let raw = query.fetch_all(&mut *conn).await?;
    let mut rows: Vec<(CardRow, i32)> = raw.iter().map(row_to_card).collect::<Result<_, _>>()?;
    let has_more = rows.len() > usize::from(params.limit);
    rows.truncate(usize::from(params.limit));
    let next_cursor = if has_more {
        rows.last().map(|(last, score)| {
            let base = sort_value(
                params.sort,
                Rupiah::new(last.price_min).unwrap_or(Rupiah::ZERO),
                last.created_at,
            );
            let value = if params.sort == SortKey::Relevance {
                relevance_value(u8::try_from(*score).unwrap_or(0), base)
            } else {
                base
            };
            encode_cursor(&ListCursor {
                sort: params.sort,
                value,
                id: ProductId::from_uuid(last.id),
            })
        })
    } else {
        None
    };
    let rows = rows.into_iter().map(|(card, _)| card).collect();
    build_page(conn, rows, next_cursor).await
}

/// Satu saran: nama dan slug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
}

/// Saran saat mengetik (Requirement 6.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Suggestions {
    /// Paling banyak 6 produk.
    pub products: Vec<Suggestion>,
    /// Paling banyak 3 kategori aktif.
    pub categories: Vec<Suggestion>,
}

/// Saran produk dan kategori untuk kata kunci.
///
/// # Errors
///
/// Kesalahan database.
pub async fn suggest(
    conn: &mut PgConnection,
    query: &SearchQuery,
) -> Result<Suggestions, CatalogError> {
    let sql = format!(
        "SELECT name, slug FROM ({}) t ORDER BY score DESC, created_at DESC, id DESC LIMIT $6",
        matching_products()
    );
    let products = sqlx::query(sqlx::AssertSqlSafe(sql))
        .persistent(false)
        .bind(query.word_patterns())
        .bind(query.prefix())
        .bind(None::<&str>)
        .bind(None::<i64>)
        .bind(None::<i64>)
        .bind(SUGGEST_PRODUCTS)
        .fetch_all(&mut *conn)
        .await?;
    let categories = sqlx::query(
        "SELECT c.name, c.slug
         FROM catalog_categories c
         LEFT JOIN catalog_categories pa ON pa.id = c.parent_id
         WHERE c.active AND (pa.id IS NULL OR pa.active)
           AND (c.name_search || ' ' || coalesce(pa.name_search, '')) LIKE ALL ($1::text[])
         ORDER BY (c.name_search LIKE $2) DESC, c.position, c.id
         LIMIT $3",
    )
    .persistent(false)
    .bind(query.word_patterns())
    .bind(query.prefix())
    .bind(SUGGEST_CATEGORIES)
    .fetch_all(&mut *conn)
    .await?;
    let to_suggestions =
        |rows: Vec<sqlx::postgres::PgRow>| -> Result<Vec<Suggestion>, sqlx::Error> {
            rows.iter()
                .map(|r| {
                    Ok(Suggestion {
                        name: r.try_get("name")?,
                        slug: r.try_get("slug")?,
                    })
                })
                .collect()
        };
    Ok(Suggestions {
        products: to_suggestions(products)?,
        categories: to_suggestions(categories)?,
    })
}

/// Slug kategori dan produk yang tampil, untuk sitemap (Requirement 11.5).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SitemapSlugs {
    /// Slug kategori aktif (induk aktif).
    pub categories: Vec<String>,
    /// Slug produk yang tampil, terbaru lebih dulu, paling banyak 45.000.
    pub products: Vec<String>,
}

/// Semua slug yang tampil untuk sitemap.
///
/// # Errors
///
/// Kesalahan database.
pub async fn sitemap(conn: &mut PgConnection) -> Result<SitemapSlugs, CatalogError> {
    let categories = sqlx::query!(
        "SELECT c.slug FROM catalog_categories c
         LEFT JOIN catalog_categories pa ON pa.id = c.parent_id
         WHERE c.active AND (pa.id IS NULL OR pa.active)
         ORDER BY c.parent_id NULLS FIRST, c.position, c.id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let products = sqlx::query!(
        "SELECT p.slug FROM catalog_products p
         JOIN catalog_categories c ON c.id = p.category_id
         LEFT JOIN catalog_categories pa ON pa.id = c.parent_id
         WHERE p.active AND p.price_min IS NOT NULL AND c.active AND (pa.id IS NULL OR pa.active)
         ORDER BY p.created_at DESC, p.id DESC LIMIT $1",
        SITEMAP_PRODUCT_LIMIT
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(SitemapSlugs {
        categories: categories.into_iter().map(|r| r.slug).collect(),
        products: products.into_iter().map(|r| r.slug).collect(),
    })
}
