//! Uji unit dan properti fungsi murni (SPEC-012 P2, P3, P8, P9, P10, P12; TC-146, TC-149).
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use proptest::prelude::*;
use shared_kernel::{AdminUserId, ManualClock, OrderId, VariantId};
use uuid::Uuid;

use super::events::{low_stock_event, stock_changed_event};
use super::movement::MovementKind;
use super::quantity::{FieldIssue, MAX_ON_HAND, Quantity};
use super::reservation::{
    Reservation, ReservationError, ReservationStatus, Transition, plan_commit, plan_release,
    plan_restock,
};
use super::reserve_plan::{ReserveError, ReserveItem, Shortage, merge_items, plan_reserve};
use super::stock::{
    AdjustError, AdjustItem, Stock, crossed_low, lock_order, low_stock_between, plan_adjust,
    plan_remove, validate_threshold,
};

fn vid(i: u128) -> VariantId {
    VariantId::from_uuid(Uuid::from_u128(i + 1))
}

fn stock(i: u128, on_hand: u32, reserved: u32) -> Stock {
    Stock {
        variant_id: vid(i),
        on_hand,
        reserved,
        low_stock_threshold: None,
    }
}

fn q(n: u32) -> Quantity {
    Quantity::new(n).unwrap()
}

fn adjust(i: u128, delta: i64) -> AdjustItem {
    AdjustItem {
        variant_id: vid(i),
        delta,
        note: None,
    }
}

#[test]
fn quantity_accepts_one_to_one_thousand_only() {
    assert_eq!(Quantity::new(0), Err("OUT_OF_RANGE"));
    assert_eq!(Quantity::new(1).unwrap().get(), 1);
    assert_eq!(Quantity::new(1_000).unwrap().get(), 1_000);
    assert_eq!(Quantity::new(1_001), Err("OUT_OF_RANGE"));
}

#[test]
fn stock_derived_values_and_thresholds() {
    let mut s = stock(0, 10, 4);
    assert_eq!(s.available(), 6);
    assert_eq!(s.effective_threshold(), 5);
    assert!(!s.is_low());
    s.reserved = 5;
    assert!(s.is_low(), "tepat pada batas dianggap menipis");
    s.low_stock_threshold = Some(0);
    assert_eq!(s.effective_threshold(), 0);
    assert!(!s.is_low());
    s.low_stock_threshold = Some(9);
    assert!(s.is_low());
    assert_eq!(
        stock(0, 1, 5).available(),
        0,
        "data rusak tidak membuat underflow"
    );
}

#[test]
fn crossed_low_requires_a_strict_downward_crossing() {
    assert!(crossed_low(6, 5, 5));
    assert!(crossed_low(6, 0, 5));
    assert!(!crossed_low(5, 4, 5), "sudah pada batas sebelumnya");
    assert!(!crossed_low(4, 9, 5));
    assert!(!crossed_low(9, 6, 5));
    assert!(!crossed_low(6, 6, 5));
}

#[test]
fn low_stock_between_reports_the_after_values() {
    let before = stock(0, 10, 0);
    let after = Stock {
        reserved: 7,
        ..before.clone()
    };
    let low = low_stock_between(&before, &after).unwrap();
    assert_eq!(
        (low.available, low.threshold, low.variant_id),
        (3, 5, vid(0))
    );
    assert!(low_stock_between(&after, &before).is_none());
}

#[test]
fn threshold_validation() {
    assert_eq!(validate_threshold(None), Ok(None));
    assert_eq!(validate_threshold(Some(0)), Ok(Some(0)));
    assert_eq!(validate_threshold(Some(100_000)), Ok(Some(100_000)));
    assert_eq!(validate_threshold(Some(100_001)), Err("OUT_OF_RANGE"));
}

