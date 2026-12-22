//! Repositori kategori: kunci penasihat, baca, tulis rencana, dan pemetaan pelanggaran batasan
//! (SPEC-010 design C2). Pemetaan hanyalah jaring kedua; jalur normal sudah ditolak fungsi murni.

use shared_kernel::CategoryId;
use sqlx::PgConnection;

use crate::domain::category::Category;
use crate::domain::tree::Plan;
use crate::error::CatalogError;

/// SQLSTATE pelanggaran kunci unik.
const UNIQUE_VIOLATION: &str = "23505";
/// SQLSTATE pelanggaran kunci asing.
const FOREIGN_KEY_VIOLATION: &str = "23503";
/// SQLSTATE `ON DELETE RESTRICT` (PostgreSQL 18 melaporkan ini, bukan 23503).
const RESTRICT_VIOLATION: &str = "23001";
/// SQLSTATE yang dipakai pemicu kedalaman.
const RAISE_EXCEPTION: &str = "P0001";
/// Pesan tetap pemicu kedalaman.
const DEPTH_MESSAGE: &str = "catalog_category_depth";

/// Memetakan kegagalan SQL ke [`CatalogError`]. `deleting` menentukan arti pelanggaran kunci asing:
/// saat `DELETE` berarti masih punya anak (atau produk), selain itu induk tidak sah.
pub(crate) fn map_db(error: sqlx::Error, deleting: bool) -> CatalogError {
    let mapped = error.as_database_error().and_then(|db| {
        let code = db.code()?;
        match (code.as_ref(), db.constraint()) {
            (UNIQUE_VIOLATION, Some("catalog_categories_slug_uidx")) => {
                Some(CatalogError::SlugTaken)
            }
            (UNIQUE_VIOLATION, Some("catalog_categories_sibling_name_uidx")) => {
                Some(CatalogError::NameTaken)
            }
            (FOREIGN_KEY_VIOLATION | RESTRICT_VIOLATION, _) if deleting => {
                Some(CatalogError::NotEmpty)
            }
            (FOREIGN_KEY_VIOLATION, _) => Some(CatalogError::ParentInvalid),
            (RAISE_EXCEPTION, _) if db.message() == DEPTH_MESSAGE => {
                Some(CatalogError::ParentInvalid)
            }
            _ => None,
        }
    });
    mapped.unwrap_or(CatalogError::Db(error))
}

/// Mengambil kunci penasihat transaksi untuk semua penulisan kategori; dilepas saat `COMMIT` atau
/// `ROLLBACK`. Satu kunci membuat aturan lintas-baris bebas balapan dan bebas deadlock.
///
/// # Errors
///
/// Kesalahan database.
pub async fn lock(conn: &mut PgConnection) -> Result<(), CatalogError> {
    sqlx::query!(
        "SELECT pg_advisory_xact_lock(hashtext('catalog_categories'))::text AS \"locked!\""
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(())
}

fn row_to_category(
    id: sqlx::types::Uuid,
    parent_id: Option<sqlx::types::Uuid>,
    rest: (String, String, Option<String>, i32, bool),
    created_at: time::OffsetDateTime,
    updated_at: time::OffsetDateTime,
) -> Category {
    let (name, slug, description, position, active) = rest;
    Category {
        id: CategoryId::from_uuid(id),
        parent_id: parent_id.map(CategoryId::from_uuid),
        name,
        slug,
        description,
        position,
        active,
        created_at,
        updated_at,
    }
}

/// Memuat semua kategori (paling banyak 500 baris), urut id.
///
/// # Errors
///
/// Kesalahan database.
pub async fn load_all(conn: &mut PgConnection) -> Result<Vec<Category>, CatalogError> {
    let rows = sqlx::query!(
        "SELECT id, parent_id, name, slug, description, position, active, created_at, updated_at
         FROM catalog_categories ORDER BY id"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            row_to_category(
                r.id,
                r.parent_id,
                (r.name, r.slug, r.description, r.position, r.active),
                r.created_at,
                r.updated_at,
            )
        })
        .collect())
}

/// Memuat hanya kategori aktif untuk API publik; induk tidak aktif disaring oleh fungsi murni.
///
/// # Errors
///
/// Kesalahan database.
pub async fn load_active(conn: &mut PgConnection) -> Result<Vec<Category>, CatalogError> {
    let rows = sqlx::query!(
        "SELECT id, parent_id, name, slug, description, position, active, created_at, updated_at
         FROM catalog_categories WHERE active ORDER BY id"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            row_to_category(
                r.id,
                r.parent_id,
                (r.name, r.slug, r.description, r.position, r.active),
                r.created_at,
                r.updated_at,
            )
        })
        .collect())
}

/// Menulis rencana: `DELETE` bila ada, lalu upsert satu per satu menurut urutan id.
///
/// # Errors
///
/// [`CatalogError::SlugTaken`], [`CatalogError::NameTaken`], [`CatalogError::ParentInvalid`],
/// [`CatalogError::NotEmpty`] (pelanggaran batasan), atau kesalahan database.
pub async fn apply(conn: &mut PgConnection, plan: &Plan) -> Result<(), CatalogError> {
    if let Some(id) = plan.delete {
        sqlx::query!("DELETE FROM catalog_categories WHERE id = $1", id.as_uuid())
            .execute(&mut *conn)
            .await
            .map_err(|e| map_db(e, true))?;
    }
    for c in &plan.upserts {
        sqlx::query!(
            "INSERT INTO catalog_categories
                (id, parent_id, name, slug, description, position, active, created_at, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (id) DO UPDATE SET
                parent_id = EXCLUDED.parent_id, name = EXCLUDED.name, slug = EXCLUDED.slug,
                description = EXCLUDED.description, position = EXCLUDED.position,
                active = EXCLUDED.active, updated_at = EXCLUDED.updated_at",
            c.id.as_uuid(),
            c.parent_id.map(|p| p.as_uuid()),
            c.name,
            c.slug,
            c.description,
            c.position,
            c.active,
            c.created_at,
            c.updated_at,
        )
        .execute(&mut *conn)
        .await
        .map_err(|e| map_db(e, false))?;
    }
    Ok(())
}
