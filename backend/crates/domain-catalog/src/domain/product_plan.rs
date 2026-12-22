//! Rencana agregat produk: membuat, mengubah, dan menghapus sebagai fungsi murni (SPEC-011 R9, R10).
//!
//! Fungsi menerima keadaan lama ([`ProductState`]) dan masukan baru, lalu mengembalikan
//! [`ProductPlan`] berisi baris yang harus ditulis serta event. Lapisan `application` yang
//! mengunci, memuat keadaan, menulis, dan menulis event.

use std::collections::{HashMap, HashSet};

use shared_kernel::{CategoryId, ImageId, ProductId, Timestamp, VariantId};

use super::image::{ProductImage, StagedImage, plan_images};
use super::product::{
    NewProduct, PathError, Product, ProductError, ProductPatch, description_value, into_paths,
    normalize_product_name,
};
use super::product_events::ProductEvent;
use super::product_slug::product_slug;
use super::slug::validate_slug;
use super::variant::{Variant, VariantInput, generate_sku, price_range, validate_variants};

/// Keadaan yang dibutuhkan keputusan, dimuat repositori di bawah kunci penasihat.
#[derive(Debug, Clone, Default)]
pub struct ProductState {
    /// Produk lama (dengan varian dan gambarnya); `None` untuk pembuatan.
    pub product: Option<Product>,
    /// Slug produk yang sudah ada di basis data yang relevan (termasuk milik produk ini).
    pub taken_slugs: HashSet<String>,
    /// SKU yang sudah ada yang relevan (SKU eksplisit dan awalan SKU otomatis) beserta pemiliknya.
    pub taken_skus: HashMap<String, VariantId>,
    /// Kategori tujuan (masukan) ada.
    pub category_exists: bool,
    /// `Staged_Image` yang disebut masukan.
    pub staged: HashMap<ImageId, StagedImage>,
    /// Id gambar masukan yang terlampir ke produk lain.
    pub attached_elsewhere: HashSet<ImageId>,
}

/// Jenis penulisan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanKind {
    /// Produk baru.
    Create,
    /// Produk berubah (atau tidak berubah: lihat [`ProductPlan::is_empty`]).
    Update,
    /// Produk dihapus.
    Delete,
}

/// Hasil keputusan.
#[derive(Debug, Clone, PartialEq)]
pub struct ProductPlan {
    /// Jenis penulisan.
    pub kind: PlanKind,
    /// Keadaan akhir produk (untuk `Delete`, keadaan sebelum dihapus).
    pub product: Product,
    /// Varian yang baru atau berubah.
    pub variants_upsert: Vec<Variant>,
    /// Varian yang baru dibuat (untuk titik panggil `init_stock`).
    pub variants_created: Vec<VariantId>,
    /// Varian yang dihapus.
    pub variants_delete: Vec<VariantId>,
    /// Daftar gambar akhir bila gambar berubah; kosong bila tidak berubah.
    pub images_attach: Vec<ProductImage>,
    /// Gambar yang dilepas (barisnya dihapus).
    pub images_detach: Vec<ImageId>,
    /// Daftar gambar berubah (termasuk dikosongkan).
    pub images_changed: bool,
    /// Event yang harus ditulis; `None` bila tidak ada perubahan.
    pub event: Option<ProductEvent>,
}

impl ProductPlan {
    /// Tidak ada yang perlu ditulis (Requirement 9.9).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.event.is_none()
    }

    fn unchanged(product: Product) -> Self {
        Self {
            kind: PlanKind::Update,
            product,
            variants_upsert: Vec::new(),
            variants_created: Vec::new(),
            variants_delete: Vec::new(),
            images_attach: Vec::new(),
            images_detach: Vec::new(),
            images_changed: false,
            event: None,
        }
    }
}

fn slug_errors(slug: &str) -> Vec<PathError> {
    validate_slug(slug).err().map_or_else(Vec::new, into_paths)
}

