//! Payload event `ProdukDiubah` v1 (SPEC-011 Requirement 13, design C6).
//!
//! Produsen "Katalog", konsumen "Audit" dan kelak revalidasi cache toko. Payload memuat id,
//! nilai kolom sebelum dan sesudah, catatan per varian, dan daftar id gambar; tanpa data pribadi.

use outbox::{Actor, NewEvent, OutboxError};
use serde_json::{Map, Value, json};
use shared_kernel::{AdminUserId, Clock, ImageId, ProductId, VariantId};

use super::events::{Action, FieldChange};
use super::product::Product;
use super::variant::Variant;

/// Nama jenis event.
pub const EVENT_TYPE: &str = "ProdukDiubah";
/// Versi payload.
pub const EVENT_VERSION: u16 = 1;

/// Jenis perubahan satu varian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariantOp {
    /// Varian baru.
    Added,
    /// Varian dihapus.
    Removed,
    /// Varian berubah.
    Changed,
}

impl VariantOp {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Changed => "changed",
        }
    }
}

/// Catatan perubahan satu varian.
#[derive(Debug, Clone, PartialEq)]
pub struct VariantChange {
    /// Varian yang berubah.
    pub variant_id: VariantId,
    /// Jenis perubahan.
    pub op: VariantOp,
    /// SKU (SKU akhir untuk `Changed`).
    pub sku: String,
    /// Kolom yang berubah (hanya untuk `Changed`): `price`, `weight_gram`, `active`, `sku`, `options`.
    pub changes: Vec<FieldChange>,
}

/// Event produk yang akan ditulis ke outbox.
#[derive(Debug, Clone, PartialEq)]
pub struct ProductEvent {
    /// Produk yang berubah.
    pub product_id: ProductId,
    /// Jenis perubahan (`Created`, `Updated`, atau `Deleted`).
    pub action: Action,
    /// Kolom produk yang berubah: `name`, `slug`, `description`, `category_id`, `active`.
    pub changes: Vec<FieldChange>,
    /// Catatan per varian.
    pub variants: Vec<VariantChange>,
    /// Daftar id gambar sebelum dan sesudah, bila berubah.
    pub images: Option<(Vec<ImageId>, Vec<ImageId>)>,
}

const COLUMNS: [&str; 5] = ["name", "slug", "description", "category_id", "active"];

fn column(product: &Product, field: &str) -> Value {
    match field {
        "name" => json!(product.name),
        "slug" => json!(product.slug),
        "description" => json!(product.description),
        "category_id" => json!(product.category_id.to_string()),
        _ => json!(product.active),
    }
}

fn variant_column(variant: &Variant, field: &str) -> Value {
    match field {
        "price" => json!(variant.price.value()),
        "weight_gram" => json!(variant.weight_gram),
        "active" => json!(variant.active),
        "sku" => json!(variant.sku),
        _ => json!(variant.options),
    }
}

const VARIANT_COLUMNS: [&str; 5] = ["price", "weight_gram", "active", "sku", "options"];

