//! TC-150 dan TC-151: persaingan stok tanpa oversell dan tanpa deadlock.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use domain_catalog::{VariantLifecycle, VariantLifecycleError};
use shared_kernel::OrderId;
use sqlx::PgPool;
use tokio::task::JoinSet;

use super::support::{Env, env, row};
use crate::{AdjustItem, InventoryError};

fn shared(e: &Env) -> (PgPool, crate::Inventory) {
    (e.pool.clone(), e.inv.clone())
}

/// TC-009 di tingkat inventori: berebut stok terakhir, dan N lebih kecil dari stok.
#[sqlx::test(migrations = "../../migrations")]
async fn tc150_only_as_many_reservations_succeed_as_there_is_stock(pool: PgPool) {
    for (stock, contenders) in [(1_i64, 20_usize), (7, 20), (30, 12)] {
        let e = env(pool.clone());
        let v = e.variant_with(stock).await;
        let mut tasks = JoinSet::new();
        for _ in 0..contenders {
            let (pool, inv) = shared(&e);
            tasks.spawn(async move {
                let mut tx = pool.begin().await.unwrap();
                let result = inv.reserve(&mut tx, OrderId::new(), &[row(v, 1)]).await;
                if result.is_ok() {
                    tx.commit().await.unwrap();
                }
                result
            });
        }
        let mut won = 0_i64;
        while let Some(done) = tasks.join_next().await {
            match done.unwrap() {
                Ok(()) => won += 1,
                Err(InventoryError::InsufficientStock(_)) => {}
                Err(other) => unreachable!("{other:?}"),
            }
        }
        let expected = stock.min(i64::try_from(contenders).unwrap());
        assert_eq!(won, expected);
        let (on_hand, reserved, available) = e.numbers(v).await;
        assert_eq!(i64::from(on_hand), stock);
        assert_eq!(i64::from(reserved), won);
        assert_eq!(i64::from(available), stock - won);
        e.assert_conserved().await;
    }
}

/// P13: pesanan multi-varian dengan urutan varian berlawanan tidak deadlock.
#[sqlx::test(migrations = "../../migrations")]
async fn tc151_opposite_variant_orders_never_deadlock(pool: PgPool) {
    let e = env(pool);
    let ids = e.variants(4).await;
    for id in &ids {
        e.adjust(*id, 25).await;
    }
    let mut tasks = JoinSet::new();
    for n in 0..24_usize {
        let (pool, inv) = shared(&e);
        let mut items: Vec<_> = ids.iter().map(|id| row(*id, 1)).collect();
        if n % 2 == 1 {
            items.reverse();
        }
        tasks.spawn(async move {
            let mut tx = pool.begin().await.unwrap();
            let result = inv.reserve(&mut tx, OrderId::new(), &items).await;
            if result.is_ok() {
                tx.commit().await.unwrap();
            }
            result
        });
    }
    let mut won = 0_u32;
    while let Some(done) = tasks.join_next().await {
        match done.unwrap() {
            Ok(()) => won += 1,
            Err(InventoryError::InsufficientStock(_)) => {}
            Err(other) => unreachable!("tidak boleh ada kegagalan lain: {other:?}"),
        }
    }
    assert_eq!(won, 24, "stok cukup untuk semua pesanan");
    for id in &ids {
        assert_eq!(e.numbers(*id).await, (25, 24, 1));
    }
    e.assert_conserved().await;
}

