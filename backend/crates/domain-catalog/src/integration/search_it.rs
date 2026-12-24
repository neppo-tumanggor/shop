//! TC-163, TC-164: pencarian dan filter harga dibanding model rujukan, paginasi lengkap (P1, P2).
//!
//! Satu data uji (produk beragam, termasuk `%`, `_`, `\`, huruf besar, kategori nonaktif, varian
//! nonaktif) diisi sekali; sesudah itu ratusan kueri acak dibandingkan dengan model di memori yang
//! tidak berbagi kode dengan SQL.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use proptest::prelude::*;
use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
use shared_kernel::{CategoryId, Rupiah};
use sqlx::PgPool;
use time::Duration;

use super::products_support::{PEnv, penv, product_input, variant};
use crate::domain::listing::PublicFilter;
use crate::domain::search::{SearchQuery, normalize_text, relevance};
use crate::{CategoryPatch, NewCategory, Options, ProductPatch, VariantInput};

/// Satu produk dalam model rujukan.
#[derive(Debug, Clone)]
struct Model {
    id: uuid::Uuid,
    name: String,
    slug: String,
    category: String,
    parent: Option<String>,
    visible: bool,
    created_micros: i64,
    price_min: i64,
    /// Harga varian aktif.
    prices: Vec<i64>,
}

const NAMES: &[&str] = &[
    "Kaos Polos Putih",
    "Kaos Batik Solo",
    "KAOS HITAM",
    "Topi 100% Katun",
    "Topi_Baseball",
    "Tas Ransel",
    "Tas \\ Punggung",
    "Sabuk Kulit",
    "Jaket Katun",
    "Batik Tulis Kaos",
    "Celana Panjang",
    "Polos",
    "Diskon_Besar Kaos",
    "ＫＡＯＳ Lebar",
];

async fn category(e: &PEnv, name: &str, parent: Option<CategoryId>, active: bool) -> CategoryId {
    e.catalog
        .categories
        .create(
            e.actor,
            NewCategory {
                name: name.to_owned(),
                slug: None,
                description: None,
                parent_id: parent,
                active,
            },
        )
        .await
        .unwrap()
        .category
        .id
}

#[allow(clippy::too_many_lines)]
async fn seed(e: &PEnv) -> Vec<Model> {
    let pakaian = category(e, "Pakaian", None, true).await;
    let kaos = category(e, "Kaos Anak", Some(pakaian), true).await;
    let aksesori = category(e, "Aksesori", None, true).await;
    let arsip = category(e, "Arsip", None, true).await;
    // (id, nama, induk) untuk model; "Arsip" dinonaktifkan sesudah produk dibuat.
    let cats = [
        (pakaian, "Pakaian", None),
        (kaos, "Kaos Anak", Some("Pakaian")),
        (aksesori, "Aksesori", None),
        (arsip, "Arsip", None),
    ];
    let prices = [10_000_i64, 25_000, 50_000, 100_000, 100_000];
    let mut models = Vec::new();
    let mut seed = 7_u64;
    let mut next = move |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    for i in 0..36_usize {
        let name = format!("{} {}", NAMES[i % NAMES.len()], i / NAMES.len());
        let (cat_id, cat_name, parent) = cats[usize::try_from(next(4)).unwrap()];
        let count = usize::try_from(next(3)).unwrap() + 1;
        let mut variants: Vec<VariantInput> = Vec::new();
        let mut active_prices = Vec::new();
        for v in 0..count {
            let price = prices[usize::try_from(next(5)).unwrap()];
            let active = v == 0 || next(4) != 0;
            let mut input = variant(price);
            input.options = Options::from_pairs([("Varian", format!("v{v}"))]);
            input.active = active;
            if active {
                active_prices.push(price);
            }
            variants.push(input);
        }
        let mut input = product_input(&name, cat_id);
        input.variants = variants;
        input.active = next(8) != 0;
        let product = e.catalog.products.create(e.actor, input).await.unwrap();
        // Waktu sama untuk sebagian produk agar pemutus seri `id` ikut terguji.
        if next(3) != 0 {
            e.clock.advance(Duration::seconds(1));
        }
        models.push(Model {
            id: product.id.as_uuid(),
            name,
            slug: product.slug.clone(),
            category: cat_name.to_owned(),
            parent: parent.map(str::to_owned),
            visible: product.active,
            created_micros: i64::try_from(product.created_at.unix_timestamp_nanos() / 1000)
                .unwrap(),
            price_min: product.price_min.map_or(0, Rupiah::value),
            prices: active_prices,
        });
    }
    // Kategori "Arsip" nonaktif: produknya tidak tampil.
    let patch = CategoryPatch {
        active: Some(false),
        ..CategoryPatch::default()
    };
    e.catalog
        .categories
        .update(e.actor, arsip, patch)
        .await
        .unwrap();
    for m in &mut models {
        if m.category == "Arsip" {
            m.visible = false;
        }
    }
    // Satu produk dinonaktifkan seluruh variannya lewat pembaruan: tidak tampil (tanpa varian aktif).
    let victim = models.iter().find(|m| m.visible).unwrap().clone();
    let id = shared_kernel::ProductId::from_uuid(victim.id);
    let old = e.catalog.products.get(id).await.unwrap();
    let mut variants: Vec<VariantInput> = Vec::new();
    for v in &old.variants {
        let mut input = variant(v.price.value());
        input.id = Some(v.id);
        input.sku = Some(v.sku.clone());
        input.options = v.options.clone();
        input.active = false;
        variants.push(input);
    }
    e.catalog
        .products
        .update(
            e.actor,
            id,
            ProductPatch {
                variants: Some(variants),
                ..ProductPatch::default()
            },
        )
        .await
        .unwrap();
    for m in &mut models {
        if m.id == victim.id {
            m.visible = false;
        }
    }
    models
}