fn diff<T>(
    columns: &[&'static str],
    before: &T,
    after: &T,
    value: impl Fn(&T, &str) -> Value,
) -> Vec<FieldChange> {
    columns
        .iter()
        .filter_map(|field| {
            let (old, new) = (value(before, field), value(after, field));
            (old != new).then_some(FieldChange {
                field,
                before: old,
                after: new,
            })
        })
        .collect()
}

fn image_ids(product: &Product) -> Vec<ImageId> {
    product.images.iter().map(|image| image.id).collect()
}

fn whole_variants(product: &Product, op: VariantOp) -> Vec<VariantChange> {
    product
        .variants
        .iter()
        .map(|v| VariantChange {
            variant_id: v.id,
            op,
            sku: v.sku.clone(),
            changes: Vec::new(),
        })
        .collect()
}

impl ProductEvent {
    /// Event pembuatan: semua kolom dengan sebelum `null`, semua varian `added`.
    #[must_use]
    pub fn created(product: &Product) -> Self {
        let ids = image_ids(product);
        Self {
            product_id: product.id,
            action: Action::Created,
            changes: COLUMNS
                .iter()
                .map(|field| FieldChange {
                    field,
                    before: Value::Null,
                    after: column(product, field),
                })
                .collect(),
            variants: whole_variants(product, VariantOp::Added),
            images: (!ids.is_empty()).then_some((Vec::new(), ids)),
        }
    }

    /// Event penghapusan: ringkasan produk (sesudah `null`) dan SKU semua varian `removed`.
    #[must_use]
    pub fn deleted(product: &Product) -> Self {
        let ids = image_ids(product);
        Self {
            product_id: product.id,
            action: Action::Deleted,
            changes: COLUMNS
                .iter()
                .map(|field| FieldChange {
                    field,
                    before: column(product, field),
                    after: Value::Null,
                })
                .collect(),
            variants: whole_variants(product, VariantOp::Removed),
            images: (!ids.is_empty()).then_some((ids, Vec::new())),
        }
    }

    /// Event perubahan; `None` bila isi kedua keadaan sama (Requirement 9.9).
    #[must_use]
    pub fn updated(before: &Product, after: &Product) -> Option<Self> {
        if before.same_content(after) {
            return None;
        }
        let mut variants = Vec::new();
        for new in &after.variants {
            match before.variants.iter().find(|old| old.id == new.id) {
                None => variants.push(VariantChange {
                    variant_id: new.id,
                    op: VariantOp::Added,
                    sku: new.sku.clone(),
                    changes: Vec::new(),
                }),
                Some(old) => {
                    let changes = diff(&VARIANT_COLUMNS, old, new, variant_column);
                    if !changes.is_empty() {
                        variants.push(VariantChange {
                            variant_id: new.id,
                            op: VariantOp::Changed,
                            sku: new.sku.clone(),
                            changes,
                        });
                    }
                }
            }
        }
        for old in &before.variants {
            if !after.variants.iter().any(|new| new.id == old.id) {
                variants.push(VariantChange {
                    variant_id: old.id,
                    op: VariantOp::Removed,
                    sku: old.sku.clone(),
                    changes: Vec::new(),
                });
            }
        }
        let (old_ids, new_ids) = (image_ids(before), image_ids(after));
        Some(Self {
            product_id: before.id,
            action: Action::Updated,
            changes: diff(&COLUMNS, before, after, column),
            variants,
            images: (old_ids != new_ids).then_some((old_ids, new_ids)),
        })
    }

    /// Payload JSON sesuai design C6.
    #[must_use]
    pub fn payload(&self) -> Value {
        let mut changes = Map::new();
        for change in &self.changes {
            changes.insert(
                change.field.to_owned(),
                json!([change.before, change.after]),
            );
        }
        let variants: Vec<Value> = self
            .variants
            .iter()
            .map(|v| {
                let mut entry = Map::new();
                entry.insert("variant_id".to_owned(), json!(v.variant_id.to_string()));
                entry.insert("op".to_owned(), json!(v.op.as_str()));
                entry.insert("sku".to_owned(), json!(v.sku));
                if v.op == VariantOp::Changed {
                    let mut fields = Map::new();
                    for change in &v.changes {
                        fields.insert(
                            change.field.to_owned(),
                            json!([change.before, change.after]),
                        );
                    }
                    entry.insert("changes".to_owned(), Value::Object(fields));
                }
                Value::Object(entry)
            })
            .collect();
        let mut payload = Map::new();
        payload.insert("product_id".to_owned(), json!(self.product_id.to_string()));
        payload.insert("action".to_owned(), json!(self.action.as_str()));
        payload.insert("changes".to_owned(), Value::Object(changes));
        payload.insert("variants".to_owned(), Value::Array(variants));
        if let Some((before, after)) = &self.images {
            let ids =
                |list: &Vec<ImageId>| list.iter().map(ToString::to_string).collect::<Vec<_>>();
            payload.insert("images".to_owned(), json!([ids(before), ids(after)]));
        }
        Value::Object(payload)
    }

    /// Membungkus menjadi event outbox dengan aktor admin.
    ///
    /// # Errors
    ///
    /// [`OutboxError`] bila amplop event tidak sah (tidak terjadi untuk payload ini).
    pub fn to_new_event(
        &self,
        clock: &dyn Clock,
        actor: AdminUserId,
    ) -> Result<NewEvent, OutboxError> {
        NewEvent::new(
            clock,
            EVENT_TYPE,
            EVENT_VERSION,
            Actor::admin(actor),
            self.payload(),
        )
    }
}