#[test]
fn enums_round_trip_through_their_text_form() {
    for kind in [
        MovementKind::Initial,
        MovementKind::Adjust,
        MovementKind::Reserve,
        MovementKind::Release,
        MovementKind::Commit,
        MovementKind::Restock,
        MovementKind::Removed,
    ] {
        assert_eq!(MovementKind::parse(kind.as_str()), Some(kind));
    }
    assert_eq!(MovementKind::parse("x"), None);
    for status in [
        ReservationStatus::Reserved,
        ReservationStatus::Committed,
        ReservationStatus::Released,
        ReservationStatus::Restocked,
    ] {
        assert_eq!(ReservationStatus::parse(status.as_str()), Some(status));
    }
    assert_eq!(ReservationStatus::parse("x"), None);
    assert_eq!(
        Transition::Commit.from_status(),
        ReservationStatus::Reserved
    );
    assert_eq!(
        Transition::Release.from_status(),
        ReservationStatus::Reserved
    );
    assert_eq!(
        Transition::Restock.from_status(),
        ReservationStatus::Committed
    );
    assert_eq!(Transition::Commit.to_status(), ReservationStatus::Committed);
    assert_eq!(Transition::Release.to_status(), ReservationStatus::Released);
    assert_eq!(
        Transition::Restock.to_status(),
        ReservationStatus::Restocked
    );
}

