//! Use case kategori: setiap penulisan satu transaksi dengan kunci penasihat, keputusan murni,
//! penulisan, dan event outbox (SPEC-010 Requirement 7, 10, 11).

use std::sync::Arc;

use shared_kernel::{AdminUserId, CategoryId, Clock, Timestamp};
use sqlx::PgPool;

use crate::domain::category::{CategoryPatch, NewCategory};
use crate::domain::slug::validate_slug;
use crate::domain::tree::{
    AdminCategory, CategoryTree, Plan, PublicCategory, PublicCategoryDetail, TreeError, admin_list,
    admin_view, plan_create, plan_delete, plan_reorder, plan_update, public_by_slug, public_tree,
};
use crate::error::CatalogError;
use crate::infrastructure::category_repo as repo;

/// Use case kategori.
#[derive(Clone)]
pub struct Categories {
    pool: PgPool,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for Categories {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Categories(..)")
    }
}

impl Categories {
    /// Merakit dari pool dan jam.
    #[must_use]
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>) -> Self {
        Self { pool, clock }
    }

    /// Satu transaksi tulis: kunci, muat semua baris, putuskan secara murni, tulis, event, commit.
    /// Mengembalikan keadaan pohon setelah perubahan. Kegagalan apa pun membatalkan semuanya.
    async fn mutate<F>(&self, actor: AdminUserId, decide: F) -> Result<CategoryTree, CatalogError>
    where
        F: FnOnce(&CategoryTree, Timestamp) -> Result<Plan, TreeError>,
    {
        let now = self.clock.now();
        let mut tx = self.pool.begin().await?;
        repo::lock(&mut tx).await?;
        let tree = CategoryTree::new(repo::load_all(&mut tx).await?);
        let plan = decide(&tree, now)?;
        if plan.is_empty() {
            tx.commit().await?;
            return Ok(tree);
        }
        repo::apply(&mut tx, &plan).await?;
        if let Some(event) = &plan.event {
            let new = event.to_new_event(self.clock.as_ref(), actor)?;
            outbox::write_event(&mut tx, new).await?;
        }
        let after = CategoryTree::new(repo::load_all(&mut tx).await?);
        tx.commit().await?;
        Ok(after)
    }

    async fn load_tree(&self) -> Result<CategoryTree, CatalogError> {
        let mut conn = self.pool.acquire().await?;
        Ok(CategoryTree::new(repo::load_all(&mut conn).await?))
    }

    /// Semua kategori sebagai daftar datar terurut: kategori utama, masing-masing diikuti anaknya.
    ///
    /// # Errors
    ///
    /// Kesalahan database.
    pub async fn list(&self) -> Result<Vec<AdminCategory>, CatalogError> {
        Ok(admin_list(&self.load_tree().await?))
    }

    /// Satu kategori.
    ///
    /// # Errors
    ///
    /// [`CatalogError::NotFound`] bila tidak ada; kesalahan database.
    pub async fn get(&self, id: CategoryId) -> Result<AdminCategory, CatalogError> {
        admin_view(&self.load_tree().await?, id).ok_or(CatalogError::NotFound)
    }

    /// Membuat kategori (Requirement 2 sampai 5, 10).
    ///
    /// # Errors
    ///
    /// [`CatalogError::Invalid`] untuk kolom tidak sah atau induk tidak ada;
    /// [`CatalogError::ParentInvalid`], [`CatalogError::NameTaken`], [`CatalogError::SlugTaken`],
    /// [`CatalogError::LimitReached`]; kesalahan database atau event.
    pub async fn create(
        &self,
        actor: AdminUserId,
        input: NewCategory,
    ) -> Result<AdminCategory, CatalogError> {
        let input = input.validated()?;
        let id = CategoryId::new();
        let tree = self
            .mutate(actor, |tree, now| plan_create(tree, input, id, now))
            .await?;
        admin_view(&tree, id).ok_or(CatalogError::NotFound)
    }

    /// Mengubah sebagian kolom; tanpa perubahan nilai tidak menulis apa pun dan tanpa event
    /// (Requirement 10.5).
    ///
    /// # Errors
    ///
    /// [`CatalogError::NotFound`], dan sama dengan [`Categories::create`] untuk aturan lain.
    pub async fn update(
        &self,
        actor: AdminUserId,
        id: CategoryId,
        patch: CategoryPatch,
    ) -> Result<AdminCategory, CatalogError> {
        let patch = patch.validated()?;
        let tree = self
            .mutate(actor, |tree, now| plan_update(tree, id, patch, now))
            .await?;
        admin_view(&tree, id).ok_or(CatalogError::NotFound)
    }

    /// Mengatur ulang urutan saudara di bawah `parent` dan mengembalikan urutan barunya.
    ///
    /// # Errors
    ///
    /// [`CatalogError::Invalid`] (kolom `parent_id` atau `ids`) bila induk tidak ada atau daftar
    /// tidak tepat himpunan anak; kesalahan database atau event.
    pub async fn reorder(
        &self,
        actor: AdminUserId,
        parent: Option<CategoryId>,
        ids: Vec<CategoryId>,
    ) -> Result<Vec<AdminCategory>, CatalogError> {
        let tree = self
            .mutate(actor, |tree, now| plan_reorder(tree, parent, &ids, now))
            .await?;
        Ok(tree
            .siblings(parent)
            .into_iter()
            .filter_map(|c| admin_view(&tree, c.id))
            .collect())
    }

    /// Menghapus kategori secara permanen bila tidak punya anak atau produk (Requirement 7).
    ///
    /// # Errors
    ///
    /// [`CatalogError::NotFound`], [`CatalogError::NotEmpty`]; kesalahan database atau event.
    pub async fn delete(&self, actor: AdminUserId, id: CategoryId) -> Result<(), CatalogError> {
        self.mutate(actor, |tree, now| plan_delete(tree, id, now))
            .await
            .map(|_| ())
    }

    /// Pohon publik kategori aktif (Requirement 9.1).
    ///
    /// # Errors
    ///
    /// Kesalahan database.
    pub async fn public_tree(&self) -> Result<Vec<PublicCategory>, CatalogError> {
        let mut conn = self.pool.acquire().await?;
        Ok(public_tree(&repo::load_active(&mut conn).await?))
    }

    /// Detail publik menurut slug. Slug tidak sah, tidak ada, atau tidak tampil semuanya
    /// [`CatalogError::NotFound`] (Requirement 9.3, 9.4).
    ///
    /// # Errors
    ///
    /// [`CatalogError::NotFound`]; kesalahan database.
    pub async fn public_by_slug(&self, slug: &str) -> Result<PublicCategoryDetail, CatalogError> {
        if validate_slug(slug).is_err() {
            return Err(CatalogError::NotFound);
        }
        let mut conn = self.pool.acquire().await?;
        public_by_slug(&repo::load_active(&mut conn).await?, slug).ok_or(CatalogError::NotFound)
    }
}
