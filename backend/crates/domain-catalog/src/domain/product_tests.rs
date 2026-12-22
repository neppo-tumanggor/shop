//! Uji sifat dan contoh untuk produk, varian, rencana agregat, event, dan daftar publik
//! (SPEC-011 TC-126 sampai TC-129; P1 sampai P8).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::assert_is_empty
)] // Kode uji (engineering-standards 2.1).

use std::collections::{HashMap, HashSet};

use proptest::prelude::*;
use serde_json::json;
use shared_kernel::{CategoryId, ImageId, ProductId, Rupiah, Timestamp, VariantId};

use super::image::{ImageRef, ImageType, StagedImage};
use super::listing::{
    CategoryRef, ListCursor, SortKey, decode_cursor, encode_cursor, is_after, is_visible,
    public_card, public_product, sort_value,
};
use super::product::{NewProduct, Product, ProductError, ProductPatch};
use super::product_events::ProductEvent;
use super::product_plan::{
    PlanKind, ProductPlan, ProductState, plan_create_product, plan_delete_product,
    plan_update_product,
};
use super::variant::{
    OptionPair, Options, Variant, VariantInput, generate_sku, normalize_sku, price_range,
    validate_variants, variant_label,
};

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_unix_timestamp(1_797_840_000 + seconds).unwrap()
}

fn rp(value: i64) -> Rupiah {
    Rupiah::new(value).unwrap()
}

fn input(sku: Option<&str>, pairs: &[(&str, &str)], price: i64) -> VariantInput {
    VariantInput {
        id: None,
        sku: sku.map(str::to_owned),
        options: Options::from_pairs(pairs.iter().copied()),
        price: rp(price),
        weight_gram: 200,
        active: true,
    }
}

fn codes(
    result: Result<Vec<VariantInput>, Vec<super::product::PathError>>,
) -> Vec<(String, &'static str)> {
    result
        .unwrap_err()
        .into_iter()
        .map(|e| (e.path, e.code))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Varian (TC-126)
// ---------------------------------------------------------------------------------------------

#[test]
fn sku_normalization_and_generation() {
    assert_eq!(normalize_sku("  kaos-1.a_b ").unwrap(), "KAOS-1.A_B");
    for bad in ["", "-A", ".A", "A B", "é", &"A".repeat(41)] {
        assert!(normalize_sku(bad).is_err(), "{bad:?}");
    }
    assert!(normalize_sku(&"A".repeat(40)).is_ok());
    let mut taken: HashSet<String> = HashSet::new();
    assert_eq!(generate_sku("kaos-polos", &taken), "KAOS-POLOS-1");
    taken.insert("KAOS-POLOS-1".to_owned());
    taken.insert("KAOS-POLOS-3".to_owned());
    assert_eq!(generate_sku("kaos-polos", &taken), "KAOS-POLOS-2");
    let long = "a".repeat(80);
    assert_eq!(
        generate_sku(&long, &HashSet::new()),
        format!("{}-1", "A".repeat(28))
    );
    assert_eq!(
        generate_sku(&format!("{}-b", "a".repeat(26)), &HashSet::new()),
        format!("{}-B-1", "A".repeat(26))
    );
    assert_eq!(
        generate_sku(&format!("{}-bbb", "a".repeat(27)), &HashSet::new()),
        format!("{}-1", "A".repeat(27))
    );
}

#[test]
fn labels() {
    assert_eq!(variant_label(&Options::default()), "Standar");
    assert_eq!(
        variant_label(&Options::from_pairs([("Ukuran", "M"), ("Warna", "Hitam")])),
        "M / Hitam"
    );
}

#[test]
fn validate_variants_collects_all_errors_with_paths() {
    let list = vec![
        input(None, &[("Ukuran", "S")], 0),
        VariantInput {
            weight_gram: 0,
            ..input(Some("bad sku"), &[("Ukuran", "S")], 100)
        },
        input(None, &[("Warna", "Merah")], 100),
        input(None, &[("ukuran", "s")], 100),
    ];
    let errors = codes(validate_variants(&list));
    assert!(errors.contains(&("variants[0].price".into(), "INVALID")));
    assert!(errors.contains(&("variants[1].weight_gram".into(), "OUT_OF_RANGE")));
    assert!(errors.contains(&("variants[1].sku".into(), "INVALID_FORMAT")));
    assert!(errors.contains(&("variants[2].options".into(), "MISMATCH")));
    assert!(errors.contains(&("variants[3].options".into(), "DUPLICATE_COMBINATION")));
}

#[test]
fn validate_variants_boundaries() {
    assert_eq!(
        codes(validate_variants(&[])),
        [("variants".to_owned(), "REQUIRED")]
    );
    let many: Vec<VariantInput> = (0..101)
        .map(|i| input(None, &[("Nomor", &i.to_string())], 100))
        .collect();
    assert!(codes(validate_variants(&many)).contains(&("variants".to_owned(), "TOO_MANY")));
    assert!(validate_variants(&many[..100]).is_ok());
    let four = input(None, &[("A", "1"), ("B", "1"), ("C", "1"), ("D", "1")], 100);
    assert!(
        codes(validate_variants(&[four])).contains(&("variants[0].options".to_owned(), "TOO_MANY"))
    );
    let long_name = input(None, &[(&"n".repeat(31), "1")], 100);
    assert!(
        codes(validate_variants(&[long_name]))
            .contains(&("variants[0].options".to_owned(), "INVALID_NAME"))
    );
    let long_value = input(None, &[("A", &"v".repeat(41))], 100);
    assert!(
        codes(validate_variants(&[long_value]))
            .contains(&("variants[0].options".to_owned(), "INVALID_VALUE"))
    );
    let dup_name = input(None, &[("Ukuran", "S"), ("ukuran", "M")], 100);
    assert!(
        codes(validate_variants(&[dup_name]))
            .contains(&("variants[0].options".to_owned(), "DUPLICATE_NAME"))
    );
    let heavy = VariantInput {
        weight_gram: 100_001,
        ..input(None, &[], 100)
    };
    assert!(validate_variants(&[heavy]).is_err());
    let max = VariantInput {
        weight_gram: 100_000,
        ..input(None, &[], 100)
    };
    assert!(validate_variants(&[max]).is_ok());
}

#[test]
fn validate_variants_normalizes_and_orders_options_like_the_first_variant() {
    let list = vec![
        input(
            Some(" kaos-1 "),
            &[(" Ukuran ", " S "), ("Warna", "Hitam")],
            100,
        ),
        input(Some(""), &[("warna", "Putih"), ("UKURAN", "e\u{301}")], 100),
    ];
    let out = validate_variants(&list).unwrap();
    assert_eq!(out[0].sku.as_deref(), Some("KAOS-1"));
    assert_eq!(out[1].sku, None);
    assert_eq!(out[0].options.label(), "S / Hitam");
    assert_eq!(out[1].options.label(), "\u{e9} / Putih");
    assert_eq!(out[1].options.pairs()[0].name, "Ukuran");
    assert_eq!(out[1].options.pairs()[1].name, "Warna");
}

#[test]
fn duplicate_skus_and_ids_inside_a_request_are_rejected() {
    let id = VariantId::new();
    let mut a = input(Some("x-1"), &[("A", "1")], 100);
    let mut b = input(Some("X-1"), &[("A", "2")], 100);
    a.id = Some(id);
    b.id = Some(id);
    let errors = codes(validate_variants(&[a, b]));
    assert!(errors.contains(&("variants[1].sku".into(), "DUPLICATE")));
    assert!(errors.contains(&("variants[1].id".into(), "DUPLICATE")));
}

/// Model referensi P2: aturan yang sama ditulis paling polos tanpa jalur kesalahan.
fn model_is_valid(inputs: &[VariantInput]) -> bool {
    if inputs.is_empty() || inputs.len() > 100 {
        return false;
    }
    let canon = |s: &str| s.trim().to_lowercase();
    let mut axes_first: Option<Vec<String>> = None;
    let mut combos: Vec<Vec<(String, String)>> = Vec::new();
    let mut skus: Vec<String> = Vec::new();
    for v in inputs {
        if v.price.value() <= 0 || v.weight_gram == 0 || v.weight_gram > 100_000 {
            return false;
        }
        if v.options.pairs().len() > 3 {
            return false;
        }
        let mut pairs: Vec<(String, String)> = v
            .options
            .pairs()
            .iter()
            .map(|p| (canon(&p.name), canon(&p.value)))
            .collect();
        if pairs.iter().any(|(n, val)| {
            n.is_empty() || val.is_empty() || n.chars().count() > 30 || val.chars().count() > 40
        }) {
            return false;
        }
        pairs.sort();
        let names: Vec<String> = pairs.iter().map(|p| p.0.clone()).collect();
        if names.windows(2).any(|w| w[0] == w[1]) {
            return false;
        }
        match &axes_first {
            None => axes_first = Some(names),
            Some(first) if *first != names => return false,
            Some(_) => {}
        }
        if combos.contains(&pairs) {
            return false;
        }
        combos.push(pairs);
        if let Some(sku) = v.sku.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            if normalize_sku(sku).is_err() {
                return false;
            }
            let sku = sku.to_uppercase();
            if skus.contains(&sku) {
                return false;
            }
            skus.push(sku);
        }
    }
    true
}

