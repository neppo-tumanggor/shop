//! Payload event `KategoriDiubah` v1 (SPEC-010 Requirement 10, design C4).
//!
//! Produsen "Katalog", konsumen "Audit". Payload memuat id kategori dan nilai kolom sebelum dan
//! sesudah; tidak ada data pribadi.

use outbox::{Actor, NewEvent, OutboxError};
use serde_json::{Map, Value, json};
use shared_kernel::{AdminUserId, CategoryId, Clock};

use super::category::Category;

/// Nama jenis event.
pub const EVENT_TYPE: &str = "KategoriDiubah";
/// Versi payload.
pub const EVENT_VERSION: u16 = 1;

/// Jenis perubahan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Kategori baru.
    Created,
    /// Kolom berubah tanpa pindah induk.
    Updated,
    /// Induk berubah (kolom lain boleh ikut berubah).
    Moved,
    /// Urutan saudara diatur ulang.
    Reordered,
    /// Kategori dihapus.
    Deleted,
}

impl Action {
    /// Nilai teks di payload.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Moved => "moved",
            Self::Reordered => "reordered",
            Self::Deleted => "deleted",
        }
    }
}

/// Perubahan satu kolom: pasangan sebelum dan sesudah.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldChange {
    /// Nama kolom (`name`, `slug`, `description`, `parent_id`, `active`).
    pub field: &'static str,
    /// Nilai sebelum (`null` bila baru).
    pub before: Value,
    /// Nilai sesudah (`null` bila dihapus).
    pub after: Value,
}

/// Event kategori yang akan ditulis ke outbox.
#[derive(Debug, Clone, PartialEq)]
pub enum CategoryEvent {
    /// Dibuat, diubah, dipindah, atau dihapus: satu kategori dengan daftar perubahan kolom.
    Changed {
        /// Kategori yang berubah.
        category_id: CategoryId,
        /// Jenis perubahan (bukan `Reordered`).
        action: Action,
        /// Kolom yang berubah.
        changes: Vec<FieldChange>,
    },
    /// Urutan saudara di bawah satu induk diatur ulang; satu event untuk seluruh operasi.
    Reordered {
        /// Induk; `None` untuk kategori utama.
        parent_id: Option<CategoryId>,
        /// Urutan id baru.
        order: Vec<CategoryId>,
    },
}

/// Nilai JSON satu kolom yang dicatat.
fn column(category: &Category, field: &str) -> Value {
    match field {
        "name" => json!(category.name),
        "slug" => json!(category.slug),
        "description" => json!(category.description),
        "parent_id" => json!(category.parent_id.map(|id| id.to_string())),
        _ => json!(category.active),
    }
}

const COLUMNS: [&str; 5] = ["name", "slug", "description", "parent_id", "active"];

/// Kolom yang berbeda antara `before` dan `after`, urut tetap.
#[must_use]
pub fn diff(before: &Category, after: &Category) -> Vec<FieldChange> {
    COLUMNS
        .iter()
        .filter_map(|field| {
            let (old, new) = (column(before, field), column(after, field));
            (old != new).then_some(FieldChange {
                field,
                before: old,
                after: new,
            })
        })
        .collect()
}

impl CategoryEvent {
    /// Event pembuatan: semua kolom dengan sebelum `null`.
    #[must_use]
    pub fn created(category: &Category) -> Self {
        Self::Changed {
            category_id: category.id,
            action: Action::Created,
            changes: COLUMNS
                .iter()
                .map(|field| FieldChange {
                    field,
                    before: Value::Null,
                    after: column(category, field),
                })
                .collect(),
        }
    }

    /// Event penghapusan: semua kolom dengan sesudah `null`.
    #[must_use]
    pub fn deleted(category: &Category) -> Self {
        Self::Changed {
            category_id: category.id,
            action: Action::Deleted,
            changes: COLUMNS
                .iter()
                .map(|field| FieldChange {
                    field,
                    before: column(category, field),
                    after: Value::Null,
                })
                .collect(),
        }
    }

    /// Event perubahan; `None` bila tidak ada kolom yang berbeda (Requirement 10.5).
    #[must_use]
    pub fn updated(before: &Category, after: &Category) -> Option<Self> {
        let changes = diff(before, after);
        if changes.is_empty() {
            return None;
        }
        let action = if before.parent_id == after.parent_id {
            Action::Updated
        } else {
            Action::Moved
        };
        Some(Self::Changed {
            category_id: before.id,
            action,
            changes,
        })
    }