/// Mengubah varian masukan menjadi varian akhir; menentukan SKU dan memeriksa bentrok SKU.
fn resolve_variants(
    existing: &[Variant],
    inputs: &[VariantInput],
    slug: &str,
    taken_skus: &HashMap<String, VariantId>,
    new_id: &mut impl FnMut() -> VariantId,
    now: Timestamp,
) -> Result<Vec<Variant>, ProductError> {
    let by_id: HashMap<VariantId, &Variant> = existing.iter().map(|v| (v.id, v)).collect();
    let foreign: Vec<PathError> = inputs
        .iter()
        .enumerate()
        .filter(|(_, input)| input.id.is_some_and(|id| !by_id.contains_key(&id)))
        .map(|(index, _)| PathError::new(format!("variants[{index}].id"), "NOT_FOUND"))
        .collect();
    if !foreign.is_empty() {
        return Err(ProductError::Invalid(foreign));
    }

    // SKU yang sudah pasti: eksplisit, atau dipertahankan dari varian lama.
    let fixed: Vec<Option<String>> = inputs
        .iter()
        .map(
            |input| match (input.id.and_then(|id| by_id.get(&id)), &input.sku) {
                (_, Some(sku)) => Some(sku.clone()),
                (Some(old), None) => Some(old.sku.clone()),
                (None, None) => None,
            },
        )
        .collect();
    // SKU yang dipertahankan dari varian lama dapat bentrok dengan SKU eksplisit varian lain
    // dalam permintaan yang sama; validasi masukan hanya melihat SKU eksplisit.
    let mut seen: HashSet<&str> = HashSet::new();
    let repeated: Vec<PathError> = fixed
        .iter()
        .enumerate()
        .filter_map(|(index, sku)| sku.as_deref().map(|sku| (index, sku)))
        .filter(|(_, sku)| !seen.insert(sku))
        .map(|(index, _)| PathError::new(format!("variants[{index}].sku"), "DUPLICATE"))
        .collect();
    if !repeated.is_empty() {
        return Err(ProductError::Invalid(repeated));
    }
    let mut conflicts: Vec<String> = fixed
        .iter()
        .flatten()
        .filter(|sku| {
            taken_skus
                .get(*sku)
                .is_some_and(|owner| !by_id.contains_key(owner))
        })
        .cloned()
        .collect();
    if !conflicts.is_empty() {
        conflicts.sort();
        conflicts.dedup();
        return Err(ProductError::SkuTaken(conflicts));
    }

    // SKU otomatis untuk varian baru tanpa SKU, deterministik menurut urutan masukan.
    let mut taken: HashSet<String> = taken_skus.keys().cloned().collect();
    taken.extend(fixed.iter().flatten().cloned());
    let mut variants = Vec::with_capacity(inputs.len());
    for (index, (input, sku)) in inputs.iter().zip(fixed).enumerate() {
        let sku = sku.unwrap_or_else(|| {
            let generated = generate_sku(slug, &taken);
            taken.insert(generated.clone());
            generated
        });
        let position = i32::try_from(index).unwrap_or(i32::MAX);
        let old = input.id.and_then(|id| by_id.get(&id)).copied();
        let mut variant = Variant {
            id: old.map_or_else(&mut *new_id, |v| v.id),
            sku,
            label: input.options.label(),
            options: input.options.clone(),
            price: input.price,
            weight_gram: input.weight_gram,
            active: input.active,
            position,
            created_at: old.map_or(now, |v| v.created_at),
            updated_at: old.map_or(now, |v| v.updated_at),
        };
        if old.is_some_and(|v| !variant.same_content(v)) {
            variant.updated_at = now;
        }
        variants.push(variant);
    }
    Ok(variants)
}

