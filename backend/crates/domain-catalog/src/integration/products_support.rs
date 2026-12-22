//! Alat bantu uji produk dan gambar (SPEC-011).
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use std::sync::Arc;

use file_store::MemoryFileStore;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder, RgbImage};
use shared_kernel::{AdminUserId, CategoryId, ImageId, ManualClock, Rupiah};
use sqlx::PgPool;

use super::support::t0;
use crate::{Catalog, ImageRef, NewCategory, NewProduct, Options, Product, VariantInput};

pub(super) struct PEnv {
    pub catalog: Catalog,
    pub clock: ManualClock,
    pub files: Arc<MemoryFileStore>,
    pub pool: PgPool,
    pub actor: AdminUserId,
}

pub(super) fn penv(pool: PgPool) -> PEnv {
    let clock = ManualClock::at(t0());
    let files = Arc::new(MemoryFileStore::new(Arc::new(clock.clone())));
    PEnv {
        catalog: Catalog::new(
            pool.clone(),
            Arc::new(clock.clone()),
            files.clone(),
            Arc::new(crate::NoopVariantLifecycle),
        ),
        clock,
        files,
        pool,
        actor: AdminUserId::new(),
    }
}

/// PNG sah berukuran kecil.
pub(super) fn png(width: u32, height: u32) -> Vec<u8> {
    let image = RgbImage::from_fn(width, height, |x, y| {
        image::Rgb([(x % 251) as u8, (y % 241) as u8, 9])
    });
    let mut out = Vec::new();
    PngEncoder::new(&mut out)
        .write_image(image.as_raw(), width, height, ExtendedColorType::Rgb8)
        .unwrap();
    out
}

pub(super) fn variant(price: i64) -> VariantInput {
    VariantInput {
        id: None,
        sku: None,
        options: Options::default(),
        price: Rupiah::new(price).unwrap(),
        weight_gram: 100,
        active: true,
    }
}

pub(super) fn product_input(name: &str, category: CategoryId) -> NewProduct {
    NewProduct {
        name: name.to_owned(),
        category_id: category,
        slug: None,
        description: None,
        active: true,
        variants: vec![variant(10_000)],
        images: Vec::new(),
    }
}

impl PEnv {
    pub async fn category(&self, name: &str) -> CategoryId {
        self.catalog
            .categories
            .create(
                self.actor,
                NewCategory {
                    name: name.to_owned(),
                    slug: None,
                    description: None,
                    parent_id: None,
                    active: true,
                },
            )
            .await
            .unwrap()
            .category
            .id
    }

    pub async fn product(&self, name: &str, category: CategoryId) -> Product {
        self.catalog
            .products
            .create(self.actor, product_input(name, category))
            .await
            .unwrap()
    }

    pub async fn upload(&self) -> ImageId {
        self.catalog
            .images
            .upload(self.actor, png(40, 30).into())
            .await
            .unwrap()
            .id
    }

    pub async fn events(&self) -> Vec<(String, serde_json::Value)> {
        sqlx::query!("SELECT event_type, payload FROM outbox_events ORDER BY id")
            .fetch_all(&self.pool)
            .await
            .unwrap()
            .into_iter()
            .map(|r| (r.event_type, r.payload))
            .collect()
    }
}

pub(super) fn image_ref(id: ImageId) -> ImageRef {
    ImageRef { id, alt: None }
}

/// `FileStore` yang membungkus penyimpanan memori dan dapat dibuat gagal membaca atau menghapus.
pub(super) struct FlakyStore {
    pub inner: Arc<MemoryFileStore>,
    pub fail_get: bool,
    pub fail_delete: bool,
}

fn io_failure() -> file_store::FileStoreError {
    file_store::FileStoreError::Io(std::io::Error::other("gagal sengaja"))
}

#[async_trait::async_trait]
impl file_store::FileStore for FlakyStore {
    async fn put(
        &self,
        key: &file_store::FileKey,
        bytes: bytes::Bytes,
    ) -> Result<(), file_store::FileStoreError> {
        self.inner.put(key, bytes).await
    }

    async fn get(
        &self,
        key: &file_store::FileKey,
    ) -> Result<bytes::Bytes, file_store::FileStoreError> {
        if self.fail_get {
            return Err(io_failure());
        }
        self.inner.get(key).await
    }

    async fn delete(&self, key: &file_store::FileKey) -> Result<(), file_store::FileStoreError> {
        if self.fail_delete {
            return Err(io_failure());
        }
        self.inner.delete(key).await
    }

    async fn list(
        &self,
        prefix: &str,
    ) -> Result<Vec<file_store::FileMeta>, file_store::FileStoreError> {
        self.inner.list(prefix).await
    }

    async fn check_writable(&self) -> Result<(), file_store::FileStoreError> {
        self.inner.check_writable().await
    }
}
