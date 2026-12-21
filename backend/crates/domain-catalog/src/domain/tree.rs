//! Pohon dua tingkat, aturan hierarki, urutan, dan rencana perubahan (SPEC-010 Requirement 4 sampai 6, 9).
//!
//! Semua fungsi murni: menerima keadaan seluruh kategori (paling banyak 500) dan mengembalikan
//! [`Plan`] berisi baris yang harus ditulis serta event. Penulisan dan penguncian ada di
//! lapisan `application` dan `infrastructure`.

use std::collections::{BTreeMap, HashMap};

use serde::Serialize;
use shared_kernel::{CategoryId, Timestamp};

use super::category::{Category, CategoryPatch, MAX_CATEGORIES, NewCategory};
use super::events::CategoryEvent;
use super::slug::{slugify, unique_slug};

/// Alasan sebuah rencana ditolak.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TreeError {
    /// `parent_id` tidak menunjuk kategori yang ada.
    #[error("induk tidak ada")]
    ParentMissing,
    /// Induk sudah berinduk, diri sendiri, atau kategori yang punya anak dipindah ke bawah induk.
    #[error("induk tidak sah")]
    ParentInvalid,
    /// Jumlah kategori sudah 500.
    #[error("batas jumlah kategori tercapai")]
    LimitReached,
    /// Nama kembar di antara saudara (tanpa membedakan huruf besar-kecil).
    #[error("nama sudah dipakai saudara")]
    NameTaken,
    /// Slug sudah dipakai kategori lain.
    #[error("slug sudah dipakai")]
    SlugTaken,
    /// Daftar urutan bukan tepat himpunan anak induk itu.
    #[error("daftar urutan tidak cocok")]
    OrderMismatch,
    /// Kategori masih punya anak.
    #[error("kategori tidak kosong")]
    NotEmpty,
    /// Kategori tidak ada.
    #[error("kategori tidak ditemukan")]
    NotFound,
}

/// Hasil keputusan: baris yang harus ditulis (termasuk pemadatan urutan), penghapusan, dan event.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    /// Baris yang di-upsert, urut menurut id.
    pub upserts: Vec<Category>,
    /// Baris yang dihapus.
    pub delete: Option<CategoryId>,
    /// Event yang harus ditulis; `None` bila tidak ada perubahan.
    pub event: Option<CategoryEvent>,
}

impl Plan {
    /// Tidak ada yang perlu ditulis.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.upserts.is_empty() && self.delete.is_none() && self.event.is_none()
    }

    fn with(mut self, mut upserts: Vec<Category>) -> Self {
        upserts.sort_by_key(|c| c.id);
        self.upserts = upserts;
        self
    }
}

/// Kunci urutan tampil: `position`, lalu nama tanpa membedakan huruf, lalu id (Requirement 5.4).
fn order_key(category: &Category) -> (i32, String, CategoryId) {
    (category.position, category.name.to_lowercase(), category.id)
}

/// Seluruh kategori dengan indeks id.
#[derive(Debug, Clone, Default)]
pub struct CategoryTree {
    by_id: BTreeMap<CategoryId, Category>,
}

impl CategoryTree {
    /// Merakit pohon dari daftar datar (urutan masukan tidak berpengaruh).
    #[must_use]
    pub fn new(all: Vec<Category>) -> Self {
        Self {
            by_id: all.into_iter().map(|c| (c.id, c)).collect(),
        }
    }

    /// Jumlah kategori.
    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    /// Tidak ada kategori.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// Kategori menurut id.
    #[must_use]
    pub fn get(&self, id: CategoryId) -> Option<&Category> {
        self.by_id.get(&id)
    }

    /// Semua kategori, urut id.
    pub fn iter(&self) -> impl Iterator<Item = &Category> {
        self.by_id.values()
    }

    /// Saudara di bawah `parent` (`None` = kategori utama) dalam urutan tampil (Requirement 5.4).
    #[must_use]
    pub fn siblings(&self, parent: Option<CategoryId>) -> Vec<&Category> {
        let mut found: Vec<&Category> = self
            .by_id
            .values()
            .filter(|c| c.parent_id == parent)
            .collect();
        found.sort_by_key(|c| order_key(c));
        found
    }

    /// Apakah `id` punya anak.
    #[must_use]
    pub fn has_children(&self, id: CategoryId) -> bool {
        self.by_id.values().any(|c| c.parent_id == Some(id))
    }