proptest! {
    /// P10: urutan kunci unik, naik, dan permutasi masukan.
    #[test]
    fn lock_order_is_unique_ascending_and_order_independent(
        raw in prop::collection::vec(0u128..12, 0..30), seed in any::<u64>()
    ) {
        let ids: Vec<VariantId> = raw.iter().map(|i| vid(*i)).collect();
        let ordered = lock_order(&ids);
        prop_assert!(ordered.windows(2).all(|w| w[0] < w[1]));
        let mut want: Vec<VariantId> = ids.clone();
        want.sort_unstable();
        want.dedup();
        prop_assert_eq!(&ordered, &want);
        let mut shuffled = ids;
        let len = shuffled.len().max(1);
        shuffled.rotate_left(usize::try_from(seed).unwrap_or(0) % len);
        shuffled.reverse();
        prop_assert_eq!(lock_order(&shuffled), ordered);
    }

    /// P3: penggabungan tidak bergantung pada urutan dan menjumlahkan varian sama.
    #[test]
    fn merge_items_sums_and_ignores_order(
        rows in prop::collection::vec((0u128..4, 1u32..300), 1..8)
    ) {
        let items: Vec<ReserveItem> = rows.iter().map(|(v, n)| ReserveItem { variant_id: vid(*v), quantity: *n }).collect();
        let mut reversed = items.clone();
        reversed.reverse();
        let merged = merge_items(&items);
        // Pada sukses hasilnya tak bergantung urutan; pada galat hanya indeks baris yang boleh beda.
        let other = merge_items(&reversed);
        prop_assert_eq!(merged.is_ok(), other.is_ok());
        if merged.is_ok() {
            prop_assert_eq!(&merged, &other);
        }
        let mut sums = std::collections::BTreeMap::new();
        for (v, n) in &rows {
            *sums.entry(vid(*v)).or_insert(0u32) += n;
        }
        match merged {
            Ok(list) => {
                prop_assert_eq!(list.len(), sums.len());
                for (id, quantity) in list {
                    prop_assert_eq!(sums[&id], quantity.get());
                }
            }
            Err(issues) => {
                prop_assert!(sums.values().any(|n| *n > 1_000));
                prop_assert!(issues.iter().all(|i| i.code == "OUT_OF_RANGE"));
            }
        }
    }

    /// P3: `[(v,a),(v,b)]` setara `[(v,a+b)]` bagi `plan_reserve`.
    #[test]
    fn splitting_a_row_is_equivalent_to_one_summed_row(a in 1u32..400, b in 1u32..400, avail in 0u32..900) {
        let stocks = [stock(0, avail, 0)];
        let order = OrderId::new();
        let split = merge_items(&[
            ReserveItem { variant_id: vid(0), quantity: a },
            ReserveItem { variant_id: vid(0), quantity: b },
        ]).unwrap();
        let whole = merge_items(&[ReserveItem { variant_id: vid(0), quantity: a + b }]).unwrap();
        prop_assert_eq!(
            plan_reserve(&stocks, &[], order, &split),
            plan_reserve(&stocks, &[], order, &whole)
        );
    }

    /// P2: sukses ⇔ semua cukup; kegagalan memuat tepat himpunan yang kurang.
    #[test]
    fn reserve_is_all_or_nothing_with_every_shortage_reported(
        avail in prop::collection::vec(0u32..12, 3),
        want in prop::collection::vec(1u32..12, 3),
    ) {
        let stocks: Vec<Stock> = avail.iter().enumerate().map(|(i, a)| stock(i as u128, *a, 0)).collect();
        let items: Vec<(VariantId, Quantity)> = want.iter().enumerate().map(|(i, n)| (vid(i as u128), q(*n))).collect();
        let result = plan_reserve(&stocks, &[], OrderId::new(), &items);
        let expected: Vec<Shortage> = (0..3)
            .filter(|i| want[*i] > avail[*i])
            .map(|i| Shortage { variant_id: vid(i as u128), requested: want[i], available: avail[i] })
            .collect();
        match result {
            Ok(plan) => {
                prop_assert!(expected.is_empty());
                prop_assert_eq!(plan.reservations.len(), 3);
                prop_assert_eq!(plan.movements.len(), 3);
            }
            Err(ReserveError::InsufficientStock(got)) => prop_assert_eq!(got, expected),
            Err(other) => prop_assert!(false, "{other:?}"),
        }
    }

    /// P8: penyesuaian atomik dan indeks kesalahan benar.
    #[test]
    fn adjust_is_atomic_and_points_at_the_failing_item(
        deltas in prop::collection::vec(-30i64..30, 1..5),
        on_hand in 0u32..20, reserved_part in 0u32..20,
    ) {
        let reserved = reserved_part.min(on_hand);
        let stocks: Vec<Stock> = (0..5).map(|i| stock(i, on_hand, reserved)).collect();
        let items: Vec<AdjustItem> = deltas.iter().enumerate().map(|(i, d)| adjust(i as u128, *d)).collect();
        let bad: Vec<usize> = deltas.iter().enumerate()
            .filter(|(_, d)| **d == 0).map(|(i, _)| i).collect();
        let below: Vec<VariantId> = deltas.iter().enumerate()
            .filter(|(_, d)| **d != 0 && i64::from(on_hand) + **d < i64::from(reserved))
            .map(|(i, _)| vid(i as u128)).collect();
        match plan_adjust(&stocks, &items, AdminUserId::new()) {
            Ok(plan) => {
                prop_assert!(bad.is_empty() && below.is_empty());
                prop_assert_eq!(plan.updates.len(), items.len());
                prop_assert_eq!(plan.movements.len(), items.len());
                prop_assert_eq!(plan.adjusted.len(), items.len());
            }
            Err(AdjustError::Invalid(issues)) => {
                let want: Vec<String> = bad.iter().map(|i| format!("items[{i}].delta")).collect();
                let got: Vec<String> = issues.into_iter().map(|i| i.path).collect();
                prop_assert_eq!(got, want);
            }
            Err(AdjustError::BelowReserved(ids)) => {
                prop_assert!(bad.is_empty());
                prop_assert_eq!(ids, below);
            }
        }
    }

    /// P12: pembuangan stok gagal ⇔ ada reservasi `reserved`; bila sukses mencatat sisa.
    #[test]
    fn remove_fails_only_when_a_reservation_is_open(
        busy in prop::collection::vec(any::<bool>(), 3),
        on_hand in prop::collection::vec(0u32..9, 3),
    ) {
        let stocks: Vec<Stock> = (0..3).map(|i| stock(i as u128, on_hand[i], 0)).collect();
        let ids: Vec<VariantId> = (0..3).map(vid).collect();
        let open: Vec<VariantId> = (0..3).filter(|i| busy[*i as usize]).map(vid).collect();
        match plan_remove(&stocks, &ids, &open) {
            Ok(plan) => {
                prop_assert!(open.is_empty());
                prop_assert_eq!(plan.deletes.len(), 3);
                for (m, s) in plan.movements.iter().zip(&stocks) {
                    prop_assert_eq!(m.delta_on_hand, -i64::from(s.on_hand));
                    prop_assert_eq!((m.on_hand_after, m.reserved_after), (0, 0));
                    prop_assert_eq!(m.kind, MovementKind::Removed);
                }
            }
            Err(in_use) => prop_assert_eq!(in_use, open),
        }
    }
}

#[test]
fn merge_items_reports_empty_zero_and_oversized_rows() {
    assert_eq!(
        merge_items(&[]),
        Err(vec![FieldIssue::new("items", "REQUIRED")])
    );
    let zero = merge_items(&[ReserveItem {
        variant_id: vid(0),
        quantity: 0,
    }]);
    assert_eq!(
        zero,
        Err(vec![FieldIssue::new("items[0].quantity", "OUT_OF_RANGE")])
    );
    let big = merge_items(&[
        ReserveItem {
            variant_id: vid(1),
            quantity: 2,
        },
        ReserveItem {
            variant_id: vid(0),
            quantity: 600,
        },
        ReserveItem {
            variant_id: vid(0),
            quantity: 401,
        },
    ]);
    assert_eq!(
        big,
        Err(vec![FieldIssue::new("items[1].quantity", "OUT_OF_RANGE")])
    );
}