    /// Jenis perubahan.
    #[must_use]
    pub fn action(&self) -> Action {
        match self {
            Self::Changed { action, .. } => *action,
            Self::Reordered { .. } => Action::Reordered,
        }
    }

    /// Payload JSON. `reordered` memakai id induk sebagai `category_id` (`null` untuk kategori
    /// utama) dan tidak memuat `changes`.
    #[must_use]
    pub fn payload(&self) -> Value {
        match self {
            Self::Changed {
                category_id,
                action,
                changes,
            } => {
                let mut map = Map::new();
                for change in changes {
                    map.insert(
                        change.field.to_owned(),
                        json!([change.before, change.after]),
                    );
                }
                json!({
                    "category_id": category_id.to_string(),
                    "action": action.as_str(),
                    "changes": Value::Object(map),
                })
            }
            Self::Reordered { parent_id, order } => json!({
                "category_id": parent_id.map(|id| id.to_string()),
                "action": Action::Reordered.as_str(),
                "parent_id": parent_id.map(|id| id.to_string()),
                "order": order.iter().map(ToString::to_string).collect::<Vec<_>>(),
            }),
        }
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use shared_kernel::{ManualClock, Timestamp};

    fn at() -> Timestamp {
        Timestamp::from_unix_timestamp(1_797_768_000).unwrap()
    }

    fn sample() -> Category {
        Category {
            id: CategoryId::new(),
            parent_id: None,
            name: "Baju".to_owned(),
            slug: "baju".to_owned(),
            description: None,
            position: 0,
            active: true,
            created_at: at(),
            updated_at: at(),
        }
    }

    #[test]
    fn updated_lists_only_changed_columns_with_before_and_after() {
        let before = sample();
        let mut after = before.clone();
        after.name = "Pakaian".to_owned();
        after.active = false;
        after.position = 7; // bukan kolom yang dicatat
        let event = CategoryEvent::updated(&before, &after).unwrap();
        assert_eq!(event.action(), Action::Updated);
        let payload = event.payload();
        assert_eq!(
            payload["changes"],
            json!({"name": ["Baju", "Pakaian"], "active": [true, false]})
        );
        assert_eq!(payload["action"], "updated");
        assert_eq!(payload["category_id"], before.id.to_string());
    }

    #[test]
    fn nothing_changed_means_no_event() {
        let before = sample();
        let mut after = before.clone();
        after.position = 3;
        after.updated_at = at() + time::Duration::hours(1);
        assert!(CategoryEvent::updated(&before, &after).is_none());
    }

    #[test]
    fn parent_change_is_a_move_and_records_ids_or_null() {
        let parent = CategoryId::new();
        let before = sample();
        let mut after = before.clone();
        after.parent_id = Some(parent);
        let event = CategoryEvent::updated(&before, &after).unwrap();
        assert_eq!(event.action(), Action::Moved);
        assert_eq!(
            event.payload()["changes"]["parent_id"],
            json!([null, parent.to_string()])
        );
    }

    #[test]
    fn created_and_deleted_carry_null_on_the_missing_side() {
        let category = sample();
        let created = CategoryEvent::created(&category).payload();
        assert_eq!(created["changes"]["name"], json!([null, "Baju"]));
        assert_eq!(created["changes"]["description"], json!([null, null]));
        let deleted = CategoryEvent::deleted(&category).payload();
        assert_eq!(deleted["action"], "deleted");
        assert_eq!(deleted["changes"]["slug"], json!(["baju", null]));
    }

    #[test]
    fn reordered_has_parent_and_order_but_no_changes() {
        let (parent, a, b) = (CategoryId::new(), CategoryId::new(), CategoryId::new());
        let payload = CategoryEvent::Reordered {
            parent_id: Some(parent),
            order: vec![b, a],
        }
        .payload();
        assert_eq!(payload["action"], "reordered");
        assert_eq!(payload["order"], json!([b.to_string(), a.to_string()]));
        assert_eq!(payload["parent_id"], parent.to_string());
        assert!(payload.get("changes").is_none());
        let root = CategoryEvent::Reordered {
            parent_id: None,
            order: vec![],
        }
        .payload();
        assert_eq!(root["parent_id"], Value::Null);
    }

    #[test]
    fn envelope_is_a_valid_admin_event() {
        let clock = ManualClock::at(at());
        let admin = AdminUserId::new();
        let event = CategoryEvent::created(&sample())
            .to_new_event(&clock, admin)
            .unwrap();
        assert_eq!(event.id(), event.id());
    }
}