fn arb_variant(axes: Vec<&'static str>) -> impl Strategy<Value = VariantInput> {
    let values = prop::sample::select(vec!["S", "M", "L", "s", " m ", "XL"]);
    let per_axis = proptest::collection::vec(values, axes.len());
    (
        per_axis,
        prop::option::of(prop::sample::select(vec![
            "a-1", "A-1", "b-2", "c 3", "", "d-4", "e-5",
        ])),
        prop::sample::select(vec![0_i64, 1, 5000, 99_000]),
        prop::sample::select(vec![0_u32, 1, 500, 100_000, 100_001]),
        any::<bool>(),
    )
        .prop_map(move |(vals, sku, price, weight, active)| VariantInput {
            id: None,
            sku: sku.map(str::to_owned),
            options: Options::from_pairs(axes.iter().copied().zip(vals)),
            price: rp(price),
            weight_gram: weight,
            active,
        })
}

proptest! {
    /// P2: validasi sama dengan model referensi, dan kesalahan selalu menunjuk indeks yang ada.
    #[test]
    fn p2_validate_variants_matches_the_model(
        axes in prop::sample::select(vec![vec![], vec!["Ukuran"], vec!["Ukuran", "Warna"]]),
        list in proptest::collection::vec(Just(()), 0..6).prop_flat_map(|units| {
            let n = units.len();
            proptest::collection::vec(arb_variant(vec!["Ukuran", "Warna"]), n..=n)
        }),
    ) {
        let list: Vec<VariantInput> = list
            .into_iter()
            .map(|mut v| { v.options = Options(v.options.0.into_iter().take(axes.len()).collect()); v })
            .collect();
        let result = validate_variants(&list);
        prop_assert_eq!(result.is_ok(), model_is_valid(&list));
        if let Err(errors) = result {
            for e in errors {
                if let Some(rest) = e.path.strip_prefix("variants[") {
                    let index: usize = rest.split(']').next().unwrap().parse().unwrap();
                    prop_assert!(index < list.len());
                } else {
                    prop_assert_eq!(e.path.as_str(), "variants");
                }
            }
        }
    }

    /// P1 (SKU): hasil otomatis sah, belum terpakai, deterministik, dan tidak pernah ganda.
    #[test]
    fn p1_generated_skus_are_valid_unique_and_deterministic(
        slugs in proptest::collection::vec("[a-z0-9]{1,6}(-[a-z0-9]{1,40}){0,3}", 1..20),
        seed in proptest::collection::hash_set("[A-Z0-9]{1,4}-[1-3]", 0..8),
    ) {
        let mut taken = seed;
        for slug in &slugs {
            let sku = generate_sku(slug, &taken);
            prop_assert!(normalize_sku(&sku).is_ok(), "{sku}");
            prop_assert_eq!(&sku, &normalize_sku(&sku).unwrap());
            prop_assert!(!taken.contains(&sku));
            prop_assert_eq!(&sku, &generate_sku(slug, &taken));
            taken.insert(sku);
        }
    }

    /// P3: `price_range` sama dengan (min, maks) harga varian aktif.
    #[test]
    fn p3_price_range_is_min_max_of_active(
        rows in proptest::collection::vec((1_i64..1_000_000, any::<bool>()), 0..12)
    ) {
        let variants: Vec<Variant> = rows
            .iter()
            .enumerate()
            .map(|(i, (price, active))| variant(i, "S", *price, *active))
            .collect();
        let active: Vec<i64> = rows.iter().filter(|r| r.1).map(|r| r.0).collect();
        let expected = (active.iter().min().map(|v| rp(*v)), active.iter().max().map(|v| rp(*v)));
        prop_assert_eq!(price_range(&variants), expected);
    }
}

fn variant(index: usize, value: &str, price: i64, active: bool) -> Variant {
    let options = Options::from_pairs([("Ukuran", value)]);
    Variant {
        id: VariantId::new(),
        sku: format!("SKU-{index}"),
        label: options.label(),
        options,
        price: rp(price),
        weight_gram: 100,
        active,
        position: i32::try_from(index).unwrap(),
        created_at: at(0),
        updated_at: at(0),
    }
}

// ---------------------------------------------------------------------------------------------
// Rencana agregat (TC-127, TC-128)
// ---------------------------------------------------------------------------------------------

/// Dunia uji: semua produk, dengan satu kumpulan gambar yang sudah diunggah.
struct World {
    products: Vec<Product>,
    staged: HashMap<ImageId, StagedImage>,
    categories: Vec<CategoryId>,
    clock: i64,
}

impl World {
    fn new() -> Self {
        let staged = (0..6)
            .map(|_| {
                let id = ImageId::new();
                (
                    id,
                    StagedImage {
                        id,
                        kind: ImageType::Jpeg,
                        width: 100,
                        height: 80,
                    },
                )
            })
            .collect();
        Self {
            products: Vec::new(),
            staged,
            categories: (0..2).map(|_| CategoryId::new()).collect(),
            clock: 0,
        }
    }

