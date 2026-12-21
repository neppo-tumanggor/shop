//! Uji properti terhadap model referensi sederhana (SPEC-010 TC-113, TC-114, TC-115; P3 sampai P8).
//!
//! `RefModel` menerapkan aturan dengan cara paling lugas (daftar baris, pencarian linear,
//! pemadatan ulang penuh) dan tidak berbagi kode keputusan dengan `plan_*`.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use proptest::prelude::*;
use shared_kernel::{CategoryId, Timestamp};

use super::category::{Category, CategoryPatch, NewCategory};
use super::slug::{slugify, validate_slug};
use super::tree::{
    CategoryTree, Plan, TreeError, plan_create, plan_delete, plan_reorder, plan_update,
    public_by_slug, public_tree,
};

fn t0() -> Timestamp {
    Timestamp::from_unix_timestamp(1_797_768_000).unwrap()
}

fn at(step: i64) -> Timestamp {
    t0() + time::Duration::seconds(step)
}

const NAMES: [&str; 8] = [
    "Baju", "baju", "Celana", "CELANA", "Topi", "Tas", "Sepatu", "Aksesori",
];
const SLUGS: [&str; 4] = ["a", "b", "baju", "tas"];

// ---------------------------------------------------------------------------------------------
// Model referensi
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
struct Row {
    id: CategoryId,
    parent: Option<CategoryId>,
    name: String,
    slug: String,
    position: i32,
    active: bool,
}

#[derive(Clone, Debug, Default)]
struct RefModel {
    rows: Vec<Row>,
}

impl RefModel {
    fn find(&self, id: CategoryId) -> Option<&Row> {
        self.rows.iter().find(|r| r.id == id)
    }

    /// Id saudara dalam urutan tampil.
    fn ordered(&self, parent: Option<CategoryId>) -> Vec<CategoryId> {
        let mut group: Vec<&Row> = self.rows.iter().filter(|r| r.parent == parent).collect();
        group.sort_by(|a, b| {
            (a.position, a.name.to_lowercase(), a.id).cmp(&(
                b.position,
                b.name.to_lowercase(),
                b.id,
            ))
        });
        group.into_iter().map(|r| r.id).collect()
    }

    fn renumber(&mut self, parent: Option<CategoryId>) {
        for (index, id) in self.ordered(parent).into_iter().enumerate() {
            if let Some(row) = self.rows.iter_mut().find(|r| r.id == id) {
                row.position = i32::try_from(index).unwrap();
            }
        }
    }

    fn name_clash(
        &self,
        parent: Option<CategoryId>,
        name: &str,
        except: Option<CategoryId>,
    ) -> bool {
        self.rows.iter().any(|r| {
            r.parent == parent
                && Some(r.id) != except
                && r.name.to_lowercase() == name.to_lowercase()
        })
    }

    fn check_parent(
        &self,
        moving: Option<CategoryId>,
        parent: CategoryId,
    ) -> Result<(), TreeError> {
        if Some(parent) == moving {
            return Err(TreeError::ParentInvalid);
        }
        let row = self.find(parent).ok_or(TreeError::ParentMissing)?;
        if row.parent.is_some() {
            return Err(TreeError::ParentInvalid);
        }
        if moving.is_some_and(|m| self.rows.iter().any(|r| r.parent == Some(m))) {
            return Err(TreeError::ParentInvalid);
        }
        Ok(())
    }

    fn create(
        &mut self,
        id: CategoryId,
        name: &str,
        slug: Option<&str>,
        parent: Option<CategoryId>,
    ) -> Result<(), TreeError> {
        if self.rows.len() >= 500 {
            return Err(TreeError::LimitReached);
        }
        if let Some(p) = parent {
            self.check_parent(None, p)?;
        }
        if self.name_clash(parent, name, None) {
            return Err(TreeError::NameTaken);
        }
        let slug = if let Some(explicit) = slug {
            if self.rows.iter().any(|r| r.slug == explicit) {
                return Err(TreeError::SlugTaken);
            }
            explicit.to_owned()
        } else {
            let base = slugify(name);
            let mut candidate = base.clone();
            let mut n = 2;
            while self.rows.iter().any(|r| r.slug == candidate) {
                candidate = format!("{base}-{n}");
                n += 1;
            }
            candidate
        };
        let position = i32::try_from(self.ordered(parent).len()).unwrap();
        self.rows.push(Row {
            id,
            parent,
            name: name.to_owned(),
            slug,
            position,
            active: true,
        });
        Ok(())
    }