    fn slug_taken(&self, slug: &str, except: Option<CategoryId>) -> bool {
        self.by_id
            .values()
            .any(|c| c.slug == slug && Some(c.id) != except)
    }

    fn name_taken(
        &self,
        parent: Option<CategoryId>,
        name: &str,
        except: Option<CategoryId>,
    ) -> bool {
        let wanted = name.to_lowercase();
        self.by_id.values().any(|c| {
            c.parent_id == parent && Some(c.id) != except && c.name.to_lowercase() == wanted
        })
    }

    /// Memadatkan `position` saudara di bawah `parent` menjadi 0..n−1 menurut urutan lama,
    /// tanpa `excluded`; hanya baris yang berubah dikembalikan.
    fn compacted(
        &self,
        parent: Option<CategoryId>,
        excluded: Option<CategoryId>,
        now: Timestamp,
    ) -> Vec<Category> {
        self.siblings(parent)
            .into_iter()
            .filter(|c| Some(c.id) != excluded)
            .zip(0_i32..)
            .filter(|(c, index)| c.position != *index)
            .map(|(c, index)| Category {
                position: index,
                updated_at: now,
                ..c.clone()
            })
            .collect()
    }
}

/// Memeriksa induk baru: harus ada, kategori utama, bukan diri sendiri, dan kategori yang
/// dipindahkan (`moving`) tidak boleh punya anak (menjaga kedalaman 2; Requirement 4).
///
/// # Errors
///
/// [`TreeError::ParentMissing`] atau [`TreeError::ParentInvalid`].
pub fn check_parent(
    tree: &CategoryTree,
    moving: Option<&Category>,
    parent_id: CategoryId,
) -> Result<(), TreeError> {
    if moving.is_some_and(|m| m.id == parent_id) {
        return Err(TreeError::ParentInvalid);
    }
    let parent = tree.get(parent_id).ok_or(TreeError::ParentMissing)?;
    if parent.parent_id.is_some() {
        return Err(TreeError::ParentInvalid);
    }
    if moving.is_some_and(|m| tree.has_children(m.id)) {
        return Err(TreeError::ParentInvalid);
    }
    Ok(())
}

/// Merencanakan pembuatan kategori. `input` harus sudah lewat [`NewCategory::validated`].
///
/// Urutan pemeriksaan: batas jumlah, induk, nama saudara, slug.
///
/// # Errors
///
/// [`TreeError::LimitReached`], [`TreeError::ParentMissing`], [`TreeError::ParentInvalid`],
/// [`TreeError::NameTaken`], atau [`TreeError::SlugTaken`].
pub fn plan_create(
    tree: &CategoryTree,
    input: NewCategory,
    id: CategoryId,
    now: Timestamp,
) -> Result<Plan, TreeError> {
    if tree.len() >= MAX_CATEGORIES {
        return Err(TreeError::LimitReached);
    }
    if let Some(parent) = input.parent_id {
        check_parent(tree, None, parent)?;
    }
    if tree.name_taken(input.parent_id, &input.name, None) {
        return Err(TreeError::NameTaken);
    }
    let slug = if let Some(explicit) = input.slug {
        if tree.slug_taken(&explicit, None) {
            return Err(TreeError::SlugTaken);
        }
        explicit
    } else {
        let taken = tree.iter().map(|c| c.slug.clone()).collect();
        unique_slug(&slugify(&input.name), &taken)
    };
    let position = i32::try_from(tree.siblings(input.parent_id).len()).unwrap_or(i32::MAX);
    let created = Category {
        id,
        parent_id: input.parent_id,
        name: input.name,
        slug,
        description: input.description,
        position,
        active: input.active,
        created_at: now,
        updated_at: now,
    };
    let event = CategoryEvent::created(&created);
    Ok(Plan {
        event: Some(event),
        ..Plan::default()
    }
    .with(vec![created]))
}