    fn staged_ids(&self) -> Vec<ImageId> {
        let mut ids: Vec<ImageId> = self.staged.keys().copied().collect();
        ids.sort();
        ids
    }

    fn state(
        &self,
        target: Option<usize>,
        category: Option<CategoryId>,
        wanted: &[ImageId],
    ) -> ProductState {
        let own: HashSet<ImageId> = target
            .and_then(|i| self.products.get(i))
            .map_or_else(HashSet::new, |p| p.images.iter().map(|i| i.id).collect());
        let elsewhere = self
            .products
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != target)
            .flat_map(|(_, p)| p.images.iter().map(|i| i.id))
            .filter(|id| wanted.contains(id) && !own.contains(id))
            .collect();
        let attached: HashSet<ImageId> = self
            .products
            .iter()
            .flat_map(|p| p.images.iter().map(|i| i.id))
            .collect();
        ProductState {
            product: target.and_then(|i| self.products.get(i)).cloned(),
            taken_slugs: self.products.iter().map(|p| p.slug.clone()).collect(),
            taken_skus: self
                .products
                .iter()
                .flat_map(|p| p.variants.iter().map(|v| (v.sku.clone(), v.id)))
                .collect(),
            category_exists: category.is_none_or(|c| self.categories.contains(&c)),
            staged: self
                .staged
                .iter()
                .filter(|(id, _)| !attached.contains(id))
                .map(|(id, s)| (*id, *s))
                .collect(),
            attached_elsewhere: elsewhere,
        }
    }

    fn apply(&mut self, target: Option<usize>, plan: &ProductPlan) {
        match (plan.kind, target) {
            (PlanKind::Create, _) => self.products.push(plan.product.clone()),
            (PlanKind::Update, Some(i)) if !plan.is_empty() => {
                self.products[i] = plan.product.clone();
            }
            (PlanKind::Delete, Some(i)) => {
                self.products.remove(i);
            }
            _ => {}
        }
    }
}

/// Kategori nil berarti "kategori pertama dunia uji"; `create` menggantinya.
fn new_product(name: &str, variants: Vec<VariantInput>) -> NewProduct {
    NewProduct {
        name: name.to_owned(),
        category_id: CategoryId::from_uuid(uuid::Uuid::nil()),
        slug: None,
        description: None,
        active: true,
        variants,
        images: Vec::new(),
    }
}

fn counter() -> impl FnMut() -> VariantId {
    VariantId::new
}

fn create(world: &mut World, mut input: NewProduct) -> Result<ProductPlan, ProductError> {
    if input.category_id.as_uuid().is_nil() {
        input.category_id = world.categories[0];
    }
    let wanted: Vec<ImageId> = input.images.iter().map(|i| i.id).collect();
    let state = world.state(None, Some(input.category_id), &wanted);
    world.clock += 1;
    let plan = plan_create_product(&state, input, ProductId::new(), counter(), at(world.clock))?;
    world.apply(None, &plan);
    Ok(plan)
}

#[test]
fn create_builds_a_complete_aggregate() {
    let mut world = World::new();
    let img = world.staged_ids();
    let mut data = new_product(
        "  Kaos Polos ",
        vec![
            input(None, &[("Ukuran", "S"), ("Warna", "Hitam")], 100_000),
            VariantInput {
                active: false,
                ..input(
                    Some("kaos-m"),
                    &[("Ukuran", "M"), ("Warna", "Hitam")],
                    150_000,
                )
            },
            input(None, &[("Ukuran", "L"), ("Warna", "Hitam")], 120_000),
        ],
    );
    data.description = Some("  enak dipakai ".to_owned());
    data.images = vec![
        ImageRef {
            id: img[1],
            alt: Some(" depan ".to_owned()),
        },
        ImageRef {
            id: img[0],
            alt: None,
        },
    ];
    let plan = create(&mut world, data).unwrap();
    let p = &plan.product;
    assert_eq!(
        (p.name.as_str(), p.slug.as_str()),
        ("Kaos Polos", "kaos-polos")
    );
    assert_eq!(p.description.as_deref(), Some("enak dipakai"));
    assert_eq!(
        p.variants
            .iter()
            .map(|v| (v.sku.as_str(), v.label.as_str(), v.position))
            .collect::<Vec<_>>(),
        [
            ("KAOS-POLOS-1", "S / Hitam", 0),
            ("KAOS-M", "M / Hitam", 1),
            ("KAOS-POLOS-2", "L / Hitam", 2)
        ]
    );
    assert_eq!(
        (p.price_min, p.price_max),
        (Some(rp(100_000)), Some(rp(120_000)))
    );
    assert_eq!(
        p.images
            .iter()
            .map(|i| (i.id, i.position, i.alt.clone()))
            .collect::<Vec<_>>(),
        [(img[1], 0, Some("depan".to_owned())), (img[0], 1, None)]
    );
    assert_eq!(plan.variants_created.len(), 3);
    assert_eq!(plan.kind, PlanKind::Create);
    assert!(plan.images_changed);
    let event = plan.event.as_ref().unwrap().payload();
    assert_eq!(event["action"], "created");
    assert_eq!(event["variants"].as_array().unwrap().len(), 3);
    assert_eq!(event["changes"]["name"], json!([null, "Kaos Polos"]));
    assert_eq!(event["images"][0], json!([]));
}

#[test]
fn create_collects_every_validation_error() {
    let mut world = World::new();
    let mut data = new_product("", vec![input(None, &[], 0)]);
    data.slug = Some("Bad Slug".to_owned());
    data.category_id = CategoryId::new();
    data.images = vec![ImageRef {
        id: ImageId::new(),
        alt: Some("a".repeat(126)),
    }];
    let ProductError::Invalid(errors) = create(&mut world, data).unwrap_err() else {
        panic!("harus Invalid");
    };
    let paths: Vec<&str> = errors.iter().map(|e| e.path.as_str()).collect();
    for expected in [
        "name",
        "slug",
        "category_id",
        "variants[0].price",
        "images[0].alt",
        "images[0].id",
    ] {
        assert!(
            paths.contains(&expected),
            "{expected} tidak ada di {paths:?}"
        );
    }
    assert!(world.products.is_empty());
}

#[test]
fn slug_and_sku_conflicts() {
    let mut world = World::new();
    create(
        &mut world,
        new_product("Kaos", vec![input(Some("kaos-1"), &[], 100)]),
    )
    .unwrap();
    // Slug otomatis mendapat akhiran; slug eksplisit yang bentrok ditolak.
    let second = create(&mut world, new_product("Kaos", vec![input(None, &[], 100)])).unwrap();
    assert_eq!(second.product.slug, "kaos-2");
    let mut explicit = new_product("Lain", vec![input(None, &[], 100)]);
    explicit.slug = Some("kaos".to_owned());
    assert_eq!(
        create(&mut world, explicit).unwrap_err(),
        ProductError::SlugTaken
    );
    // SKU eksplisit bentrok dengan produk lain.
    let clash = new_product(
        "Baju",
        vec![
            input(Some("KAOS-1"), &[], 100),
            input(Some("baju-9"), &[], 100),
        ],
    );
    let err = create(&mut world, clash);
    assert!(err.is_err());
    // SKU otomatis tidak bertabrakan dengan SKU yang sudah ada.
    assert_eq!(second.product.variants[0].sku, "KAOS-2-1");
    assert_eq!(world.products.len(), 2);
}