#[derive(Debug, Clone)]
struct Case {
    q: String,
    category: Option<&'static str>,
    min: Option<i64>,
    max: Option<i64>,
    sort: &'static str,
    limit: u16,
}

fn case_strategy() -> impl Strategy<Value = Case> {
    let words = prop::sample::select(vec![
        "kaos",
        "KAOS",
        "pol",
        "batik",
        "katun",
        "100%",
        "%",
        "_",
        "\\",
        "topi",
        "tas",
        "anak",
        "pakaian",
        "aksesori",
        "arsip",
        "ransel",
        "lebar",
        "xyz",
        "kaos polos",
        "polos kaos",
        "topi_",
        "100",
        "ｋａｏｓ",
        "Kaos  Batik",
        "0",
    ]);
    (
        prop::collection::vec(words, 1..3),
        prop::option::of(prop::sample::select(vec![
            "pakaian",
            "kaos-anak",
            "aksesori",
            "arsip",
        ])),
        prop::option::of(prop::sample::select(vec![
            0_i64, 10_000, 25_000, 50_000, 100_000, 200_000,
        ])),
        prop::option::of(prop::sample::select(vec![
            0_i64, 10_000, 25_000, 50_000, 100_000, 200_000,
        ])),
        prop::sample::select(vec!["relevance", "newest", "price_asc", "price_desc"]),
        1_u16..8,
    )
        .prop_map(|(words, category, min, max, sort, limit)| Case {
            q: words.join(" "),
            category,
            min,
            max,
            sort,
            limit,
        })
}