/// Merencanakan perubahan sebagian. `patch` harus sudah lewat [`CategoryPatch::validated`].
/// Bila nilai akhir identik dengan nilai awal, hasilnya [`Plan`] kosong tanpa event
/// (Requirement 10.5). Slug tidak berubah otomatis saat nama berubah (Requirement 3.5).
///
/// Urutan pemeriksaan: induk, nama saudara, slug.
///
/// # Errors
///
/// [`TreeError::NotFound`], [`TreeError::ParentMissing`], [`TreeError::ParentInvalid`],
/// [`TreeError::NameTaken`], atau [`TreeError::SlugTaken`].
pub fn plan_update(
    tree: &CategoryTree,
    id: CategoryId,
    patch: CategoryPatch,
    now: Timestamp,
) -> Result<Plan, TreeError> {
    let current = tree.get(id).ok_or(TreeError::NotFound)?;
    let mut next = current.clone();
    if let Some(name) = patch.name {
        next.name = name;
    }
    if let Some(slug) = patch.slug {
        next.slug = slug;
    }
    if let Some(description) = patch.description {
        next.description = description;
    }
    if let Some(active) = patch.active {
        next.active = active;
    }
    if let Some(parent) = patch.parent_id {
        next.parent_id = parent;
    }
    let moved = next.parent_id != current.parent_id;
    if let (true, Some(parent)) = (moved, next.parent_id) {
        check_parent(tree, Some(current), parent)?;
    }
    if tree.name_taken(next.parent_id, &next.name, Some(id)) {
        return Err(TreeError::NameTaken);
    }
    if next.slug != current.slug && tree.slug_taken(&next.slug, Some(id)) {
        return Err(TreeError::SlugTaken);
    }
    let Some(event) = CategoryEvent::updated(current, &next) else {
        return Ok(Plan::default());
    };
    next.updated_at = now;
    let mut upserts = Vec::new();
    if moved {
        next.position = i32::try_from(tree.siblings(next.parent_id).len()).unwrap_or(i32::MAX);
        upserts.extend(tree.compacted(current.parent_id, Some(id), now));
    }
    upserts.push(next);
    Ok(Plan {
        event: Some(event),
        ..Plan::default()
    }
    .with(upserts))
}

/// Merencanakan pengaturan ulang urutan saudara di bawah `parent`. `ids` harus tepat himpunan
/// anak induk itu, dalam urutan yang diinginkan. Urutan yang sama dengan sekarang menghasilkan
/// [`Plan`] kosong.
///
/// # Errors
///
/// [`TreeError::ParentMissing`] bila `parent` tidak ada; [`TreeError::OrderMismatch`] bila daftar
/// kurang, lebih, ganda, atau memuat id asing.
pub fn plan_reorder(
    tree: &CategoryTree,
    parent: Option<CategoryId>,
    ids: &[CategoryId],
    now: Timestamp,
) -> Result<Plan, TreeError> {
    if parent.is_some_and(|parent_id| tree.get(parent_id).is_none()) {
        return Err(TreeError::ParentMissing);
    }
    let current = tree.siblings(parent);
    let mut expected: Vec<CategoryId> = current.iter().map(|c| c.id).collect();
    let mut given = ids.to_vec();
    expected.sort_unstable();
    given.sort_unstable();
    if expected != given {
        return Err(TreeError::OrderMismatch);
    }
    let upserts: Vec<Category> = ids
        .iter()
        .zip(0_i32..)
        .filter_map(|(id, index)| {
            let category = tree.get(*id)?;
            (category.position != index).then(|| Category {
                position: index,
                updated_at: now,
                ..category.clone()
            })
        })
        .collect();
    let unchanged = current.iter().map(|c| c.id).eq(ids.iter().copied());
    if unchanged && upserts.is_empty() {
        return Ok(Plan::default());
    }
    Ok(Plan {
        event: Some(CategoryEvent::Reordered {
            parent_id: parent,
            order: ids.to_vec(),
        }),
        ..Plan::default()
    }
    .with(upserts))
}

/// Merencanakan penghapusan; saudara yang tersisa dipadatkan (Requirement 5.5). Penolakan karena
/// produk ditegakkan basis data lewat kunci asing (Requirement 7.3).
///
/// # Errors
///
/// [`TreeError::NotFound`] atau [`TreeError::NotEmpty`] bila masih punya anak.
pub fn plan_delete(tree: &CategoryTree, id: CategoryId, now: Timestamp) -> Result<Plan, TreeError> {
    let current = tree.get(id).ok_or(TreeError::NotFound)?;
    if tree.has_children(id) {
        return Err(TreeError::NotEmpty);
    }
    let upserts = tree.compacted(current.parent_id, Some(id), now);
    Ok(Plan {
        delete: Some(id),
        event: Some(CategoryEvent::deleted(current)),
        ..Plan::default()
    }
    .with(upserts))
}

/// Kategori untuk admin beserta jumlah anaknya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminCategory {
    /// Kategori.
    pub category: Category,
    /// Jumlah anak langsung.
    pub children_count: usize,
}