#[test]
fn update_semantics_full_list_and_foreign_ids() {
    let mut world = World::new();
    let created = create(
        &mut world,
        new_product(
            "Kaos",
            vec![
                input(Some("a"), &[("U", "S")], 100),
                input(Some("b"), &[("U", "M")], 200),
            ],
        ),
    )
    .unwrap()
    .product;
    let (a, b) = (created.variants[0].id, created.variants[1].id);
    // Daftar lengkap: a dipertahankan dengan harga baru, b dihapus, satu varian baru.
    let patch = ProductPatch {
        variants: Some(vec![
            VariantInput {
                id: Some(a),
                price: rp(150),
                ..input(None, &[("U", "S")], 150)
            },
            input(None, &[("U", "L")], 300),
        ]),
        ..ProductPatch::default()
    };
    let state = world.state(Some(0), None, &[]);
    let plan = plan_update_product(&state, patch, counter(), at(50)).unwrap();
    assert_eq!(plan.variants_delete, [b]);
    assert_eq!(plan.variants_created.len(), 1);
    assert_eq!(plan.product.variants[0].id, a);
    assert_eq!(plan.product.variants[0].sku, "A");
    assert_eq!(
        plan.product.variants[0].created_at,
        created.variants[0].created_at
    );
    assert_eq!(plan.product.variants[0].updated_at, at(50));
    assert_eq!(plan.product.variants[1].sku, "KAOS-1");
    assert_eq!(plan.product.updated_at, at(50));
    assert_eq!(
        (plan.product.price_min, plan.product.price_max),
        (Some(rp(150)), Some(rp(300)))
    );
    let payload = plan.event.as_ref().unwrap().payload();
    assert_eq!(
        payload["variants"][0],
        json!({"variant_id": a.to_string(), "op": "changed", "sku": "A", "changes": {"price": [100, 150]}})
    );
    let ops: Vec<&str> = payload["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["op"].as_str().unwrap())
        .collect();
    assert_eq!(ops, ["changed", "added", "removed"]);

    // id asing ditolak tanpa perubahan.
    let foreign = ProductPatch {
        variants: Some(vec![VariantInput {
            id: Some(VariantId::new()),
            ..input(None, &[("U", "S")], 100)
        }]),
        ..ProductPatch::default()
    };
    let err = plan_update_product(&state, foreign, counter(), at(60)).unwrap_err();
    assert_eq!(
        err,
        ProductError::Invalid(vec![super::product::PathError::new(
            "variants[0].id",
            "NOT_FOUND"
        )])
    );
    // Produk tidak ada.
    assert_eq!(
        plan_update_product(
            &ProductState::default(),
            ProductPatch::default(),
            counter(),
            at(1)
        )
        .unwrap_err(),
        ProductError::NotFound
    );
    assert_eq!(
        plan_delete_product(&ProductState::default()).unwrap_err(),
        ProductError::NotFound
    );
}

#[test]
fn update_scalar_fields_category_and_slug() {
    let mut world = World::new();
    create(&mut world, new_product("Kaos", vec![input(None, &[], 100)])).unwrap();
    create(&mut world, new_product("Baju", vec![input(None, &[], 100)])).unwrap();
    let state = world.state(Some(0), Some(world.categories[1]), &[]);
    let patch = ProductPatch {
        name: Some(" Kaos Baru ".to_owned()),
        category_id: Some(world.categories[1]),
        description: Some(Some("deskripsi".to_owned())),
        active: Some(false),
        ..ProductPatch::default()
    };
    let plan = plan_update_product(&state, patch, counter(), at(5)).unwrap();
    assert_eq!(
        plan.product.slug, "kaos",
        "nama berubah tetapi slug tidak (R3.5)"
    );
    assert_eq!(plan.product.name, "Kaos Baru");
    assert_eq!(plan.product.category_id, world.categories[1]);
    assert!(!plan.product.active);
    assert_eq!(
        plan.event.as_ref().unwrap().payload()["changes"]["active"],
        json!([true, false])
    );
    // Mengosongkan deskripsi.
    let cleared = ProductPatch {
        description: Some(None),
        ..ProductPatch::default()
    };
    let mut world2 = World::new();
    let mut data = new_product("X", vec![input(None, &[], 100)]);
    data.description = Some("ada".to_owned());
    create(&mut world2, data).unwrap();
    let st = world2.state(Some(0), None, &[]);
    assert_eq!(
        plan_update_product(&st, cleared, counter(), at(5))
            .unwrap()
            .product
            .description,
        None
    );
    // Slug eksplisit bentrok dengan produk lain; slug sendiri boleh.
    let taken = ProductPatch {
        slug: Some("baju".to_owned()),
        ..ProductPatch::default()
    };
    assert_eq!(
        plan_update_product(&state, taken, counter(), at(5)).unwrap_err(),
        ProductError::SlugTaken
    );
    let own = ProductPatch {
        slug: Some("kaos".to_owned()),
        ..ProductPatch::default()
    };
    assert!(
        plan_update_product(&state, own, counter(), at(5))
            .unwrap()
            .is_empty()
    );
    // Kategori tidak ada.
    let missing_state = world.state(Some(0), Some(CategoryId::new()), &[]);
    let move_to_ghost = ProductPatch {
        category_id: Some(CategoryId::new()),
        ..ProductPatch::default()
    };
    assert!(matches!(
        plan_update_product(&missing_state, move_to_ghost, counter(), at(5)),
        Err(ProductError::Invalid(_))
    ));
}

#[test]
fn images_attach_reorder_and_detach() {
    let mut world = World::new();
    let ids = world.staged_ids();
    let mut data = new_product("Kaos", vec![input(None, &[], 100)]);
    data.images = ids[..3]
        .iter()
        .map(|id| ImageRef { id: *id, alt: None })
        .collect();
    create(&mut world, data).unwrap();
    // Gambar milik produk lain ditolak.
    let mut other = new_product("Baju", vec![input(None, &[], 100)]);
    other.images = vec![ImageRef {
        id: ids[0],
        alt: None,
    }];
    assert!(matches!(
        create(&mut world, other),
        Err(ProductError::Invalid(_))
    ));
    // Urut ulang, lepas satu, tambah satu.
    let patch = ProductPatch {
        images: Some(vec![
            ImageRef {
                id: ids[2],
                alt: Some("belakang".to_owned()),
            },
            ImageRef {
                id: ids[0],
                alt: None,
            },
            ImageRef {
                id: ids[4],
                alt: None,
            },
        ]),
        ..ProductPatch::default()
    };
    let state = world.state(Some(0), None, &ids);
    let plan = plan_update_product(&state, patch, counter(), at(9)).unwrap();
    assert_eq!(plan.images_detach, [ids[1]]);
    assert_eq!(
        plan.images_attach
            .iter()
            .map(|i| (i.id, i.position))
            .collect::<Vec<_>>(),
        [(ids[2], 0), (ids[0], 1), (ids[4], 2)]
    );
    let payload = plan.event.as_ref().unwrap().payload();
    assert_eq!(payload["images"][1].as_array().unwrap().len(), 3);
    // Lebih dari 10, ganda.
    let too_many = ProductPatch {
        images: Some(
            (0..11)
                .map(|_| ImageRef {
                    id: ids[0],
                    alt: None,
                })
                .collect(),
        ),
        ..ProductPatch::default()
    };
    let ProductError::Invalid(errors) =
        plan_update_product(&state, too_many, counter(), at(9)).unwrap_err()
    else {
        panic!()
    };
    assert!(
        errors
            .iter()
            .any(|e| e.path == "images" && e.code == "TOO_MANY")
    );
    assert!(errors.iter().any(|e| e.code == "DUPLICATE"));
    // Mengosongkan semua.
    let clear = ProductPatch {
        images: Some(Vec::new()),
        ..ProductPatch::default()
    };
    let plan = plan_update_product(&state, clear, counter(), at(9)).unwrap();
    assert!(plan.images_changed && plan.images_attach.is_empty());
    assert_eq!(plan.images_detach.len(), 3);
}

#[test]
fn delete_summarizes_the_product() {
    let mut world = World::new();
    create(
        &mut world,
        new_product(
            "Kaos",
            vec![
                input(Some("k-1"), &[("U", "S")], 100),
                input(Some("k-2"), &[("U", "M")], 100),
            ],
        ),
    )
    .unwrap();
    let plan = plan_delete_product(&world.state(Some(0), None, &[])).unwrap();
    assert_eq!(plan.kind, PlanKind::Delete);
    assert_eq!(plan.variants_delete.len(), 2);
    let payload = plan.event.unwrap().payload();
    assert_eq!(payload["action"], "deleted");
    assert_eq!(payload["changes"]["name"], json!(["Kaos", null]));
    let skus: Vec<&str> = payload["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["sku"].as_str().unwrap())
        .collect();
    assert_eq!(skus, ["K-1", "K-2"]);
}

#[derive(Debug, Clone)]
enum Op {
    Create {
        name: u8,
        slug: Option<u8>,
        variants: Vec<(Option<u8>, u8, u8, bool)>,
    },
    Rename {
        target: u8,
        name: u8,
    },
    Replace {
        target: u8,
        keep: Vec<(u8, Option<u8>, u8, u8, bool)>,
        add: Vec<(u8, u8, bool)>,
    },
    Images {
        target: u8,
        picks: Vec<u8>,
    },
    Move {
        target: u8,
        category: u8,
    },
    Delete {
        target: u8,
    },
}

fn arb_op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (
            0_u8..4,
            prop::option::of(0_u8..4),
            proptest::collection::vec(
                (prop::option::of(0_u8..6), 0_u8..3, 0_u8..4, any::<bool>()),
                0..4
            )
        )
            .prop_map(|(name, slug, variants)| Op::Create {
                name,
                slug,
                variants
            }),
        (0_u8..8, 0_u8..4).prop_map(|(target, name)| Op::Rename { target, name }),
        (
            0_u8..8,
            proptest::collection::vec(
                (
                    0_u8..4,
                    prop::option::of(0_u8..6),
                    0_u8..3,
                    0_u8..4,
                    any::<bool>()
                ),
                0..4
            ),
            proptest::collection::vec((0_u8..3, 0_u8..4, any::<bool>()), 0..3)
        )
            .prop_map(|(target, keep, add)| Op::Replace { target, keep, add }),
        (0_u8..8, proptest::collection::vec(0_u8..8, 0..5))
            .prop_map(|(target, picks)| Op::Images { target, picks }),
        (0_u8..8, 0_u8..3).prop_map(|(target, category)| Op::Move { target, category }),
        (0_u8..8).prop_map(|target| Op::Delete { target }),
    ]
}