/// Membuat produk baru beserta varian dan gambarnya dalam satu rencana (Requirement 2, 3, 4, 7, 9.1).
///
/// # Errors
///
/// [`ProductError::Invalid`] (semua kesalahan kolom dikumpulkan), [`ProductError::SlugTaken`],
/// [`ProductError::SkuTaken`].
pub fn plan_create_product(
    state: &ProductState,
    input: NewProduct,
    id: ProductId,
    mut new_id: impl FnMut() -> VariantId,
    now: Timestamp,
) -> Result<ProductPlan, ProductError> {
    let mut errors = Vec::new();
    let name = normalize_product_name(&input.name)
        .map_err(|e| errors.extend(into_paths(e)))
        .ok();
    let description = match input
        .description
        .as_deref()
        .map(description_value)
        .transpose()
    {
        Ok(value) => value.flatten(),
        Err(e) => {
            errors.extend(into_paths(e));
            None
        }
    };
    if !state.category_exists {
        errors.push(PathError::new("category_id", "NOT_FOUND"));
    }
    if let Some(slug) = &input.slug {
        errors.extend(slug_errors(slug));
    }
    let variants_in = validate_variants(&input.variants)
        .map_err(|e| errors.extend(e))
        .ok();
    let images = plan_images(&input.images, &[], &state.staged, &state.attached_elsewhere)
        .map_err(|e| errors.extend(e))
        .ok();
    if let (Some(name), Some(variants_in), Some(images), true) =
        (name, variants_in, images, errors.is_empty())
    {
        let slug = match input.slug {
            Some(slug) if state.taken_slugs.contains(&slug) => return Err(ProductError::SlugTaken),
            Some(slug) => slug,
            None => product_slug(&name, &state.taken_slugs),
        };
        let variants = resolve_variants(
            &[],
            &variants_in,
            &slug,
            &state.taken_skus,
            &mut new_id,
            now,
        )?;
        let (price_min, price_max) = price_range(&variants);
        let product = Product {
            id,
            category_id: input.category_id,
            name,
            slug,
            description,
            active: input.active,
            price_min,
            price_max,
            variants,
            images,
            created_at: now,
            updated_at: now,
        };
        let event = ProductEvent::created(&product);
        return Ok(ProductPlan {
            kind: PlanKind::Create,
            variants_upsert: product.variants.clone(),
            variants_created: product.variants.iter().map(|v| v.id).collect(),
            variants_delete: Vec::new(),
            images_attach: product.images.clone(),
            images_detach: Vec::new(),
            images_changed: !product.images.is_empty(),
            event: Some(event),
            product,
        });
    }
    Err(ProductError::Invalid(errors))
}

