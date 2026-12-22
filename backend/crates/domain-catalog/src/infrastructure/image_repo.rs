//! Repositori `SQLx` gambar: baris gambar, pelampiran, dan daftar berkas yatim (SPEC-011 C4).

use std::collections::HashSet;

use shared_kernel::{AdminUserId, ImageId, ProductId, Timestamp};
use sqlx::PgConnection;
use sqlx::types::Uuid;

use crate::domain::image::ImageType;
use crate::error::CatalogError;

/// Satu baris gambar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageRow {
    /// Id gambar.
    pub id: ImageId,
    /// Produk pemilik; `None` untuk `Staged_Image`.
    pub product_id: Option<ProductId>,
    /// Tipe tersimpan.
    pub kind: ImageType,
    /// Kunci berkas di penyimpanan.
    pub file_key: String,
    /// Lebar.
    pub width: u32,
    /// Tinggi.
    pub height: u32,
    /// Ukuran berkas (byte).
    pub bytes: u32,
    /// Waktu dibuat.
    pub created_at: Timestamp,
}

fn corrupt(message: &str) -> CatalogError {
    CatalogError::Db(sqlx::Error::Decode(message.into()))
}

/// Menyimpan baris `Staged_Image` baru.
///
/// # Errors
///
/// Kesalahan database.
pub async fn insert_staged(
    conn: &mut PgConnection,
    row: &ImageRow,
    uploaded_by: AdminUserId,
) -> Result<(), CatalogError> {
    sqlx::query!(
        "INSERT INTO catalog_images
            (id, product_id, position, alt, content_type, file_key, width, height, bytes,
             uploaded_by, created_at)
         VALUES ($1, NULL, NULL, NULL, $2, $3, $4, $5, $6, $7, $8)",
        row.id.as_uuid(),
        row.kind.content_type(),
        row.file_key,
        i32::try_from(row.width).map_err(|_| corrupt("lebar terlalu besar"))?,
        i32::try_from(row.height).map_err(|_| corrupt("tinggi terlalu besar"))?,
        i32::try_from(row.bytes).map_err(|_| corrupt("ukuran terlalu besar"))?,
        uploaded_by.as_uuid(),
        row.created_at,
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Membaca satu baris gambar (terlampir atau `Staged_Image`).
///
/// # Errors
///
/// Kesalahan database atau baris yang rusak.
pub async fn find(conn: &mut PgConnection, id: ImageId) -> Result<Option<ImageRow>, CatalogError> {
    let Some(r) = sqlx::query!(
        "SELECT id, product_id, content_type, file_key, width, height, bytes, created_at
         FROM catalog_images WHERE id = $1",
        id.as_uuid()
    )
    .fetch_optional(&mut *conn)
    .await?
    else {
        return Ok(None);
    };
    Ok(Some(ImageRow {
        id: ImageId::from_uuid(r.id),
        product_id: r.product_id.map(ProductId::from_uuid),
        kind: ImageType::from_content_type(&r.content_type)
            .ok_or_else(|| corrupt("tipe gambar rusak"))?,
        file_key: r.file_key,
        width: u32::try_from(r.width).map_err(|_| corrupt("lebar gambar rusak"))?,
        height: u32::try_from(r.height).map_err(|_| corrupt("tinggi gambar rusak"))?,
        bytes: u32::try_from(r.bytes).map_err(|_| corrupt("ukuran gambar rusak"))?,
        created_at: r.created_at,
    }))
}

/// Menghapus `Staged_Image` yang dibuat sebelum `cutoff` dan mengembalikan kunci berkasnya.
/// Satu pernyataan, jadi idempoten dan aman dijalankan serentak.
///
/// # Errors
///
/// Kesalahan database.
pub async fn delete_stale_staged(
    conn: &mut PgConnection,
    cutoff: Timestamp,
) -> Result<Vec<String>, CatalogError> {
    Ok(sqlx::query_scalar!(
        "DELETE FROM catalog_images WHERE product_id IS NULL AND created_at < $1 RETURNING file_key",
        cutoff
    )
    .fetch_all(&mut *conn)
    .await?)
}

/// Dari `keys`, himpunan kunci yang masih dirujuk sebuah baris gambar.
///
/// # Errors
///
/// Kesalahan database.
pub async fn referenced_keys(
    conn: &mut PgConnection,
    keys: &[String],
) -> Result<HashSet<String>, CatalogError> {
    Ok(sqlx::query_scalar!(
        "SELECT file_key FROM catalog_images WHERE file_key = ANY($1)",
        keys
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect())
}

/// Kunci unik id (dipakai pengujian dan pembersihan).
#[must_use]
pub fn id_of(uuid: Uuid) -> ImageId {
    ImageId::from_uuid(uuid)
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