    fn rename(&mut self, id: CategoryId, name: &str) -> Result<(), TreeError> {
        let parent = self.find(id).ok_or(TreeError::NotFound)?.parent;
        if self.name_clash(parent, name, Some(id)) {
            return Err(TreeError::NameTaken);
        }
        self.rows.iter_mut().find(|r| r.id == id).unwrap().name = name.to_owned();
        Ok(())
    }

    fn set_slug(&mut self, id: CategoryId, slug: &str) -> Result<(), TreeError> {
        self.find(id).ok_or(TreeError::NotFound)?;
        if self.rows.iter().any(|r| r.slug == slug && r.id != id) {
            return Err(TreeError::SlugTaken);
        }
        self.rows.iter_mut().find(|r| r.id == id).unwrap().slug = slug.to_owned();
        Ok(())
    }

    fn toggle(&mut self, id: CategoryId) -> Result<(), TreeError> {
        self.find(id).ok_or(TreeError::NotFound)?;
        let row = self.rows.iter_mut().find(|r| r.id == id).unwrap();
        row.active = !row.active;
        Ok(())
    }

    fn move_to(&mut self, id: CategoryId, parent: Option<CategoryId>) -> Result<(), TreeError> {
        let old = self.find(id).ok_or(TreeError::NotFound)?.parent;
        if old == parent {
            return Ok(());
        }
        if let Some(p) = parent {
            self.check_parent(Some(id), p)?;
        }
        let name = self.find(id).unwrap().name.clone();
        if self.name_clash(parent, &name, Some(id)) {
            return Err(TreeError::NameTaken);
        }
        let end = i32::try_from(self.ordered(parent).len()).unwrap();
        let row = self.rows.iter_mut().find(|r| r.id == id).unwrap();
        row.parent = parent;
        row.position = end;
        self.renumber(old);
        Ok(())
    }

    fn reorder(&mut self, parent: Option<CategoryId>, ids: &[CategoryId]) -> Result<(), TreeError> {
        if let Some(p) = parent {
            self.find(p).ok_or(TreeError::ParentMissing)?;
        }
        let have: BTreeSet<CategoryId> = self.ordered(parent).into_iter().collect();
        let want: BTreeSet<CategoryId> = ids.iter().copied().collect();
        if have != want || ids.len() != have.len() {
            return Err(TreeError::OrderMismatch);
        }
        for (index, id) in ids.iter().enumerate() {
            self.rows.iter_mut().find(|r| r.id == *id).unwrap().position =
                i32::try_from(index).unwrap();
        }
        Ok(())
    }

    fn delete(&mut self, id: CategoryId) -> Result<(), TreeError> {
        let parent = self.find(id).ok_or(TreeError::NotFound)?.parent;
        if self.rows.iter().any(|r| r.parent == Some(id)) {
            return Err(TreeError::NotEmpty);
        }
        self.rows.retain(|r| r.id != id);
        self.renumber(parent);
        Ok(())
    }