/// Mengubah produk: kolom yang disertakan saja; `variants` dan `images` bila disertakan adalah
/// daftar lengkap (Requirement 9.2 sampai 9.5, 9.9).
///
/// # Errors
///
/// [`ProductError::NotFound`] bila `state.product` kosong; selain itu sama dengan
/// [`plan_create_product`].
pub fn plan_update_product(
    state: &ProductState,
    patch: ProductPatch,
    mut new_id: impl FnMut() -> VariantId,
    now: Timestamp,
) -> Result<ProductPlan, ProductError> {
    let old = state.product.as_ref().ok_or(ProductError::NotFound)?;
    let mut errors = Vec::new();
    let name = match &patch.name {
        Some(raw) => normalize_product_name(raw)
            .map_err(|e| errors.extend(into_paths(e)))
            .ok(),
        None => Some(old.name.clone()),
    };
    let description = match &patch.description {
        None => old.description.clone(),
        Some(None) => None,
        Some(Some(raw)) => match description_value(raw) {
            Ok(value) => value,
            Err(e) => {
                errors.extend(into_paths(e));
                None
            }
        },
    };
    let category_id: CategoryId = patch.category_id.unwrap_or(old.category_id);
    if patch.category_id.is_some_and(|c| c != old.category_id) && !state.category_exists {
        errors.push(PathError::new("category_id", "NOT_FOUND"));
    }
    if let Some(slug) = &patch.slug {
        errors.extend(slug_errors(slug));
    }
    let variants_in = match &patch.variants {
        Some(list) => validate_variants(list)
            .map_err(|e| errors.extend(e))
            .ok()
            .map(Some),
        None => Some(None),
    };
    let images = match &patch.images {
        Some(list) => plan_images(list, &old.images, &state.staged, &state.attached_elsewhere)
            .map_err(|e| errors.extend(e))
            .ok(),
        None => Some(old.images.clone()),
    };
    let (Some(name), Some(variants_in), Some(images), true) =
        (name, variants_in, images, errors.is_empty())
    else {
        return Err(ProductError::Invalid(errors));
    };

    let slug = match patch.slug {
        Some(slug) if slug != old.slug && state.taken_slugs.contains(&slug) => {
            return Err(ProductError::SlugTaken);
        }
        Some(slug) => slug,
        None => old.slug.clone(),
    };
    let variants = match variants_in {
        Some(list) => resolve_variants(
            &old.variants,
            &list,
            &slug,
            &state.taken_skus,
            &mut new_id,
            now,
        )?,
        None => old.variants.clone(),
    };
    let (price_min, price_max) = price_range(&variants);
    let mut product = Product {
        id: old.id,
        category_id,
        name,
        slug,
        description,
        active: patch.active.unwrap_or(old.active),
        price_min,
        price_max,
        variants,
        images,
        created_at: old.created_at,
        updated_at: old.updated_at,
    };
    let Some(event) = ProductEvent::updated(old, &product) else {
        return Ok(ProductPlan::unchanged(old.clone()));
    };
    product.updated_at = now;
    Ok(update_plan(old, product, event))
}

/// Menyusun rencana tulis dari selisih antara produk lama dan akhir.
fn update_plan(old: &Product, product: Product, event: ProductEvent) -> ProductPlan {
    let old_variants: HashMap<VariantId, &Variant> =
        old.variants.iter().map(|v| (v.id, v)).collect();
    let variants_upsert: Vec<Variant> = product
        .variants
        .iter()
        .filter(|v| old_variants.get(&v.id).is_none_or(|o| !v.same_content(o)))
        .cloned()
        .collect();
    let variants_created = product
        .variants
        .iter()
        .filter(|v| !old_variants.contains_key(&v.id))
        .map(|v| v.id)
        .collect();
    let kept: HashSet<VariantId> = product.variants.iter().map(|v| v.id).collect();
    let variants_delete = old
        .variants
        .iter()
        .map(|v| v.id)
        .filter(|id| !kept.contains(id))
        .collect();
    let images_changed = product.images != old.images;
    let kept_images: HashSet<ImageId> = product.images.iter().map(|i| i.id).collect();
    let images_detach = old
        .images
        .iter()
        .map(|i| i.id)
        .filter(|id| !kept_images.contains(id))
        .collect();
    ProductPlan {
        kind: PlanKind::Update,
        variants_upsert,
        variants_created,
        variants_delete,
        images_attach: if images_changed {
            product.images.clone()
        } else {
            Vec::new()
        },
        images_detach,
        images_changed,
        event: Some(event),
        product,
    }
}

/// Menghapus produk beserta varian dan baris gambarnya (Requirement 10).
///
/// # Errors
///
/// [`ProductError::NotFound`] bila `state.product` kosong.
pub fn plan_delete_product(state: &ProductState) -> Result<ProductPlan, ProductError> {
    let old = state.product.as_ref().ok_or(ProductError::NotFound)?;
    Ok(ProductPlan {
        kind: PlanKind::Delete,
        product: old.clone(),
        variants_upsert: Vec::new(),
        variants_created: Vec::new(),
        variants_delete: old.variants.iter().map(|v| v.id).collect(),
        images_attach: Vec::new(),
        images_detach: old.images.iter().map(|i| i.id).collect(),
        images_changed: !old.images.is_empty(),
        event: Some(ProductEvent::deleted(old)),
    })
}