/// Reservasi serentak dengan penyesuaian dan pelepasan: tidak ada pembaruan hilang.
#[sqlx::test(migrations = "../../migrations")]
async fn tc151_reserve_races_adjust_and_release_without_losing_updates(pool: PgPool) {
    let e = env(pool);
    let ids = e.variants(3).await;
    for id in &ids {
        e.adjust(*id, 40).await;
    }
    let held: Vec<OrderId> = (0..3).map(|_| OrderId::new()).collect();
    for order in &held {
        e.reserve(
            *order,
            &ids.iter().map(|id| row(*id, 2)).collect::<Vec<_>>(),
        )
        .await
        .unwrap();
    }
    let mut tasks = JoinSet::new();
    for n in 0..30_usize {
        let (pool, inv) = shared(&e);
        let ids = ids.clone();
        let admin = e.admin;
        let held = held.clone();
        tasks.spawn(async move {
            match n % 3 {
                0 => {
                    let mut tx = pool.begin().await.unwrap();
                    let mut items: Vec<_> = ids.iter().map(|id| row(*id, 1)).collect();
                    if n % 2 == 0 {
                        items.reverse();
                    }
                    let r = inv.reserve(&mut tx, OrderId::new(), &items).await;
                    if r.is_ok() {
                        tx.commit().await.unwrap();
                    }
                    r
                }
                1 => inv
                    .adjust(
                        admin,
                        ids.iter()
                            .rev()
                            .map(|id| AdjustItem {
                                variant_id: *id,
                                delta: 1,
                                note: None,
                            })
                            .collect(),
                    )
                    .await
                    .map(|_| ()),
                _ => {
                    let mut tx = pool.begin().await.unwrap();
                    let r = inv.release_reservation(&mut tx, held[n / 3 % 3]).await;
                    if r.is_ok() {
                        tx.commit().await.unwrap();
                    }
                    r
                }
            }
        });
    }
    while let Some(done) = tasks.join_next().await {
        done.unwrap().unwrap();
    }
    // 10 penyesuaian +1, 10 reservasi 1, 3 pelepasan (idempoten, 2 satuan per varian).
    for id in &ids {
        assert_eq!(e.numbers(*id).await, (50, 10, 40));
    }
    e.assert_conserved().await;
}

/// R10.5: `reserve` berpacu dengan penghapusan varian; hasilnya salah satu dari dua urutan serial.
#[sqlx::test(migrations = "../../migrations")]
async fn tc151_reserve_races_variant_removal(pool: PgPool) {
    for _ in 0..8 {
        let e = env(pool.clone());
        let v = e.variant_with(5).await;
        let (p1, i1) = shared(&e);
        let (p2, i2) = shared(&e);
        let reserve = async {
            let mut tx = p1.begin().await.unwrap();
            let r = i1.reserve(&mut tx, OrderId::new(), &[row(v, 1)]).await;
            if r.is_ok() {
                tx.commit().await.unwrap();
            }
            r
        };
        let remove = async {
            let mut tx = p2.begin().await.unwrap();
            let r = i2.variants_removing(&mut tx, &[v]).await;
            if r.is_ok() {
                tx.commit().await.unwrap();
            }
            r
        };
        match tokio::join!(reserve, remove) {
            (Ok(()), Err(VariantLifecycleError::InUse(ids))) => assert_eq!(ids, [v]),
            (Err(InventoryError::InsufficientStock(s)), Ok(())) => assert_eq!(s[0].available, 0),
            (Ok(()), Ok(())) => {
                // Penghapusan menang atas reservasi hanya bila reservasi dibuat lebih dulu dan
                // sudah dilepas; di sini tidak mungkin.
                unreachable!("reserve dan hapus tidak boleh sama-sama berhasil");
            }
            other => unreachable!("{other:?}"),
        }
    }
}

/// TC-161: pengukuran ringan, 50 transaksi serentak yang masing-masing menahan 10 baris.
/// Batas di sini sengaja longgar (anti-regresi besar); angka p95 dicetak untuk dilaporkan di PR.
#[sqlx::test(migrations = "../../migrations")]
async fn tc161_fifty_concurrent_reserves_of_ten_rows_stay_fast(pool: PgPool) {
    let e = env(pool);
    let ids = e.variants(10).await;
    for id in &ids {
        e.adjust(*id, 1_000).await;
    }
    let mut tasks = JoinSet::new();
    for _ in 0..50 {
        let (pool, inv) = shared(&e);
        let items: Vec<_> = ids.iter().map(|id| row(*id, 1)).collect();
        tasks.spawn(async move {
            let started = std::time::Instant::now();
            let mut tx = pool.begin().await.unwrap();
            inv.reserve(&mut tx, OrderId::new(), &items).await.unwrap();
            tx.commit().await.unwrap();
            started.elapsed()
        });
    }
    let mut times = Vec::new();
    while let Some(done) = tasks.join_next().await {
        times.push(done.unwrap());
    }
    times.sort_unstable();
    let p95 = times[times.len() * 95 / 100 - 1];
    println!("TC-161 p95 = {} ms", p95.as_millis());
    assert!(
        p95 < std::time::Duration::from_secs(2),
        "p95 terlalu lambat: {p95:?}"
    );
    e.assert_conserved().await;
}