    fn state(&self) -> BTreeMap<CategoryId, Row> {
        self.rows.iter().map(|r| (r.id, r.clone())).collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Operasi acak
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Op {
    Create {
        name: usize,
        slug: Option<usize>,
        parent: u8,
    },
    Rename {
        target: u8,
        name: usize,
    },
    SetSlug {
        target: u8,
        slug: usize,
    },
    Move {
        target: u8,
        parent: u8,
    },
    Toggle {
        target: u8,
    },
    Reorder {
        parent: u8,
        seed: Vec<u8>,
        corrupt: u8,
    },
    Delete {
        target: u8,
    },
}

fn op_strategy() -> impl Strategy<Value = Op> {
    let sel = || prop_oneof![Just(0_u8), Just(255_u8), 1_u8..=254];
    prop_oneof![
        4 => (0..NAMES.len(), proptest::option::of(0..SLUGS.len()), sel())
            .prop_map(|(name, slug, parent)| Op::Create { name, slug, parent }),
        2 => (any::<u8>(), 0..NAMES.len()).prop_map(|(target, name)| Op::Rename { target, name }),
        1 => (any::<u8>(), 0..SLUGS.len()).prop_map(|(target, slug)| Op::SetSlug { target, slug }),
        3 => (any::<u8>(), sel()).prop_map(|(target, parent)| Op::Move { target, parent }),
        1 => any::<u8>().prop_map(|target| Op::Toggle { target }),
        2 => (sel(), proptest::collection::vec(any::<u8>(), 0..8), 0_u8..4)
            .prop_map(|(parent, seed, corrupt)| Op::Reorder { parent, seed, corrupt }),
        2 => any::<u8>().prop_map(|target| Op::Delete { target }),
    ]
}

fn sorted_ids(tree: &CategoryTree) -> Vec<CategoryId> {
    tree.iter().map(|c| c.id).collect()
}

/// Memilih id dari keadaan saat ini; `255` = id yang tidak ada; `0` = tanpa induk.
fn pick_parent(ids: &[CategoryId], sel: u8, missing: CategoryId) -> Option<CategoryId> {
    match sel {
        0 => None,
        255 => Some(missing),
        n if ids.is_empty() => {
            let _ = n;
            Some(missing)
        }
        n => Some(ids[usize::from(n) % ids.len()]),
    }
}

fn pick_target(ids: &[CategoryId], sel: u8, missing: CategoryId) -> CategoryId {
    if ids.is_empty() {
        missing
    } else {
        ids[usize::from(sel) % ids.len()]
    }
}

fn apply_plan(tree: &CategoryTree, plan: &Plan) -> CategoryTree {
    let mut by_id: BTreeMap<CategoryId, Category> =
        tree.iter().map(|c| (c.id, c.clone())).collect();
    if let Some(id) = plan.delete {
        by_id.remove(&id);
    }
    for c in &plan.upserts {
        by_id.insert(c.id, c.clone());
    }
    CategoryTree::new(by_id.into_values().collect())
}

fn tree_state(tree: &CategoryTree) -> BTreeMap<CategoryId, Row> {
    tree.iter()
        .map(|c| {
            (
                c.id,
                Row {
                    id: c.id,
                    parent: c.parent_id,
                    name: c.name.clone(),
                    slug: c.slug.clone(),
                    position: c.position,
                    active: c.active,
                },
            )
        })
        .collect()
}

/// P3: invarian pohon.
fn assert_invariants(tree: &CategoryTree) {
    assert!(tree.len() <= 500);
    let mut slugs = HashSet::new();
    let mut groups: BTreeMap<Option<CategoryId>, Vec<&Category>> = BTreeMap::new();
    for c in tree.iter() {
        assert_ne!(c.parent_id, Some(c.id), "induk diri sendiri");
        if let Some(p) = c.parent_id {
            let parent = tree.get(p).expect("induk ada");
            assert!(parent.parent_id.is_none(), "kedalaman > 2");
        }
        assert!(slugs.insert(c.slug.clone()), "slug ganda");
        assert!(validate_slug(&c.slug).is_ok());
        groups.entry(c.parent_id).or_default().push(c);
    }
    for (parent, group) in groups {
        let names: HashSet<String> = group.iter().map(|c| c.name.to_lowercase()).collect();
        assert_eq!(names.len(), group.len(), "nama ganda di {parent:?}");
        let mut positions: Vec<i32> = group.iter().map(|c| c.position).collect();
        positions.sort_unstable();
        let expected: Vec<i32> = (0..i32::try_from(group.len()).unwrap()).collect();
        assert_eq!(positions, expected, "posisi tidak padat di {parent:?}");
    }
}

fn new_category(name: &str, slug: Option<&str>, parent: Option<CategoryId>) -> NewCategory {
    NewCategory {
        name: name.to_owned(),
        slug: slug.map(str::to_owned),
        description: None,
        parent_id: parent,
        active: true,
    }
}

fn patch() -> CategoryPatch {
    CategoryPatch::default()
}

/// Menjalankan satu operasi pada implementasi dan model; mengembalikan (hasil impl, hasil model).
fn step(
    tree: &CategoryTree,
    model: &mut RefModel,
    op: &Op,
    clock: i64,
) -> (Result<CategoryTree, TreeError>, Result<(), TreeError>) {
    let ids = sorted_ids(tree);
    let missing = CategoryId::new();
    let now = at(clock);
    let finish = |plan: Result<Plan, TreeError>| plan.map(|p| apply_plan(tree, &p));
    match op {
        Op::Create { name, slug, parent } => {
            let parent = pick_parent(&ids, *parent, missing);
            let id = CategoryId::new();
            let slug = slug.map(|i| SLUGS[i]);
            (
                finish(plan_create(
                    tree,
                    new_category(NAMES[*name], slug, parent),
                    id,
                    now,
                )),
                model.create(id, NAMES[*name], slug, parent),
            )
        }
        Op::Rename { target, name } => {
            let id = pick_target(&ids, *target, missing);
            let p = CategoryPatch {
                name: Some(NAMES[*name].to_owned()),
                ..patch()
            };
            (
                finish(plan_update(tree, id, p, now)),
                model.rename(id, NAMES[*name]),
            )
        }
        Op::SetSlug { target, slug } => {
            let id = pick_target(&ids, *target, missing);
            let p = CategoryPatch {
                slug: Some(SLUGS[*slug].to_owned()),
                ..patch()
            };
            (
                finish(plan_update(tree, id, p, now)),
                model.set_slug(id, SLUGS[*slug]),
            )
        }
        Op::Move { target, parent } => {
            let id = pick_target(&ids, *target, missing);
            let parent = pick_parent(&ids, *parent, missing);
            let p = CategoryPatch {
                parent_id: Some(parent),
                ..patch()
            };
            (
                finish(plan_update(tree, id, p, now)),
                model.move_to(id, parent),
            )
        }
        Op::Toggle { target } => {
            let id = pick_target(&ids, *target, missing);
            let active = tree.get(id).is_none_or(|c| !c.active);
            let p = CategoryPatch {
                active: Some(active),
                ..patch()
            };
            (finish(plan_update(tree, id, p, now)), model.toggle(id))
        }
        Op::Reorder {
            parent,
            seed,
            corrupt,
        } => {
            let parent = pick_parent(&ids, *parent, missing);
            let mut list: Vec<CategoryId> =
                tree.siblings(parent).into_iter().map(|c| c.id).collect();
            let mut keyed: Vec<(u8, usize, CategoryId)> = list
                .iter()
                .enumerate()
                .map(|(i, id)| (seed.get(i).copied().unwrap_or(0), i, *id))
                .collect();
            keyed.sort_unstable();
            list = keyed.into_iter().map(|(_, _, id)| id).collect();
            match corrupt {
                1 if !list.is_empty() => {
                    list.pop();
                }
                2 if !list.is_empty() => list.push(list[0]),
                3 => list.push(missing),
                _ => {}
            }
            (
                finish(plan_reorder(tree, parent, &list, now)),
                model.reorder(parent, &list),
            )
        }
        Op::Delete { target } => {
            let id = pick_target(&ids, *target, missing);
            (finish(plan_delete(tree, id, now)), model.delete(id))
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// P3 + P4 + P6 (TC-113): urutan operasi acak setara model referensi dan menjaga invarian;
    /// operasi yang ditolak tidak mengubah keadaan.
    #[test]
    fn p3_p4_random_operations_match_the_reference_model(ops in proptest::collection::vec(op_strategy(), 1..40)) {
        let mut tree = CategoryTree::default();
        let mut model = RefModel::default();
        for (index, op) in ops.iter().enumerate() {
            let (got, want) = step(&tree, &mut model, op, i64::try_from(index).unwrap());
            match (got, want) {
                (Ok(next), Ok(())) => {
                    tree = next;
                }
                (Err(a), Err(b)) => prop_assert_eq!(a, b, "{:?}", op),
                (a, b) => prop_assert!(false, "beda hasil {op:?}: impl={:?} model={:?}", a.map(|_| ()), b),
            }
            assert_invariants(&tree);
            prop_assert_eq!(tree_state(&tree), model.state(), "{:?}", op);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// P5, P6, P7, P8 pada pohon buatan langsung
// ---------------------------------------------------------------------------------------------

/// Pohon sah: `roots` kategori utama, tiap kategori utama punya anak sesuai `kids`; `position`
/// boleh ganda (mewakili keadaan yang belum dipadatkan) dan `active` acak.
fn forest() -> impl Strategy<Value = Vec<Category>> {
    (
        proptest::collection::vec((any::<bool>(), 0_i32..3, 0..NAMES.len()), 1..5),
        proptest::collection::vec(
            proptest::collection::vec((any::<bool>(), 0_i32..3, 0..NAMES.len()), 0..4),
            1..5,
        ),
    )
        .prop_map(|(roots, kids)| {
            let mut out = Vec::new();
            let mut serial = 0_usize;
            let mut make =
                |parent: Option<CategoryId>, active: bool, position: i32, name: usize| {
                    serial += 1;
                    let id = CategoryId::new();
                    out.push(Category {
                        id,
                        parent_id: parent,
                        name: format!("{} {serial}", NAMES[name]),
                        slug: format!("slug-{serial}"),
                        description: serial.is_multiple_of(2).then(|| "deskripsi".to_owned()),
                        position,
                        active,
                        created_at: t0(),
                        updated_at: t0(),
                    });
                    id
                };
            for (i, (active, position, name)) in roots.into_iter().enumerate() {
                let root = make(None, active, position, name);
                for (a, p, n) in kids.get(i).cloned().unwrap_or_default() {
                    make(Some(root), a, p, n);
                }
            }
            out
        })
}

fn ids_of(nodes: &[super::tree::PublicNode]) -> Vec<CategoryId> {
    nodes.iter().map(|n| n.id).collect()
}

proptest! {
    /// P5 (TC-114): urutan tampil tidak bergantung pada urutan masukan.
    #[test]
    fn p5_output_does_not_depend_on_input_order(all in forest(), shift in 0_usize..20) {
        let mut shuffled = all.clone();
        shuffled.reverse();
        let len = shuffled.len();
        shuffled.rotate_left(shift % len);
        let (a, b) = (CategoryTree::new(all.clone()), CategoryTree::new(shuffled.clone()));
        let mut parents: Vec<Option<CategoryId>> = vec![None];
        parents.extend(all.iter().map(|c| Some(c.id)));
        for parent in parents {
            let left: Vec<_> = a.siblings(parent).iter().map(|c| c.id).collect();
            let right: Vec<_> = b.siblings(parent).iter().map(|c| c.id).collect();
            prop_assert_eq!(left, right);
        }
        prop_assert_eq!(public_tree(&all), public_tree(&shuffled));
    }

    /// P7 (TC-114): hanya kategori aktif dengan semua leluhur aktif yang tampil; detail
    /// konsisten dengan pohon; JSON tidak memuat kolom internal.
    #[test]
    fn p7_public_visibility(all in forest()) {
        let active: HashSet<CategoryId> = all.iter().filter(|c| c.active).map(|c| c.id).collect();
        let expected: BTreeSet<CategoryId> = all
            .iter()
            .filter(|c| c.active && c.parent_id.is_none_or(|p| active.contains(&p)))
            .map(|c| c.id)
            .collect();
        let tree = public_tree(&all);
        let mut shown = BTreeSet::new();
        for root in &tree {
            shown.insert(root.id);
            shown.extend(root.children.iter().map(|c| c.id));
        }
        prop_assert_eq!(&shown, &expected);
        for category in &all {
            let detail = public_by_slug(&all, &category.slug);
            prop_assert_eq!(detail.is_some(), expected.contains(&category.id));
            if let Some(detail) = detail {
                prop_assert_eq!(detail.category.id, category.id);
                prop_assert_eq!(detail.ancestors.len(), usize::from(category.parent_id.is_some()));
                for child in &detail.children {
                    prop_assert!(expected.contains(&child.id));
                }
                prop_assert_eq!(
                    ids_of(&detail.children),
                    tree.iter().find(|r| r.id == category.id).map_or_else(
                        || ids_of(&detail.children),
                        |r| ids_of(&r.children),
                    )
                );
            }
        }
        let json = serde_json::to_string(&tree).unwrap();
        for forbidden in ["active", "position", "created_at", "updated_at", "parent_id"] {
            prop_assert!(!json.contains(&format!("\"{forbidden}\"")), "{forbidden}");
        }
        prop_assert!(public_by_slug(&all, "tidak-ada").is_none());
    }

    /// P6 (TC-113): setiap permutasi diterima; daftar kurang, lebih, atau ganda ditolak.
    #[test]
    fn p6_reorder_accepts_permutations_and_rejects_everything_else(
        all in forest(),
        keys in proptest::collection::vec(any::<u8>(), 8),
    ) {
        let tree = CategoryTree::new(all);
        let current: Vec<CategoryId> = tree.siblings(None).iter().map(|c| c.id).collect();
        let mut keyed: Vec<(u8, usize, CategoryId)> = current
            .iter()
            .enumerate()
            .map(|(i, id)| (keys[i % keys.len()], i, *id))
            .collect();
        keyed.sort_unstable();
        let permuted: Vec<CategoryId> = keyed.into_iter().map(|(_, _, id)| id).collect();
        let plan = plan_reorder(&tree, None, &permuted, t0()).unwrap();
        let after = apply_plan(&tree, &plan);
        let order: Vec<CategoryId> = after.siblings(None).iter().map(|c| c.id).collect();
        prop_assert_eq!(&order, &permuted);
        let positions: Vec<i32> = order.iter().map(|id| after.get(*id).unwrap().position).collect();
        prop_assert_eq!(positions, (0..i32::try_from(order.len()).unwrap()).collect::<Vec<_>>());

        let mut short = permuted.clone();
        short.pop();
        prop_assert_eq!(plan_reorder(&tree, None, &short, t0()).unwrap_err(), TreeError::OrderMismatch);
        let mut extra = permuted.clone();
        extra.push(CategoryId::new());
        prop_assert_eq!(plan_reorder(&tree, None, &extra, t0()).unwrap_err(), TreeError::OrderMismatch);
        let mut dup = permuted.clone();
        dup[0] = *dup.last().unwrap();
        if dup.len() > 1 {
            prop_assert_eq!(plan_reorder(&tree, None, &dup, t0()).unwrap_err(), TreeError::OrderMismatch);
        }
    }

    /// P8 (TC-115): patch tanpa perubahan nilai tidak menghasilkan apa-apa; patch yang
    /// mengubah mencatat tepat kolom yang berbeda dengan pasangan sebelum/sesudah.
    #[test]
    fn p8_no_change_no_event_and_changes_list_exact_columns(
        all in forest(),
        pick in any::<u8>(),
        rename in proptest::option::of(0..NAMES.len()),
        flip in any::<bool>(),
        describe in proptest::option::of(proptest::option::of("[a-z]{1,10}")),
    ) {
        let tree = CategoryTree::new(all.clone());
        let target = &all[usize::from(pick) % all.len()];
        // Nama baru dibuat unik agar tidak bertabrakan dengan saudara.
        let new_name = rename.map(|n| format!("{} baru", NAMES[n]));
        let same = CategoryPatch {
            name: Some(target.name.clone()),
            slug: Some(target.slug.clone()),
            description: Some(target.description.clone()),
            parent_id: Some(target.parent_id),
            active: Some(target.active),
        };
        prop_assert!(plan_update(&tree, target.id, same, t0()).unwrap().is_empty());

        let patch = CategoryPatch {
            name: new_name.clone(),
            active: flip.then_some(!target.active),
            description: describe.clone(),
            ..CategoryPatch::default()
        };
        let plan = plan_update(&tree, target.id, patch, t0()).unwrap();
        let mut expected: Vec<&str> = Vec::new();
        if new_name.as_ref().is_some_and(|n| *n != target.name) { expected.push("name"); }
        if describe.as_ref().is_some_and(|d| *d != target.description) { expected.push("description"); }
        if flip { expected.push("active"); }
        expected.sort_unstable();
        match plan.event {
            None => prop_assert!(expected.is_empty()),
            Some(event) => {
                let payload = event.payload();
                let mut keys: Vec<&str> = payload["changes"].as_object().unwrap().keys().map(String::as_str).collect();
                keys.sort_unstable();
                prop_assert_eq!(keys, expected);
                if flip {
                    prop_assert_eq!(&payload["changes"]["active"], &serde_json::json!([target.active, !target.active]));
                }
            }
        }
    }
}

#[test]
fn the_500_limit_is_enforced_for_both_the_plan_and_the_model() {
    let mut tree = CategoryTree::default();
    let mut model = RefModel::default();
    for i in 0..500 {
        let id = CategoryId::new();
        let input = new_category(&format!("Kategori {i}"), None, None);
        let plan = plan_create(&tree, input, id, t0()).unwrap();
        tree = apply_plan(&tree, &plan);
        model
            .create(id, &format!("Kategori {i}"), None, None)
            .unwrap();
    }
    assert_eq!(tree.len(), 500);
    let input = new_category("Satu lagi", None, None);
    assert_eq!(
        plan_create(&tree, input, CategoryId::new(), t0()).unwrap_err(),
        TreeError::LimitReached
    );
    assert_eq!(
        model.create(CategoryId::new(), "Satu lagi", None, None),
        Err(TreeError::LimitReached)
    );
    assert_invariants(&tree);
}

#[test]
fn plain_scenarios_behave_as_the_requirements_say() {
    let mut tree = CategoryTree::default();
    let add = |tree: &mut CategoryTree, name: &str, parent: Option<CategoryId>| {
        let id = CategoryId::new();
        let plan = plan_create(tree, new_category(name, None, parent), id, t0()).unwrap();
        *tree = apply_plan(tree, &plan);
        id
    };
    let baju = add(&mut tree, "Baju", None);
    let celana = add(&mut tree, "Celana", None);
    let kaos = add(&mut tree, "Kaos", Some(baju));
    let kemeja = add(&mut tree, "Kemeja", Some(baju));
    assert_eq!(tree.get(celana).unwrap().position, 1);
    assert_eq!(tree.get(kemeja).unwrap().position, 1);
    assert_eq!(tree.get(baju).unwrap().slug, "baju");

    // Slug otomatis unik: nama sama di tingkat lain menghasilkan akhiran.
    let kaos2 = add(&mut tree, "Kaos", Some(celana));
    assert_eq!(tree.get(kaos2).unwrap().slug, "kaos-2");

    // Induk tak sah.
    let deeper = plan_create(
        &tree,
        new_category("X", None, Some(kaos)),
        CategoryId::new(),
        t0(),
    );
    assert_eq!(deeper.unwrap_err(), TreeError::ParentInvalid);
    let to_child = CategoryPatch {
        parent_id: Some(Some(celana)),
        ..patch()
    };
    assert_eq!(
        plan_update(&tree, baju, to_child, t0()).unwrap_err(),
        TreeError::ParentInvalid
    );

    // Memindahkan kaos ke kategori utama menaruhnya di urutan terakhir dan memadatkan sisanya.
    let up = CategoryPatch {
        parent_id: Some(None),
        ..patch()
    };
    let plan = plan_update(&tree, kaos, up, at(5)).unwrap();
    let after = apply_plan(&tree, &plan);
    assert_eq!(after.get(kaos).unwrap().position, 2);
    assert_eq!(after.get(kemeja).unwrap().position, 0);
    assert_eq!(
        plan.event.as_ref().unwrap().action(),
        super::events::Action::Moved
    );

    // Hapus: ada anak ditolak; tanpa anak dipadatkan.
    assert_eq!(
        plan_delete(&tree, baju, t0()).unwrap_err(),
        TreeError::NotEmpty
    );
    let plan = plan_delete(&tree, kaos, at(6)).unwrap();
    let after = apply_plan(&tree, &plan);
    assert!(after.get(kaos).is_none());
    assert_eq!(after.get(kemeja).unwrap().position, 0);
    assert_eq!(
        plan_delete(&tree, CategoryId::new(), t0()).unwrap_err(),
        TreeError::NotFound
    );

    // Urutan sama dengan sekarang: tanpa perubahan.
    let same: Vec<CategoryId> = tree.siblings(None).iter().map(|c| c.id).collect();
    assert!(plan_reorder(&tree, None, &same, t0()).unwrap().is_empty());
    assert_eq!(
        plan_reorder(&tree, Some(CategoryId::new()), &[], t0()).unwrap_err(),
        TreeError::ParentMissing
    );
}

#[test]
fn a_plan_is_empty_only_when_it_writes_nothing_at_all() {
    let category = Category {
        id: CategoryId::new(),
        parent_id: None,
        name: "A".to_owned(),
        slug: "a".to_owned(),
        description: None,
        position: 0,
        active: true,
        created_at: t0(),
        updated_at: t0(),
    };
    assert!(Plan::default().is_empty());
    let with_upserts = Plan {
        upserts: vec![category.clone()],
        ..Plan::default()
    };
    let with_delete = Plan {
        delete: Some(category.id),
        ..Plan::default()
    };
    let with_event = Plan {
        event: Some(super::events::CategoryEvent::created(&category)),
        ..Plan::default()
    };
    for plan in [with_upserts, with_delete, with_event] {
        assert!(!plan.is_empty());
    }
}

#[test]
fn rows_renumbered_by_a_plan_get_the_new_update_time_and_others_do_not() {
    let mut tree = CategoryTree::default();
    assert!(tree.is_empty());
    let mut ids = Vec::new();
    for name in ["A", "B", "C"] {
        let id = CategoryId::new();
        let plan = plan_create(&tree, new_category(name, None, None), id, t0()).unwrap();
        tree = apply_plan(&tree, &plan);
        ids.push(id);
    }
    assert!(!tree.is_empty());
    let later = at(60);

    // Urutan ulang: hanya baris yang posisinya berubah yang diperbarui.
    let plan = plan_reorder(&tree, None, &[ids[0], ids[2], ids[1]], later).unwrap();
    let touched: Vec<_> = plan.upserts.iter().map(|c| (c.id, c.updated_at)).collect();
    let mut expected = vec![(ids[1], later), (ids[2], later)];
    expected.sort();
    assert_eq!(touched, expected);

    // Hapus: yang dipadatkan diperbarui, yang tidak bergeser tidak disentuh.
    let plan = plan_delete(&tree, ids[0], later).unwrap();
    assert_eq!(plan.upserts.len(), 2);
    assert!(plan.upserts.iter().all(|c| c.updated_at == later));
    let plan = plan_delete(&tree, ids[2], later).unwrap();
    assert!(matches!(plan.upserts.as_slice(), []));
}