/// Hasil menurut model rujukan, sudah terurut.
fn expected(models: &[Model], c: &Case, query: &SearchQuery) -> Vec<uuid::Uuid> {
    let mut rows: Vec<(&Model, u8)> = models
        .iter()
        .filter(|m| m.visible)
        .filter(|m| {
            let parent_slug = m.parent.as_deref().map(slug_of);
            c.category.is_none_or(|slug| {
                slug == slug_of(&m.category) || Some(slug) == parent_slug.as_deref()
            })
        })
        .filter(|m| {
            let haystack = normalize_text(&format!(
                "{} {} {}",
                m.name,
                m.category,
                m.parent.as_deref().unwrap_or("")
            ));
            query.words().iter().all(|w| haystack.contains(w.as_str()))
        })
        .filter(|m| {
            (c.min.is_none() && c.max.is_none())
                || m.prices
                    .iter()
                    .any(|p| c.min.is_none_or(|lo| *p >= lo) && c.max.is_none_or(|hi| *p <= hi))
        })
        .map(|m| (m, relevance(&m.name, query)))
        .collect();
    match c.sort {
        "relevance" => rows.sort_by_key(|r| std::cmp::Reverse((r.1, r.0.created_micros, r.0.id))),
        "newest" => rows.sort_by_key(|r| std::cmp::Reverse((r.0.created_micros, r.0.id))),
        "price_asc" => rows.sort_by_key(|r| (r.0.price_min, r.0.id)),
        _ => rows.sort_by_key(|r| std::cmp::Reverse((r.0.price_min, r.0.id))),
    }
    rows.into_iter().map(|(m, _)| m.id).collect()
}

fn slug_of(name: &str) -> String {
    crate::slugify(name)
}