const NAMES: [&str; 4] = ["Kaos", "Kemeja", "Celana", "Topi"];
const SKUS: [&str; 6] = ["k-1", "k-2", "c-1", "c-2", "t-1", "t-2"];
const SIZES: [&str; 3] = ["S", "M", "L"];
const PRICES: [i64; 4] = [1, 50_000, 120_000, 999_999];

fn gen_variant(sku: Option<u8>, size: u8, price: u8, active: bool) -> VariantInput {
    VariantInput {
        id: None,
        sku: sku.map(|i| SKUS[usize::from(i)].to_owned()),
        options: Options::from_pairs([("Ukuran", SIZES[usize::from(size)])]),
        price: rp(PRICES[usize::from(price)]),
        weight_gram: 300,
        active,
    }
}

/// P4 dan P5: invarian agregat dan kesetaraan hasil dengan model referensi sederhana.
fn check_invariants(world: &World) -> Result<(), TestCaseError> {
    let mut slugs = HashSet::new();
    let mut skus = HashSet::new();
    let mut image_ids = HashSet::new();
    for p in &world.products {
        prop_assert!(slugs.insert(p.slug.clone()), "slug ganda {}", p.slug);
        prop_assert!(!p.variants.is_empty() && p.variants.len() <= 100);
        let mut combos = HashSet::new();
        for (i, v) in p.variants.iter().enumerate() {
            prop_assert_eq!(usize::try_from(v.position).unwrap(), i);
            prop_assert!(skus.insert(v.sku.clone()), "sku ganda {}", v.sku);
            prop_assert!(combos.insert(v.options.key()));
            prop_assert_eq!(&v.label, &v.options.label());
        }
        prop_assert_eq!((p.price_min, p.price_max), price_range(&p.variants));
        prop_assert!(p.images.len() <= 10);
        for (i, image) in p.images.iter().enumerate() {
            prop_assert_eq!(usize::try_from(image.position).unwrap(), i);
            prop_assert!(image_ids.insert(image.id), "gambar ganda");
        }
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn p4_p5_random_operations_keep_invariants_and_match_the_model(ops in proptest::collection::vec(arb_op(), 1..25)) {
        let mut world = World::new();
        let ids = world.staged_ids();
        // Model: himpunan slug dan SKU yang seharusnya ada (hanya SKU eksplisit dilacak persis).
        for op in ops {
            let before: Vec<Product> = world.products.clone();
            match op {
                Op::Create { name, slug, variants } => {
                    let list: Vec<VariantInput> = variants.iter().map(|(s, z, p, a)| gen_variant(*s, *z, *p, *a)).collect();
                    let mut data = new_product(NAMES[usize::from(name)], list.clone());
                    data.slug = slug.map(|s| NAMES[usize::from(s)].to_lowercase());
                    let model_valid = model_is_valid(&list);
                    let explicit_clash = data.slug.as_ref().is_some_and(|s| before.iter().any(|p| &p.slug == s));
                    let sku_clash = list.iter().filter_map(|v| v.sku.as_ref()).any(|s| {
                        let up = s.to_uppercase();
                        before.iter().flat_map(|p| &p.variants).any(|v| v.sku == up)
                    });
                    let result = create(&mut world, data);
                    match result {
                        Ok(_) => prop_assert!(model_valid && !explicit_clash && !sku_clash),
                        Err(ProductError::Invalid(_)) => prop_assert!(!model_valid),
                        Err(ProductError::SlugTaken) => prop_assert!(model_valid && explicit_clash),
                        Err(ProductError::SkuTaken(_)) => prop_assert!(model_valid && !explicit_clash && sku_clash),
                        Err(ProductError::NotFound) => prop_assert!(false),
                    }
                }
                Op::Rename { target, name } => {
                    if before.is_empty() { continue; }
                    let t = usize::from(target) % before.len();
                    let patch = ProductPatch { name: Some(NAMES[usize::from(name)].to_owned()), ..ProductPatch::default() };
                    let state = world.state(Some(t), None, &[]);
                    world.clock += 1;
                    let plan = plan_update_product(&state, patch, counter(), at(world.clock)).unwrap();
                    prop_assert_eq!(plan.is_empty(), before[t].name == NAMES[usize::from(name)]);
                    world.apply(Some(t), &plan);
                }
                Op::Replace { target, keep, add } => {
                    if before.is_empty() { continue; }
                    let t = usize::from(target) % before.len();
                    let old = &before[t];
                    let mut list: Vec<VariantInput> = keep.iter().map(|(idx, s, z, p, a)| {
                        let mut v = gen_variant(*s, *z, *p, *a);
                        v.id = old.variants.get(usize::from(*idx)).map(|v| v.id);
                        v
                    }).collect();
                    list.extend(add.iter().map(|(z, p, a)| gen_variant(None, *z, *p, *a)));
                    let state = world.state(Some(t), None, &[]);
                    world.clock += 1;
                    let ids_in: Vec<VariantId> = list.iter().filter_map(|v| v.id).collect();
                    let dup_ids = ids_in.iter().collect::<HashSet<_>>().len() != ids_in.len();
                    // SKU akhir: eksplisit, atau dipertahankan dari varian lama; kembar menolak permintaan.
                    let mut effective: Vec<String> = list.iter().filter_map(|v| {
                        match v.sku.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                            Some(explicit) => Some(explicit.to_uppercase()),
                            None => v.id.and_then(|id| old.variants.iter().find(|o| o.id == id)).map(|o| o.sku.clone()),
                        }
                    }).collect();
                    let total = effective.len();
                    effective.sort();
                    effective.dedup();
                    let dup_effective = effective.len() != total;
                    let patch = ProductPatch { variants: Some(list.clone()), ..ProductPatch::default() };
                    match plan_update_product(&state, patch, counter(), at(world.clock)) {
                        Ok(plan) => {
                            prop_assert!(model_is_valid(&list) && !dup_ids && !dup_effective);
                            world.apply(Some(t), &plan);
                        }
                        Err(ProductError::Invalid(_)) => prop_assert!(!model_is_valid(&list) || dup_ids || dup_effective),
                        Err(ProductError::SkuTaken(_)) => prop_assert!(model_is_valid(&list)),
                        Err(other) => prop_assert!(false, "{other:?}"),
                    }
                }
                Op::Images { target, picks } => {
                    if before.is_empty() { continue; }
                    let t = usize::from(target) % before.len();
                    let refs: Vec<ImageRef> = picks.iter().map(|i| ImageRef { id: ids[usize::from(*i) % ids.len()], alt: None }).collect();
                    let wanted: Vec<ImageId> = refs.iter().map(|r| r.id).collect();
                    let state = world.state(Some(t), None, &wanted);
                    world.clock += 1;
                    let patch = ProductPatch { images: Some(refs.clone()), ..ProductPatch::default() };
                    let distinct = wanted.iter().collect::<HashSet<_>>().len() == wanted.len();
                    let elsewhere = before.iter().enumerate().any(|(i, p)| i != t && p.images.iter().any(|im| wanted.contains(&im.id)));
                    let expect_ok = distinct && !elsewhere && wanted.len() <= 10;
                    match plan_update_product(&state, patch, counter(), at(world.clock)) {
                        Ok(plan) => { prop_assert!(expect_ok); world.apply(Some(t), &plan); }
                        Err(ProductError::Invalid(_)) => prop_assert!(!expect_ok),
                        Err(other) => prop_assert!(false, "{other:?}"),
                    }
                }
                Op::Move { target, category } => {
                    if before.is_empty() { continue; }
                    let t = usize::from(target) % before.len();
                    let category_id = world.categories.get(usize::from(category)).copied().unwrap_or_else(CategoryId::new);
                    let exists = world.categories.contains(&category_id);
                    let state = world.state(Some(t), Some(category_id), &[]);
                    world.clock += 1;
                    let patch = ProductPatch { category_id: Some(category_id), ..ProductPatch::default() };
                    match plan_update_product(&state, patch, counter(), at(world.clock)) {
                        Ok(plan) => { prop_assert!(exists || category_id == before[t].category_id); world.apply(Some(t), &plan); }
                        Err(ProductError::Invalid(_)) => prop_assert!(!exists),
                        Err(other) => prop_assert!(false, "{other:?}"),
                    }
                }
                Op::Delete { target } => {
                    if before.is_empty() { continue; }
                    let t = usize::from(target) % before.len();
                    let plan = plan_delete_product(&world.state(Some(t), None, &[])).unwrap();
                    world.apply(Some(t), &plan);
                    prop_assert_eq!(world.products.len(), before.len() - 1);
                }
            }
            check_invariants(&world)?;
            // Operasi yang ditolak tidak mengubah keadaan.
        }
    }
}