/// Tampilan admin atas satu kategori; `None` bila tidak ada.
#[must_use]
pub fn admin_view(tree: &CategoryTree, id: CategoryId) -> Option<AdminCategory> {
    let category = tree.get(id)?.clone();
    let children_count = tree.siblings(Some(id)).len();
    Some(AdminCategory {
        category,
        children_count,
    })
}

/// Daftar datar untuk admin: kategori utama terurut, masing-masing diikuti anaknya (Requirement 8.1).
#[must_use]
pub fn admin_list(tree: &CategoryTree) -> Vec<AdminCategory> {
    let mut out = Vec::new();
    for root in tree.siblings(None) {
        let children = tree.siblings(Some(root.id));
        out.push(AdminCategory {
            category: root.clone(),
            children_count: children.len(),
        });
        out.extend(children.into_iter().map(|child| AdminCategory {
            category: child.clone(),
            children_count: 0,
        }));
    }
    out
}

/// Satu kategori tanpa anak, bentuk yang dikirim ke toko (Requirement 9.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicNode {
    /// Id.
    pub id: CategoryId,
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Deskripsi.
    pub description: Option<String>,
}

/// Kategori utama aktif beserta subkategori aktifnya.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicCategory {
    /// Id.
    pub id: CategoryId,
    /// Nama.
    pub name: String,
    /// Slug.
    pub slug: String,
    /// Deskripsi.
    pub description: Option<String>,
    /// Subkategori aktif, terurut.
    pub children: Vec<PublicNode>,
}

/// Halaman satu kategori: kategori itu, leluhur (induk) untuk jejak navigasi, dan anak aktif.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublicCategoryDetail {
    /// Kategori yang diminta.
    pub category: PublicNode,
    /// Leluhur dari yang terjauh; paling banyak satu (induk).
    pub ancestors: Vec<PublicNode>,
    /// Anak aktif, terurut.
    pub children: Vec<PublicNode>,
}

fn node(category: &Category) -> PublicNode {
    PublicNode {
        id: category.id,
        name: category.name.clone(),
        slug: category.slug.clone(),
        description: category.description.clone(),
    }
}

/// Kategori tampil bila aktif dan induknya (bila ada) ada dan aktif (Requirement 6.1).
fn visible(by_id: &HashMap<CategoryId, &Category>, category: &Category) -> bool {
    category.active
        && category.parent_id.is_none_or(|p| {
            by_id
                .get(&p)
                .is_some_and(|parent| parent.active && parent.parent_id.is_none())
        })
}

fn children_of(all: &[Category], parent: CategoryId) -> Vec<&Category> {
    let mut found: Vec<&Category> = all.iter().filter(|c| c.parent_id == Some(parent)).collect();
    found.sort_by_key(|c| order_key(c));
    found
}

/// Pohon publik: kategori utama aktif terurut dengan subkategori aktifnya, tanpa turunan dari
/// induk tidak aktif (Requirement 9.1, 6.1). Keluaran tidak bergantung pada urutan masukan.
#[must_use]
pub fn public_tree(all: &[Category]) -> Vec<PublicCategory> {
    let by_id: HashMap<CategoryId, &Category> = all.iter().map(|c| (c.id, c)).collect();
    let mut roots: Vec<&Category> = all.iter().filter(|c| c.parent_id.is_none()).collect();
    roots.sort_by_key(|c| order_key(c));
    roots
        .into_iter()
        .filter(|root| visible(&by_id, root))
        .map(|root| PublicCategory {
            id: root.id,
            name: root.name.clone(),
            slug: root.slug.clone(),
            description: root.description.clone(),
            children: children_of(all, root.id)
                .into_iter()
                .filter(|child| visible(&by_id, child))
                .map(node)
                .collect(),
        })
        .collect()
}

/// Detail publik menurut slug; `None` bila tidak ada atau tidak tampil (Requirement 9.3).
#[must_use]
pub fn public_by_slug(all: &[Category], slug: &str) -> Option<PublicCategoryDetail> {
    let by_id: HashMap<CategoryId, &Category> = all.iter().map(|c| (c.id, c)).collect();
    let category = all.iter().find(|c| c.slug == slug)?;
    if !visible(&by_id, category) {
        return None;
    }
    let ancestors = category
        .parent_id
        .and_then(|p| by_id.get(&p))
        .map_or_else(Vec::new, |parent| vec![node(parent)]);
    let children = children_of(all, category.id)
        .into_iter()
        .filter(|child| visible(&by_id, child))
        .map(node)
        .collect();
    Some(PublicCategoryDetail {
        category: node(category),
        ancestors,
        children,
    })
}