/// Mengambil semua halaman satu per satu; memastikan tiap halaman tidak melebihi `limit`.
async fn collect_pages(e: &PEnv, c: &Case, filter: &PublicFilter, search: bool) -> Vec<uuid::Uuid> {
    let mut out = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let page = if search {
            e.catalog
                .products
                .search(
                    &c.q,
                    filter.clone(),
                    Some(c.sort),
                    Some(c.limit),
                    cursor.as_deref(),
                )
                .await
                .unwrap()
        } else {
            e.catalog
                .products
                .public_list(
                    filter.clone(),
                    Some(c.sort),
                    Some(c.limit),
                    cursor.as_deref(),
                )
                .await
                .unwrap()
        };
        assert!(page.items.len() <= usize::from(c.limit));
        out.extend(page.items.iter().map(|i| i.id.as_uuid()));
        match page.next_cursor {
            Some(next) => {
                assert_eq!(
                    page.items.len(),
                    usize::from(c.limit),
                    "halaman penuh bila ada lanjutan"
                );
                cursor = Some(next);
            }
            None => return out,
        }
        assert!(out.len() < 500, "paginasi tidak berhenti");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc163_tc164_search_and_pagination_match_the_reference_model(pool: PgPool) {
    let e = penv(pool);
    let models = seed(&e).await;
    assert!(
        models.iter().filter(|m| m.visible).count() > 10,
        "data uji terlalu sedikit"
    );
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::from_seed(RngAlgorithm::ChaCha, &[7; 32]),
    );
    let strategy = case_strategy();
    let mut non_empty = 0;
    for _ in 0..250 {
        let mut case = strategy.new_tree(&mut runner).unwrap().current();
        if let (Some(lo), Some(hi)) = (case.min, case.max)
            && lo > hi
        {
            // Rentang terbalik ditolak pada kolom `price_min` (R4.2).
            let filter = PublicFilter {
                price_min: case.min,
                price_max: case.max,
                ..PublicFilter::default()
            };
            let err = e
                .catalog
                .products
                .search("kaos", filter, None, None, None)
                .await
                .unwrap_err();
            assert_eq!(err.field_errors()[0].field, "price_min");
            std::mem::swap(&mut case.min, &mut case.max);
        }
        let filter = PublicFilter {
            category: case.category.map(str::to_owned),
            price_min: case.min,
            price_max: case.max,
        };
        let result = if let Ok(query) = SearchQuery::parse(&case.q) {
            let want = expected(&models, &case, &query);
            let got = collect_pages(&e, &case, &filter, true).await;
            assert_eq!(got, want, "pencarian {case:?}");
            want.len()
        } else {
            // Kata kunci tidak sah ditolak sebagai kesalahan `q`.
            let err = e
                .catalog
                .products
                .search(&case.q, filter.clone(), None, None, None)
                .await
                .unwrap_err();
            assert_eq!(err.field_errors()[0].field, "q");
            0
        };
        non_empty += usize::from(result > 0);
    }
    assert!(
        non_empty > 40,
        "terlalu sedikit kasus dengan hasil: {non_empty}"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn tc164_list_with_price_filter_paginates_without_gaps(pool: PgPool) {
    let e = penv(pool);
    let models = seed(&e).await;
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::from_seed(RngAlgorithm::ChaCha, &[9; 32]),
    );
    let strategy = case_strategy();
    for _ in 0..120 {
        let mut case = strategy.new_tree(&mut runner).unwrap().current();
        if case.sort == "relevance" {
            case.sort = "newest";
        }
        if let (Some(lo), Some(hi)) = (case.min, case.max)
            && lo > hi
        {
            std::mem::swap(&mut case.min, &mut case.max);
        }
        let filter = PublicFilter {
            category: case.category.map(str::to_owned),
            price_min: case.min,
            price_max: case.max,
        };
        let probe = case;
        let want = {
            let mut rows: Vec<&Model> = models
                .iter()
                .filter(|m| m.visible)
                .filter(|m| {
                    let parent_slug = m.parent.as_deref().map(slug_of);
                    probe.category.is_none_or(|slug| {
                        slug == slug_of(&m.category) || Some(slug) == parent_slug.as_deref()
                    })
                })
                .filter(|m| {
                    (probe.min.is_none() && probe.max.is_none())
                        || m.prices.iter().any(|p| {
                            probe.min.is_none_or(|lo| *p >= lo)
                                && probe.max.is_none_or(|hi| *p <= hi)
                        })
                })
                .collect();
            match probe.sort {
                "newest" => rows.sort_by_key(|m| std::cmp::Reverse((m.created_micros, m.id))),
                "price_asc" => rows.sort_by_key(|m| (m.price_min, m.id)),
                _ => rows.sort_by_key(|m| std::cmp::Reverse((m.price_min, m.id))),
            }
            rows.into_iter().map(|m| m.id).collect::<Vec<_>>()
        };
        let got = collect_pages(&e, &probe, &filter, false).await;
        assert_eq!(got, want, "daftar {probe:?}");
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn renaming_a_category_applies_to_search_immediately(pool: PgPool) {
    let e = penv(pool);
    let cat = e.category("Sepatu").await;
    e.product("Model A", cat).await;
    let found = |q: &'static str| {
        let e = &e;
        async move {
            e.catalog
                .products
                .search(q, PublicFilter::default(), None, None, None)
                .await
                .unwrap()
                .items
                .len()
        }
    };
    assert_eq!(found("sepatu").await, 1);
    let patch = CategoryPatch {
        name: Some("Sandal".to_owned()),
        ..CategoryPatch::default()
    };
    e.catalog
        .categories
        .update(e.actor, cat, patch)
        .await
        .unwrap();
    assert_eq!(found("sepatu").await, 0);
    assert_eq!(found("sandal").await, 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn suggestions_and_sitemap_follow_visibility(pool: PgPool) {
    let e = penv(pool);
    let models = seed(&e).await;
    let s = e.catalog.products.suggest("kaos").await.unwrap();
    assert!(s.products.len() <= 6);
    assert!(s.categories.len() <= 3);
    assert!(s.categories.iter().any(|c| c.slug == "kaos-anak"));
    // Setiap saran produk adalah produk tampil yang cocok.
    for p in &s.products {
        let m = models.iter().find(|m| m.slug == p.slug).unwrap();
        assert!(m.visible);
    }
    // Kategori nonaktif tidak disarankan.
    let none = e.catalog.products.suggest("arsip").await.unwrap();
    assert!(none.categories.is_empty());
    assert!(e.catalog.products.suggest("a").await.is_err());
    let sitemap = e.catalog.products.sitemap().await.unwrap();
    let mut want: Vec<&str> = models
        .iter()
        .filter(|m| m.visible)
        .map(|m| m.slug.as_str())
        .collect();
    let mut got: Vec<&str> = sitemap.products.iter().map(String::as_str).collect();
    want.sort_unstable();
    got.sort_unstable();
    assert_eq!(got, want);
    assert!(sitemap.categories.contains(&"pakaian".to_owned()));
    assert!(!sitemap.categories.contains(&"arsip".to_owned()));
}