#[test]
fn reserve_handles_existing_reservations_and_missing_stock() {
    let order = OrderId::new();
    let stocks = [stock(0, 10, 0)];
    let items = [(vid(0), q(3))];
    let held = |status| Reservation {
        order_id: order,
        variant_id: vid(0),
        quantity: q(3),
        status,
    };
    assert!(
        plan_reserve(&stocks, &[held(ReservationStatus::Reserved)], order, &items)
            .unwrap()
            .is_noop()
    );
    assert_eq!(
        plan_reserve(
            &stocks,
            &[held(ReservationStatus::Reserved)],
            order,
            &[(vid(0), q(4))]
        ),
        Err(ReserveError::ReservationMismatch)
    );
    assert_eq!(
        plan_reserve(
            &stocks,
            &[held(ReservationStatus::Committed)],
            order,
            &items
        ),
        Err(ReserveError::ReservationState)
    );
    // Stock tidak ada: Shortage dengan available 0.
    assert_eq!(
        plan_reserve(&[], &[], order, &items),
        Err(ReserveError::InsufficientStock(vec![Shortage {
            variant_id: vid(0),
            requested: 3,
            available: 0
        }]))
    );
    // Menurunkan Available melintasi batas menghasilkan LowStock.
    let plan = plan_reserve(&stocks, &[], order, &[(vid(0), q(6))]).unwrap();
    assert_eq!(plan.low_stock.len(), 1);
    assert_eq!(plan.low_stock[0].available, 4);
}

#[test]
fn transitions_without_stock_only_change_status_and_none_means_no_reservation() {
    let order = OrderId::new();
    let reservation = Reservation {
        order_id: order,
        variant_id: vid(0),
        quantity: q(2),
        status: ReservationStatus::Reserved,
    };
    let plan = plan_commit(&[], &[reservation]).unwrap();
    assert_eq!(plan.status_changes.len(), 1);
    assert!(plan.stock_updates.is_empty() && plan.movements.is_empty());
    for result in [
        plan_commit(&[], &[]),
        plan_release(&[], &[]),
        plan_restock(&[], &[]),
    ] {
        assert_eq!(result, Err(ReservationError::NoReservation));
    }
}

#[test]
fn inconsistent_stock_is_reported_not_wrapped() {
    let order = OrderId::new();
    let reservation = |status| Reservation {
        order_id: order,
        variant_id: vid(0),
        quantity: q(5),
        status,
    };
    let broken = stock(0, 3, 3); // reserved 3 < qty 5
    for plan in [plan_commit, plan_release] {
        assert_eq!(
            plan(
                std::slice::from_ref(&broken),
                &[reservation(ReservationStatus::Reserved)]
            ),
            Err(ReservationError::Inconsistent(vid(0)))
        );
    }
    let commit_short_on_hand = Stock {
        on_hand: 3,
        reserved: 9,
        ..broken.clone()
    };
    assert_eq!(
        plan_commit(
            &[commit_short_on_hand],
            &[reservation(ReservationStatus::Reserved)]
        ),
        Err(ReservationError::Inconsistent(vid(0)))
    );
    let full = Stock {
        on_hand: u32::MAX,
        ..broken
    };
    assert_eq!(
        plan_restock(&[full], &[reservation(ReservationStatus::Committed)]),
        Err(ReservationError::Inconsistent(vid(0)))
    );
}