proptest! {
    /// P6: patch yang tidak mengubah apa pun menghasilkan rencana kosong; perubahan harga selalu
    /// muncul eksplisit di `variants[].changes.price`.
    #[test]
    fn p6_noop_patch_is_empty_and_price_changes_are_explicit(
        prices in proptest::collection::vec(1_i64..1_000_000, 1..5),
        bump in 1_i64..1000,
        which in 0_usize..5,
    ) {
        let mut world = World::new();
        let list: Vec<VariantInput> = prices.iter().enumerate()
            .map(|(i, p)| input(None, &[("Nomor", &i.to_string())], *p)).collect();
        let product = create(&mut world, new_product("Barang", list)).unwrap().product;
        let same: Vec<VariantInput> = product.variants.iter().map(|v| VariantInput {
            id: Some(v.id), sku: Some(v.sku.clone()), options: v.options.clone(),
            price: v.price, weight_gram: v.weight_gram, active: v.active,
        }).collect();
        let state = world.state(Some(0), None, &[]);
        let noop = ProductPatch {
            name: Some(product.name.clone()),
            variants: Some(same.clone()),
            images: Some(Vec::new()),
            active: Some(product.active),
            ..ProductPatch::default()
        };
        let plan = plan_update_product(&state, noop, counter(), at(77)).unwrap();
        prop_assert!(plan.is_empty());
        prop_assert!(plan.event.is_none() && plan.variants_upsert.is_empty());
        prop_assert_eq!(&plan.product, &product);

        let index = which % same.len();
        let mut changed = same;
        changed[index].price = rp(prices[index] + bump);
        let patch = ProductPatch { variants: Some(changed), ..ProductPatch::default() };
        let plan = plan_update_product(&state, patch, counter(), at(77)).unwrap();
        let payload = plan.event.unwrap().payload();
        let entries = payload["variants"].as_array().unwrap();
        prop_assert_eq!(entries.len(), 1);
        prop_assert_eq!(&entries[0]["changes"]["price"], &json!([prices[index], prices[index] + bump]));
        prop_assert_eq!(&payload["changes"], &json!({}));
    }
}

