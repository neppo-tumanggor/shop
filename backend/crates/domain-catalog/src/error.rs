//! Error konteks Katalog dengan kode stabil dan jenis HTTP (SPEC-010 Error Handling).
//!
//! Pesan `Display` tidak memuat nama kategori atau data masukan lain (Requirement 1.3).

use shared_kernel::{DomainError, ErrorKind, FieldError, ValidationError, VariantId};

use crate::application::VariantLifecycleError;
use crate::domain::image::ImageError;
use crate::domain::product::{PathError, ProductError};
use crate::domain::tree::TreeError;

/// Semua kegagalan use case katalog.
#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    /// Masukan tidak sah (kesalahan per kolom).
    #[error("masukan tidak sah")]
    Invalid(ValidationError),
    /// Nama kembar di antara saudara.
    #[error("nama kategori sudah dipakai")]
    NameTaken,
    /// Slug sudah dipakai.
    #[error("slug kategori sudah dipakai")]
    SlugTaken,
    /// Induk tidak sah.
    #[error("induk kategori tidak sah")]
    ParentInvalid,
    /// Masih punya subkategori atau produk.
    #[error("kategori tidak kosong")]
    NotEmpty,
    /// Jumlah kategori mencapai batas.
    #[error("batas jumlah kategori tercapai")]
    LimitReached,
    /// Kategori tidak ada atau tidak tampil.
    #[error("kategori tidak ditemukan")]
    NotFound,
    /// Kolom produk tidak sah (jalur kolom lengkap, mis. `variants[2].price`).
    #[error("masukan produk tidak sah")]
    ProductInvalid(Vec<PathError>),
    /// Slug produk sudah dipakai.
    #[error("slug produk sudah dipakai")]
    ProductSlugTaken,
    /// SKU sudah dipakai varian produk lain; berisi SKU yang bentrok.
    #[error("SKU sudah dipakai")]
    SkuTaken(Vec<String>),
    /// Varian tidak boleh dihapus karena masih dipakai (reservasi aktif); berisi id varian.
    #[error("varian masih dipakai")]
    VariantInUse(Vec<VariantId>),
    /// Berkas bukan gambar yang sah atau melebihi batas dimensi.
    #[error("gambar tidak sah")]
    ImageInvalid(ImageError),
    /// Berkas gambar melebihi 5 MB.
    #[error("gambar terlalu besar")]
    ImageTooLarge,
    /// Antrean pemrosesan gambar penuh.
    #[error("pemrosesan gambar sedang penuh")]
    ImageBusy,
    /// Kesalahan penyimpanan berkas; detail hanya untuk log.
    #[error("kesalahan penyimpanan berkas")]
    Files(#[source] file_store::FileStoreError),
    /// Pekerjaan latar pemrosesan gambar gagal; detail hanya untuk log.
    #[error("kesalahan pemrosesan gambar")]
    Task(#[source] tokio::task::JoinError),
    /// Kegagalan hook siklus hidup varian; detail hanya untuk log.
    #[error("kesalahan hook varian")]
    Lifecycle(#[source] Box<dyn std::error::Error + Send + Sync>),
    /// Kesalahan database; detail hanya untuk log.
    #[error("kesalahan database")]
    Db(#[source] sqlx::Error),
    /// Kesalahan penulisan event outbox.
    #[error("kesalahan penulisan event")]
    Outbox(#[source] outbox::OutboxError),
}

impl From<sqlx::Error> for CatalogError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(error)
    }
}

impl From<VariantLifecycleError> for CatalogError {
    fn from(error: VariantLifecycleError) -> Self {
        match error {
            VariantLifecycleError::InUse(ids) => Self::VariantInUse(ids),
            VariantLifecycleError::Database(source) => Self::Lifecycle(source),
        }
    }
}

impl From<file_store::FileStoreError> for CatalogError {
    fn from(error: file_store::FileStoreError) -> Self {
        Self::Files(error)
    }
}

impl From<ProductError> for CatalogError {
    fn from(error: ProductError) -> Self {
        match error {
            ProductError::Invalid(paths) => Self::ProductInvalid(paths),
            ProductError::SlugTaken => Self::ProductSlugTaken,
            ProductError::SkuTaken(skus) => Self::SkuTaken(skus),
            ProductError::NotFound => Self::NotFound,
        }
    }
}

impl From<outbox::OutboxError> for CatalogError {
    fn from(error: outbox::OutboxError) -> Self {
        Self::Outbox(error)
    }
}

impl From<ValidationError> for CatalogError {
    fn from(error: ValidationError) -> Self {
        Self::Invalid(error)
    }
}

fn field(field: &'static str, code: &'static str) -> ValidationError {
    ValidationError::new("VALIDATION_FAILED", vec![FieldError { field, code }])
}

impl From<TreeError> for CatalogError {
    fn from(error: TreeError) -> Self {
        match error {
            TreeError::ParentMissing => Self::Invalid(field("parent_id", "NOT_FOUND")),
            TreeError::OrderMismatch => Self::Invalid(field("ids", "ORDER_MISMATCH")),
            TreeError::ParentInvalid => Self::ParentInvalid,
            TreeError::LimitReached => Self::LimitReached,
            TreeError::NameTaken => Self::NameTaken,
            TreeError::SlugTaken => Self::SlugTaken,
            TreeError::NotEmpty => Self::NotEmpty,
            TreeError::NotFound => Self::NotFound,
        }
    }
}

impl CatalogError {
    /// Kesalahan kolom dengan jalur lengkap untuk error validasi (kategori maupun produk).
    #[must_use]
    pub fn path_errors(&self) -> Vec<PathError> {
        match self {
            Self::Invalid(validation) => validation
                .fields
                .iter()
                .map(|f| PathError::from(*f))
                .collect(),
            Self::ProductInvalid(paths) => paths.clone(),
            _ => Vec::new(),
        }
    }

    /// Kesalahan kolom untuk error validasi; kosong untuk lainnya.
    #[must_use]
    pub fn field_errors(&self) -> Vec<FieldError> {
        match self {
            Self::Invalid(validation) => validation.fields.clone(),
            _ => Vec::new(),
        }
    }
}

impl DomainError for CatalogError {
    fn code(&self) -> &'static str {
        match self {
            Self::Invalid(validation) => validation.code,
            Self::ProductInvalid(_) => "VALIDATION_FAILED",
            Self::ProductSlugTaken => "PRODUCT_SLUG_TAKEN",
            Self::SkuTaken(_) => "SKU_TAKEN",
            Self::VariantInUse(_) => "VARIANT_IN_USE",
            Self::ImageInvalid(_) => "IMAGE_INVALID",
            Self::ImageTooLarge => "PAYLOAD_TOO_LARGE",
            Self::ImageBusy => "SERVICE_OVERLOADED",
            Self::NameTaken => "CATEGORY_NAME_TAKEN",
            Self::SlugTaken => "CATEGORY_SLUG_TAKEN",
            Self::ParentInvalid => "CATEGORY_PARENT_INVALID",
            Self::NotEmpty => "CATEGORY_NOT_EMPTY",
            Self::LimitReached => "CATEGORY_LIMIT_REACHED",
            Self::NotFound => "NOT_FOUND",
            Self::Db(_) | Self::Outbox(_) | Self::Files(_) | Self::Task(_) | Self::Lifecycle(_) => {
                "INTERNAL_ERROR"
            }
        }
    }

    fn kind(&self) -> ErrorKind {
        match self {
            Self::Invalid(_) | Self::ProductInvalid(_) | Self::ImageInvalid(_) => {
                ErrorKind::Validation
            }
            Self::NameTaken
            | Self::ProductSlugTaken
            | Self::SkuTaken(_)
            | Self::VariantInUse(_)
            | Self::SlugTaken
            | Self::ParentInvalid
            | Self::NotEmpty
            | Self::LimitReached => ErrorKind::Conflict,
            Self::NotFound => ErrorKind::NotFound,
            // 413 dan 503 dipetakan khusus di `app-api`; jenisnya di sini hanya cadangan.
            Self::ImageTooLarge
            | Self::ImageBusy
            | Self::Db(_)
            | Self::Outbox(_)
            | Self::Files(_)
            | Self::Task(_)
            | Self::Lifecycle(_) => ErrorKind::Internal,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;

    #[test]
    fn codes_and_kinds_match_the_design_table() {
        let table: Vec<(CatalogError, &str, ErrorKind)> = vec![
            (
                CatalogError::NameTaken,
                "CATEGORY_NAME_TAKEN",
                ErrorKind::Conflict,
            ),
            (
                CatalogError::SlugTaken,
                "CATEGORY_SLUG_TAKEN",
                ErrorKind::Conflict,
            ),
            (
                CatalogError::ParentInvalid,
                "CATEGORY_PARENT_INVALID",
                ErrorKind::Conflict,
            ),
            (
                CatalogError::NotEmpty,
                "CATEGORY_NOT_EMPTY",
                ErrorKind::Conflict,
            ),
            (
                CatalogError::LimitReached,
                "CATEGORY_LIMIT_REACHED",
                ErrorKind::Conflict,
            ),
            (CatalogError::NotFound, "NOT_FOUND", ErrorKind::NotFound),
            (
                CatalogError::Db(sqlx::Error::PoolClosed),
                "INTERNAL_ERROR",
                ErrorKind::Internal,
            ),
            (
                CatalogError::Outbox(outbox::OutboxError::EventTypeInvalid),
                "INTERNAL_ERROR",
                ErrorKind::Internal,
            ),
        ];
        for (error, code, kind) in table {
            assert_eq!((error.code(), error.kind()), (code, kind), "{error}");
        }
    }

    #[test]
    fn tree_errors_map_to_field_errors_or_conflicts() {
        let missing = CatalogError::from(TreeError::ParentMissing);
        assert_eq!(
            (missing.code(), missing.kind()),
            ("VALIDATION_FAILED", ErrorKind::Validation)
        );
        assert_eq!(missing.field_errors()[0].field, "parent_id");
        let order = CatalogError::from(TreeError::OrderMismatch);
        assert_eq!(order.field_errors()[0].field, "ids");
        for (tree, code) in [
            (TreeError::ParentInvalid, "CATEGORY_PARENT_INVALID"),
            (TreeError::LimitReached, "CATEGORY_LIMIT_REACHED"),
            (TreeError::NameTaken, "CATEGORY_NAME_TAKEN"),
            (TreeError::SlugTaken, "CATEGORY_SLUG_TAKEN"),
            (TreeError::NotEmpty, "CATEGORY_NOT_EMPTY"),
            (TreeError::NotFound, "NOT_FOUND"),
        ] {
            assert_eq!(CatalogError::from(tree).code(), code);
        }
        assert_eq!(CatalogError::NotFound.field_errors().len(), 0);
        assert_eq!(
            CatalogError::from(sqlx::Error::PoolClosed).to_string(),
            "kesalahan database"
        );
    }
}
