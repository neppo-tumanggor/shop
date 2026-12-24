//! SPEC-012 tugas 10: bacaan tambahan untuk komposisi ketersediaan dan daftar stok admin.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use shared_kernel::{ProductId, VariantId};
use sqlx::PgPool;

use super::products_support::{penv, product_input, variant};
use crate::domain::listing::PublicFilter;
use crate::{Options, ProductPatch, VariantInput};

fn with(price: i64, size: &str, active: bool) -> VariantInput {
    VariantInput {
        options: Options::from_pairs([("Ukuran", size)]),
        active,
        ..variant(price)
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn cards_carry_active_variant_ids_but_do_not_serialize_them(pool: PgPool) {
    let e = penv(pool);
    let category = e.category("Baju").await;
    let mut input = product_input("Kaos", category);
    input.variants = vec![
        with(10_000, "S", true),
        with(20_000, "M", false),
        with(30_000, "L", true),
    ];
    let product = e.catalog.products.create(e.actor, input).await.unwrap();
    let page = e
        .catalog
        .products
        .public_list(PublicFilter::default(), None, None, None)
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    let want: Vec<VariantId> = product
        .variants
        .iter()
        .filter(|v| v.active)
        .map(|v| v.id)
        .collect();
    assert_eq!(page.items[0].active_variant_ids, want);
    assert_eq!(want.len(), 2);
    let json = serde_json::to_value(&page.items[0]).unwrap();
    assert!(json.get("active_variant_ids").is_none());
    // Kartu dari domain (tanpa kueri) memberi hasil yang sama.
    let card = crate::public_card(&product, page.items[0].category.clone()).unwrap();
    assert_eq!(card.active_variant_ids, want);
}

#[sqlx::test(migrations = "../../migrations")]
async fn variant_briefs_and_ids_of_product(pool: PgPool) {
    let e = penv(pool);
    let category = e.category("Baju").await;
    let mut input = product_input("Kaos", category);
    input.variants = vec![with(10_000, "S", true), with(20_000, "M", false)];
    let product = e.catalog.products.create(e.actor, input).await.unwrap();
    let ids: Vec<VariantId> = product.variants.iter().map(|v| v.id).collect();
    assert_eq!(
        e.catalog
            .products
            .variant_ids_of_product(product.id)
            .await
            .unwrap(),
        ids
    );
    assert!(
        e.catalog
            .products
            .variant_ids_of_product(ProductId::new())
            .await
            .unwrap()
            .is_empty()
    );
    let mut asked = ids.clone();
    asked.push(VariantId::new());
    let briefs = e.catalog.products.variant_briefs(&asked).await.unwrap();
    assert_eq!(briefs.len(), 2);
    for brief in &briefs {
        let v = product
            .variants
            .iter()
            .find(|v| v.id == brief.variant_id)
            .unwrap();
        assert_eq!(
            (brief.product_id, brief.product_name.as_str()),
            (product.id, "Kaos")
        );
        assert_eq!(
            (brief.sku.as_str(), brief.label.as_str(), brief.active),
            (v.sku.as_str(), v.label.as_str(), v.active)
        );
    }
    // Tidak berubah setelah pembaruan tanpa varian.
    e.catalog
        .products
        .update(e.actor, product.id, ProductPatch::default())
        .await
        .unwrap();
}