#[test]
fn adjust_reports_every_input_problem_with_its_path() {
    let stocks = [stock(0, 10, 4), stock(1, 999_999, 0)];
    let admin = AdminUserId::new();
    let issues = |items: &[AdjustItem]| match plan_adjust(&stocks, items, admin) {
        Err(AdjustError::Invalid(i)) => i.into_iter().map(|x| (x.path, x.code)).collect::<Vec<_>>(),
        other => unreachable!("{other:?}"),
    };
    assert_eq!(issues(&[]), [("items".to_owned(), "REQUIRED")]);
    let many: Vec<AdjustItem> = (0..101).map(|_| adjust(0, 1)).collect();
    assert_eq!(issues(&many), [("items".to_owned(), "TOO_MANY")]);
    assert_eq!(
        issues(&[adjust(0, 0), adjust(0, 1), adjust(9, 1), adjust(1, 5)]),
        [
            ("items[0].delta".to_owned(), "INVALID"),
            ("items[1].variant_id".to_owned(), "DUPLICATE"),
            ("items[2].variant_id".to_owned(), "NOT_FOUND"),
            ("items[3].delta".to_owned(), "OUT_OF_RANGE"),
        ]
    );
    let huge = i64::from(MAX_ON_HAND) + 1;
    assert_eq!(
        issues(&[adjust(0, huge)]),
        [("items[0].delta".to_owned(), "OUT_OF_RANGE")]
    );
    assert_eq!(
        issues(&[adjust(0, -huge)]),
        [("items[0].delta".to_owned(), "OUT_OF_RANGE")]
    );
    // Hasil tepat 1.000.000 diterima.
    assert!(plan_adjust(&stocks, &[adjust(1, 1)], admin).is_ok());
    // Kurang dari yang ditahan, termasuk menjadi negatif.
    assert_eq!(
        plan_adjust(
            &stocks,
            &[adjust(0, -7), adjust(1, -i64::from(MAX_ON_HAND))],
            admin
        ),
        Err(AdjustError::BelowReserved(vec![vid(0), vid(1)]))
    );
    assert_eq!(
        plan_adjust(&stocks, &[adjust(0, -20)], admin),
        Err(AdjustError::BelowReserved(vec![vid(0)]))
    );
    assert!(
        plan_adjust(&stocks, &[adjust(0, -6)], admin).is_ok(),
        "tepat sama dengan reserved"
    );
}

#[test]
fn adjust_notes_are_trimmed_and_validated() {
    let stocks = [stock(0, 10, 0)];
    let admin = AdminUserId::new();
    let with = |note: Option<&str>| {
        plan_adjust(
            &stocks,
            &[AdjustItem {
                variant_id: vid(0),
                delta: 1,
                note: note.map(str::to_owned),
            }],
            admin,
        )
    };
    assert_eq!(with(None).unwrap().movements[0].note, None);
    assert_eq!(with(Some("   ")).unwrap().movements[0].note, None);
    assert_eq!(
        with(Some("  Barang masuk ")).unwrap().movements[0]
            .note
            .as_deref(),
        Some("Barang masuk")
    );
    assert!(with(Some(&"a".repeat(200))).is_ok());
    for (note, code) in [("a\nb", "INVALID"), (&"a".repeat(201), "TOO_LONG")] {
        match with(Some(note)) {
            Err(AdjustError::Invalid(i)) => {
                assert_eq!((i[0].path.as_str(), i[0].code), ("items[0].note", code));
            }
            other => unreachable!("{other:?}"),
        }
    }
    // Admin tercatat pada mutasi dan LowStock muncul saat melintasi batas.
    let plan = plan_adjust(&[stock(0, 10, 0)], &[adjust(0, -6)], admin).unwrap();
    assert_eq!(plan.movements[0].admin_id, Some(admin));
    assert_eq!(plan.low_stock.len(), 1);
    assert_eq!(plan.adjusted[0].on_hand_before, 10);
}

#[test]
fn remove_skips_unknown_stock_and_sorts_ids() {
    let stocks = [stock(1, 4, 0), stock(2, 0, 0)];
    let plan = plan_remove(&stocks, &[vid(2), vid(9), vid(1), vid(1)], &[]).unwrap();
    assert_eq!(plan.deletes, [vid(1), vid(2)]);
    assert_eq!(
        plan_remove(&stocks, &[vid(2), vid(1)], &[vid(2), vid(1)]),
        Err(vec![vid(1), vid(2)])
    );
}

#[test]
fn events_carry_ids_and_numbers_only() {
    let clock = ManualClock::at(shared_kernel::Timestamp::UNIX_EPOCH);
    let admin = AdminUserId::new();
    let item = super::stock::AdjustedItem {
        variant_id: vid(0),
        delta: -3,
        on_hand_before: 9,
        on_hand_after: 6,
    };
    let event = stock_changed_event(&clock, admin, &item).unwrap();
    assert_eq!(event.id().as_uuid().get_version_num(), 7);
    let low = super::stock::LowStock {
        variant_id: vid(0),
        available: 2,
        threshold: 5,
    };
    assert!(low_stock_event(&clock, outbox::Actor::system(), &low).is_ok());
}