#[test]
fn event_payload_shape() {
    let mut world = World::new();
    let product = create(
        &mut world,
        new_product("Kaos", vec![input(Some("k-1"), &[("U", "S")], 100)]),
    )
    .unwrap()
    .product;
    let created = ProductEvent::created(&product).payload();
    assert_eq!(created["product_id"], product.id.to_string());
    assert!(created.get("images").is_none());
    let same = ProductEvent::updated(&product, &product.clone());
    assert!(same.is_none());
    let mut other = product.clone();
    other.variants[0].options = Options::from_pairs([("U", "M")]);
    other.variants[0].label = "M".to_owned();
    other.variants[0].sku = "K-2".to_owned();
    let payload = ProductEvent::updated(&product, &other).unwrap().payload();
    assert_eq!(
        payload["variants"][0]["changes"]["sku"],
        json!(["K-1", "K-2"])
    );
    assert_eq!(
        payload["variants"][0]["changes"]["options"],
        json!([[{"name": "U", "value": "S"}], [{"name": "U", "value": "M"}]])
    );
    assert_eq!(payload["variants"][0]["sku"], "K-2");
}

// ---------------------------------------------------------------------------------------------
// Daftar publik (TC-129)
// ---------------------------------------------------------------------------------------------

fn cat(name: &str) -> CategoryRef {
    CategoryRef {
        name: name.to_owned(),
        slug: name.to_lowercase(),
    }
}

#[test]
fn public_shapes_hide_internal_columns() {
    let mut world = World::new();
    let ids = world.staged_ids();
    let mut data = new_product(
        "Kaos",
        vec![
            input(Some("k-1"), &[("Ukuran", "S"), ("Warna", "Hitam")], 100),
            input(Some("k-2"), &[("Ukuran", "M"), ("Warna", "Hitam")], 200),
            VariantInput {
                active: false,
                ..input(Some("k-3"), &[("Ukuran", "L"), ("Warna", "Putih")], 300)
            },
        ],
    );
    data.images = vec![ImageRef {
        id: ids[0],
        alt: Some("depan".to_owned()),
    }];
    let product = create(&mut world, data).unwrap().product;
    assert!(is_visible(&product, true));
    assert!(!is_visible(&product, false));
    let card = public_card(&product, cat("Baju")).unwrap();
    assert_eq!((card.price_min, card.price_max), (rp(100), rp(200)));
    assert_eq!(
        card.image.as_ref().unwrap().url,
        format!("/api/v1/media/images/{}", ids[0])
    );
    let detail = public_product(&product, cat("Baju"), vec![cat("Pakaian")]).unwrap();
    assert_eq!(detail.variants.len(), 2, "varian tidak aktif tidak tampil");
    assert_eq!(
        detail
            .options
            .iter()
            .map(|o| (o.name.as_str(), o.values.clone()))
            .collect::<Vec<_>>(),
        [
            ("Ukuran", vec!["S".to_owned(), "M".to_owned()]),
            ("Warna", vec!["Hitam".to_owned()])
        ]
    );
    let json = serde_json::to_string(&detail).unwrap() + &serde_json::to_string(&card).unwrap();
    for hidden in [
        "\"active\"",
        "\"sku\"",
        "weight",
        "\"position\"",
        "created_at",
        "updated_at",
        "K-1",
    ] {
        assert!(!json.contains(hidden), "{hidden} bocor: {json}");
    }
    // Tanpa varian aktif atau produk nonaktif: tidak tampil.
    let mut inactive = product.clone();
    inactive.active = false;
    assert!(public_card(&inactive, cat("Baju")).is_none() && !is_visible(&inactive, true));
    let mut none_active = product;
    none_active
        .variants
        .iter_mut()
        .for_each(|v| v.active = false);
    assert!(
        public_product(&none_active, cat("Baju"), vec![]).is_none()
            && !is_visible(&none_active, true)
    );
}

#[test]
fn cursor_roundtrip_and_rejection() {
    let id = ProductId::new();
    for sort in [SortKey::Newest, SortKey::PriceAsc, SortKey::PriceDesc] {
        let cursor = ListCursor {
            sort,
            value: 123_456_789,
            id,
        };
        assert_eq!(
            decode_cursor(&encode_cursor(&cursor), sort).unwrap(),
            cursor
        );
    }
    let cursor = ListCursor {
        sort: SortKey::Newest,
        value: -5,
        id,
    };
    assert_eq!(
        decode_cursor(&encode_cursor(&cursor), SortKey::Newest).unwrap(),
        cursor
    );
    let text = encode_cursor(&cursor);
    assert_eq!(
        decode_cursor(&text, SortKey::PriceAsc).unwrap_err().fields[0].field,
        "cursor"
    );
    for bad in ["", "abc", "!!!", &"a".repeat(600)] {
        assert!(decode_cursor(bad, SortKey::Newest).is_err());
    }
    assert_eq!(SortKey::parse("price_desc"), Some(SortKey::PriceDesc));
    assert_eq!(SortKey::parse("x"), None);
    assert_eq!(SortKey::default(), SortKey::Newest);
}

/// Pemuat halaman murni yang meniru kueri keyset: urut, saring sesudah kursor, ambil `limit`.
fn page(
    items: &[(i64, ProductId)],
    sort: SortKey,
    limit: usize,
    after: Option<ListCursor>,
) -> (Vec<(i64, ProductId)>, Option<ListCursor>) {
    let mut sorted: Vec<(i64, ProductId)> = items.to_vec();
    sorted.sort();
    if sort != SortKey::PriceAsc {
        sorted.reverse();
    }
    let rest: Vec<(i64, ProductId)> = sorted
        .into_iter()
        .filter(|(v, id)| after.as_ref().is_none_or(|c| is_after(c, *v, *id)))
        .collect();
    let has_more = rest.len() > limit;
    let taken: Vec<(i64, ProductId)> = rest.into_iter().take(limit).collect();
    let next = has_more.then(|| {
        let (value, id) = *taken.last().unwrap();
        ListCursor { sort, value, id }
    });
    (taken, next)
}

