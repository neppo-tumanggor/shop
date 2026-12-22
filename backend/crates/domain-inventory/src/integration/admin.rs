//! TC-153: penyesuaian admin, ambang, daftar, dan riwayat di tingkat use case.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use shared_kernel::{OrderId, VariantId};
use sqlx::PgPool;

use super::support::{env, row};
use crate::{AdjustItem, InventoryError, StockFilter, StockStatus};

fn item(id: VariantId, delta: i64, note: Option<&str>) -> AdjustItem {
    AdjustItem {
        variant_id: id,
        delta,
        note: note.map(str::to_owned),
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn batch_adjustment_is_atomic(pool: PgPool) {
    let e = env(pool);
    let ids = e.variants(2).await;
    let out = e
        .inv
        .adjust(
            e.admin,
            vec![item(ids[1], 5, Some("Barang masuk")), item(ids[0], 3, None)],
        )
        .await
        .unwrap();
    assert_eq!(
        out.iter().map(|r| r.stock.variant_id).collect::<Vec<_>>(),
        [ids[1], ids[0]]
    );
    assert_eq!((out[0].stock.on_hand, out[1].stock.on_hand), (5, 3));
    // Satu butir gagal: tidak ada yang berubah.
    let err = e
        .inv
        .adjust(e.admin, vec![item(ids[0], 4, None), item(ids[1], -6, None)])
        .await
        .unwrap_err();
    assert!(matches!(err, InventoryError::StockBelowReserved(v) if v == [ids[1]]));
    assert_eq!(e.numbers(ids[0]).await.0, 3);
    let err = e
        .inv
        .adjust(e.admin, vec![item(ids[0], 1, None), item(ids[0], 1, None)])
        .await
        .unwrap_err();
    assert!(matches!(err, InventoryError::Validation(i) if i[0].path == "items[1].variant_id"));
    // Event StokDiubah tanpa catatan.
    let events = e.events("StokDiubah").await;
    assert_eq!(events.len(), 2);
    assert!(events.iter().all(|p| p.get("note").is_none()));
    e.assert_conserved().await;
}

#[sqlx::test(migrations = "../../migrations")]
async fn cannot_cut_stock_below_what_is_reserved(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(10).await;
    e.reserve(OrderId::new(), &[row(v, 6)]).await.unwrap();
    let err = e
        .inv
        .adjust(e.admin, vec![item(v, -5, None)])
        .await
        .unwrap_err();
    assert!(matches!(err, InventoryError::StockBelowReserved(ids) if ids == [v]));
    e.adjust(v, -4).await;
    assert_eq!(e.numbers(v).await, (6, 6, 0));
}

#[sqlx::test(migrations = "../../migrations")]
async fn threshold_changes_only_the_threshold(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(4).await; // 4 <= 5 sudah menipis, event muncul saat 0 -> 4? tidak: naik
    let events_before = e.events("StokMenipis").await.len();
    let rec = e.inv.set_threshold(v, Some(10)).await.unwrap();
    assert_eq!(
        (
            rec.stock.low_stock_threshold,
            rec.stock.effective_threshold()
        ),
        (Some(10), 10)
    );
    assert!(rec.stock.is_low());
    assert_eq!(
        e.events("StokMenipis").await.len(),
        events_before,
        "ambang saja tidak memicu"
    );
    assert_eq!(
        e.inv
            .set_threshold(v, None)
            .await
            .unwrap()
            .stock
            .low_stock_threshold,
        None
    );
    assert!(matches!(
        e.inv.set_threshold(v, Some(100_001)).await,
        Err(InventoryError::Validation(i)) if i[0].path == "low_stock_threshold"
    ));
    assert!(matches!(
        e.inv.set_threshold(VariantId::new(), None).await,
        Err(InventoryError::NotFound)
    ));
    let moves = e.inv.movements(v, None, None).await.unwrap();
    assert_eq!(moves.items.len(), 2, "hanya initial dan adjust");
}

#[sqlx::test(migrations = "../../migrations")]
async fn list_filters_orders_and_paginates(pool: PgPool) {
    let e = env(pool);
    let ids = e.variants(5).await;
    for (id, n) in ids.iter().zip([0_i64, 3, 5, 6, 20]) {
        if n != 0 {
            e.adjust(*id, n).await;
        }
    }
    let all = e
        .inv
        .list(StockFilter::default(), Some(2), None)
        .await
        .unwrap();
    assert_eq!(all.items.len(), 2);
    assert_eq!(all.items[0].stock.on_hand, 0);
    let mut seen = all
        .items
        .iter()
        .map(|r| r.stock.variant_id)
        .collect::<Vec<_>>();
    let mut cursor = all.next_cursor;
    while let Some(c) = cursor {
        let page = e
            .inv
            .list(StockFilter::default(), Some(2), Some(&c))
            .await
            .unwrap();
        seen.extend(page.items.iter().map(|r| r.stock.variant_id));
        cursor = page.next_cursor;
    }
    assert_eq!(seen, [ids[0], ids[1], ids[2], ids[3], ids[4]]);
    let low = e
        .inv
        .list(
            StockFilter {
                status: Some(StockStatus::Low),
                ..Default::default()
            },
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(low.items.len(), 3, "0, 3, 5 pada atau di bawah 5");
    let out = e
        .inv
        .list(
            StockFilter {
                status: Some(StockStatus::Out),
                ..Default::default()
            },
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(out.items.len(), 1);
    let some = e
        .inv
        .list(
            StockFilter {
                variant_ids: Some(vec![ids[4], ids[3]]),
                ..Default::default()
            },
            None,
            None,
        )
        .await
        .unwrap();
    assert_eq!(some.items.len(), 2);
    let none = e
        .inv
        .list(
            StockFilter {
                variant_ids: Some(vec![]),
                ..Default::default()
            },
            None,
            None,
        )
        .await
        .unwrap();
    assert!(none.items.is_empty() && none.next_cursor.is_none());
    for (limit, cursor) in [
        (Some(0), None),
        (Some(101), None),
        (None, Some("bukan-kursor")),
        (None, Some("YWJjfA")),
    ] {
        assert!(matches!(
            e.inv.list(StockFilter::default(), limit, cursor).await,
            Err(InventoryError::Validation(_))
        ));
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn movements_page_newest_first_with_a_stable_cursor(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(0).await;
    for i in 1..=5 {
        e.clock.advance(time::Duration::seconds(1));
        e.adjust(v, i).await;
    }
    let first = e.inv.movements(v, Some(2), None).await.unwrap();
    assert_eq!(
        first
            .items
            .iter()
            .map(|m| m.movement.delta_on_hand)
            .collect::<Vec<_>>(),
        [5, 4]
    );
    let second = e
        .inv
        .movements(v, Some(2), first.next_cursor.as_deref())
        .await
        .unwrap();
    assert_eq!(
        second
            .items
            .iter()
            .map(|m| m.movement.delta_on_hand)
            .collect::<Vec<_>>(),
        [3, 2]
    );
    let third = e
        .inv
        .movements(v, Some(2), second.next_cursor.as_deref())
        .await
        .unwrap();
    assert_eq!(third.items.len(), 2);
    assert!(third.next_cursor.is_none());
    for (limit, cursor) in [
        (Some(0), None),
        (Some(201), None),
        (None, Some("?")),
        (None, Some("YWJjfA")),
    ] {
        assert!(matches!(
            e.inv.movements(v, limit, cursor).await,
            Err(InventoryError::Validation(_))
        ));
    }
    let huge = shared_kernel::Cursor::new(i64::MAX.to_string(), uuid::Uuid::nil()).encode();
    assert!(matches!(
        e.inv.movements(v, None, Some(&huge)).await,
        Err(InventoryError::Validation(_))
    ));
}

#[sqlx::test(migrations = "../../migrations")]
async fn bad_cursors_and_debug_output_are_handled(pool: PgPool) {
    let e = env(pool);
    let v = e.variant_with(1).await;
    assert_eq!(format!("{:?}", e.inv), "Inventory(..)");
    // Kursor sah secara bentuk tetapi kunci urutnya bukan angka.
    let text = shared_kernel::Cursor::new("bukan-angka", uuid::Uuid::nil()).encode();
    for bad in ["###", text.as_str()] {
        match e.inv.list(StockFilter::default(), None, Some(bad)).await {
            Err(InventoryError::Validation(i)) => assert_eq!(i[0].path, "cursor"),
            other => unreachable!("{other:?}"),
        }
        match e.inv.movements(v, None, Some(bad)).await {
            Err(InventoryError::Validation(i)) => assert_eq!(i[0].path, "cursor"),
            other => unreachable!("{other:?}"),
        }
    }
}