proptest! {
    /// P8: membaca halaman demi halaman menghasilkan setiap item tepat sekali dengan urutan benar.
    #[test]
    fn p8_cursor_pagination_visits_each_item_once(
        values in proptest::collection::vec(0_i64..6, 0..40),
        limit in 1_usize..9,
        sort in prop::sample::select(vec![SortKey::Newest, SortKey::PriceAsc, SortKey::PriceDesc]),
    ) {
        let items: Vec<(i64, ProductId)> = values.iter().map(|v| (*v, ProductId::new())).collect();
        let mut seen = Vec::new();
        let mut cursor = None;
        loop {
            let (got, next) = page(&items, sort, limit, cursor);
            prop_assert!(got.len() <= limit);
            seen.extend(got);
            match next {
                Some(c) => cursor = Some(decode_cursor(&encode_cursor(&c), sort).unwrap()),
                None => break,
            }
        }
        let (expected, _) = page(&items, sort, items.len().max(1), None);
        prop_assert_eq!(seen, expected);
    }

    /// P8: masukan acak yang bukan kursor tidak pernah menyebabkan panik.
    #[test]
    fn p8_garbage_cursors_never_panic(raw in "\\PC{0,80}") {
        let _ = decode_cursor(&raw, SortKey::Newest);
    }

    /// P7: `is_visible` sama dengan konjungsi aturan.
    #[test]
    fn p7_visibility_is_the_conjunction(
        product_active in any::<bool>(),
        variant_flags in proptest::collection::vec(any::<bool>(), 1..5),
        chain in any::<bool>(),
    ) {
        let variants: Vec<Variant> = variant_flags.iter().enumerate().map(|(i, a)| variant(i, "S", 100, *a)).collect();
        let (min, max) = price_range(&variants);
        let product = Product {
            id: ProductId::new(), category_id: CategoryId::new(), name: "P".into(), slug: "p".into(),
            description: None, active: product_active, price_min: min, price_max: max, variants,
            images: Vec::new(), created_at: at(0), updated_at: at(0),
        };
        let expected = product_active && variant_flags.iter().any(|a| *a) && chain;
        prop_assert_eq!(is_visible(&product, chain), expected);
        prop_assert_eq!(public_card(&product, cat("c")).is_some(), product_active && variant_flags.iter().any(|a| *a));
        let value = sort_value(SortKey::PriceAsc, min.unwrap_or(rp(1)), at(0));
        prop_assert_eq!(value, min.map_or(1, Rupiah::value));
    }
}

#[test]
fn newest_sort_value_is_microseconds() {
    assert_eq!(
        sort_value(SortKey::Newest, rp(1), at(0)),
        1_797_840_000_000_000
    );
    let _ = OptionPair {
        name: String::new(),
        value: String::new(),
    };
}

#[test]
fn like_pattern_escapes_wildcards() {
    use super::listing::{contains_pattern, from_micros};
    assert_eq!(contains_pattern("kaos"), "%kaos%");
    assert_eq!(contains_pattern("100%_\\"), "%100\\%\\_\\\\%");
    assert_eq!(contains_pattern(""), "%%");
    let ts = from_micros(1_797_840_000_000_000).unwrap();
    assert_eq!(
        sort_value(SortKey::Newest, rp(1), ts),
        1_797_840_000_000_000
    );
    assert!(from_micros(i64::MAX).is_none());
}

#[test]
fn invalid_descriptions_and_names_are_reported_on_create_and_update() {
    let too_long = "x".repeat(5001);
    let mut world = World::new();
    let mut data = new_product("Kaos", vec![input(None, &[], 100)]);
    data.description = Some(too_long.clone());
    let ProductError::Invalid(errors) = create(&mut world, data).unwrap_err() else {
        panic!("harus Invalid");
    };
    assert!(errors.iter().any(|e| e.path == "description"), "{errors:?}");

    create(&mut world, new_product("Kaos", vec![input(None, &[], 100)])).unwrap();
    let state = world.state(Some(0), None, &[]);
    let patch = ProductPatch {
        name: Some(String::new()),
        description: Some(Some(too_long)),
        ..ProductPatch::default()
    };
    let ProductError::Invalid(errors) =
        plan_update_product(&state, patch, counter(), at(5)).unwrap_err()
    else {
        panic!("harus Invalid");
    };
    let paths: Vec<&str> = errors.iter().map(|e| e.path.as_str()).collect();
    assert!(
        paths.contains(&"name") && paths.contains(&"description"),
        "{paths:?}"
    );
}

#[test]
fn event_payload_lists_every_changed_product_and_variant_column() {
    let mut world = World::new();
    let mut data = new_product("Kaos", vec![input(Some("k-1"), &[], 100)]);
    data.description = Some("lama".to_owned());
    create(&mut world, data).unwrap();
    let other_category = world.categories[1];
    let created = world.products[0].clone();
    let state = world.state(Some(0), Some(other_category), &[]);
    let patch = ProductPatch {
        slug: Some("kaos-baru".to_owned()),
        description: Some(Some("baru".to_owned())),
        category_id: Some(other_category),
        active: Some(false),
        variants: Some(vec![VariantInput {
            id: Some(created.variants[0].id),
            weight_gram: 999,
            active: false,
            ..input(None, &[], 100)
        }]),
        ..ProductPatch::default()
    };
    let plan = plan_update_product(&state, patch, counter(), at(9)).unwrap();
    let payload = plan.event.unwrap().payload();
    assert_eq!(payload["changes"]["slug"], json!(["kaos", "kaos-baru"]));
    assert_eq!(payload["changes"]["description"], json!(["lama", "baru"]));
    assert_eq!(
        payload["changes"]["category_id"],
        json!([created.category_id.to_string(), other_category.to_string()])
    );
    assert_eq!(payload["changes"]["active"], json!([true, false]));
    let changes = &payload["variants"][0]["changes"];
    assert_eq!(changes["weight_gram"], json!([200, 999]));
    assert_eq!(changes["active"], json!([true, false]));
}

#[test]
fn delete_reports_images_only_when_there_are_some() {
    let mut world = World::new();
    create(
        &mut world,
        new_product("Polos", vec![input(None, &[], 100)]),
    )
    .unwrap();
    let plain = plan_delete_product(&world.state(Some(0), None, &[])).unwrap();
    assert!(plain.event.unwrap().payload().get("images").is_none());

    let mut world = World::new();
    let image = world.staged_ids()[0];
    let mut data = new_product("Berfoto", vec![input(None, &[], 100)]);
    data.images = vec![ImageRef {
        id: image,
        alt: None,
    }];
    create(&mut world, data).unwrap();
    let with = plan_delete_product(&world.state(Some(0), None, &[])).unwrap();
    assert_eq!(
        with.event.unwrap().payload()["images"],
        json!([[image.to_string()], []])
    );
}

#[test]
fn sort_keys_parse_their_parameter_values() {
    assert_eq!(SortKey::parse("newest"), Some(SortKey::Newest));
    assert_eq!(SortKey::parse("price_asc"), Some(SortKey::PriceAsc));
    assert_eq!(SortKey::parse("price_desc"), Some(SortKey::PriceDesc));
    assert_eq!(SortKey::parse("acak"), None);
}
