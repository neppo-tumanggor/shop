//! Uji properti urutan operasi acak terhadap `RefInventory` (SPEC-012 P1, P4–P7, P9, P11;
//! TC-146, TC-147, TC-148, TC-149).
#![allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).

use std::collections::{BTreeMap, HashMap};

use proptest::prelude::*;
use shared_kernel::{AdminUserId, OrderId, VariantId};
use uuid::Uuid;

use super::movement::{Movement, MovementKind};
use super::quantity::DEFAULT_LOW_STOCK_THRESHOLD;
use super::ref_model::{Op, Outcome, RefInventory, RefStatus};
use super::reservation::{
    Reservation, ReservationError, ReservationStatus, TransitionPlan, plan_commit, plan_release,
    plan_restock,
};
use super::reserve_plan::{ReserveError, ReserveItem, ReservePlan, merge_items, plan_reserve};
use super::stock::{AdjustError, AdjustItem, AdjustPlan, Stock, plan_adjust};

const VARIANTS: u8 = 3;
const ORDERS: u8 = 3;

fn vid(i: u8) -> VariantId {
    VariantId::from_uuid(Uuid::from_u128(u128::from(i) + 1))
}

fn oid(i: u8) -> OrderId {
    OrderId::from_uuid(Uuid::from_u128(u128::from(i) + 1_000))
}

fn idx_of_variant(id: VariantId) -> u8 {
    u8::try_from(id.as_uuid().as_u128() - 1).unwrap_or(u8::MAX)
}

/// Sistem yang diuji: keadaan di memori yang diubah hanya lewat rencana `plan_*`.
struct Sys {
    stocks: Vec<Stock>,
    reservations: Vec<Reservation>,
    movements: Vec<Movement>,
    admin: AdminUserId,
}

impl Sys {
    fn new() -> Self {
        let stocks: Vec<Stock> = (0..VARIANTS)
            .map(|i| Stock {
                variant_id: vid(i),
                on_hand: 0,
                reserved: 0,
                low_stock_threshold: None,
            })
            .collect();
        let movements = stocks
            .iter()
            .map(|s| Movement {
                variant_id: s.variant_id,
                kind: MovementKind::Initial,
                delta_on_hand: 0,
                delta_reserved: 0,
                on_hand_after: 0,
                reserved_after: 0,
                order_id: None,
                admin_id: None,
                note: None,
            })
            .collect();
        Self {
            stocks,
            reservations: Vec::new(),
            movements,
            admin: AdminUserId::new(),
        }
    }

    fn set_stock(&mut self, variant: VariantId, on_hand: u32, reserved: u32) {
        if let Some(s) = self.stocks.iter_mut().find(|s| s.variant_id == variant) {
            s.on_hand = on_hand;
            s.reserved = reserved;
        }
    }

    fn order_rows(&self, order: OrderId) -> Vec<Reservation> {
        self.reservations
            .iter()
            .filter(|r| r.order_id == order)
            .copied()
            .collect()
    }

    fn apply_reserve(&mut self, plan: &ReservePlan) -> Vec<u8> {
        for u in &plan.stock_updates {
            self.set_stock(u.variant_id, u.on_hand, u.reserved);
        }
        for n in &plan.reservations {
            self.reservations.push(Reservation {
                order_id: n.order_id,
                variant_id: n.variant_id,
                quantity: n.quantity,
                status: ReservationStatus::Reserved,
            });
        }
        self.movements.extend(plan.movements.iter().cloned());
        plan.low_stock
            .iter()
            .map(|l| idx_of_variant(l.variant_id))
            .collect()
    }

    fn apply_transition(&mut self, order: OrderId, plan: &TransitionPlan) -> Vec<u8> {
        for u in &plan.stock_updates {
            self.set_stock(u.variant_id, u.on_hand, u.reserved);
        }
        for c in &plan.status_changes {
            if let Some(r) = self
                .reservations
                .iter_mut()
                .find(|r| r.order_id == order && r.variant_id == c.variant_id)
            {
                r.status = c.status;
            }
        }
        self.movements.extend(plan.movements.iter().cloned());
        plan.low_stock
            .iter()
            .map(|l| idx_of_variant(l.variant_id))
            .collect()
    }

    fn apply_adjust(&mut self, plan: &AdjustPlan) -> Vec<u8> {
        for u in &plan.updates {
            self.set_stock(u.variant_id, u.on_hand, u.reserved);
        }
        self.movements.extend(plan.movements.iter().cloned());
        plan.low_stock
            .iter()
            .map(|l| idx_of_variant(l.variant_id))
            .collect()
    }

    /// Menjalankan `op`; mengembalikan hasil dan varian bertanda menipis.
    fn run(&mut self, op: &Op) -> (Outcome, Vec<u8>) {
        match op {
            Op::Adjust(items) => {
                let items: Vec<AdjustItem> = items
                    .iter()
                    .map(|(v, d)| AdjustItem {
                        variant_id: vid(*v),
                        delta: *d,
                        note: None,
                    })
                    .collect();
                match plan_adjust(&self.stocks, &items, self.admin) {
                    Ok(plan) => (Outcome::Ok, self.apply_adjust(&plan)),
                    Err(AdjustError::Invalid(_)) => (Outcome::Invalid, vec![]),
                    Err(AdjustError::BelowReserved(ids)) => (
                        Outcome::Below(ids.into_iter().map(idx_of_variant).collect()),
                        vec![],
                    ),
                }
            }
            Op::Reserve(order, rows) => {
                let raw: Vec<ReserveItem> = rows
                    .iter()
                    .map(|(v, q)| ReserveItem {
                        variant_id: vid(*v),
                        quantity: *q,
                    })
                    .collect();
                let Ok(merged) = merge_items(&raw) else {
                    return (Outcome::Invalid, vec![]);
                };
                let existing = self.order_rows(oid(*order));
                match plan_reserve(&self.stocks, &existing, oid(*order), &merged) {
                    Ok(plan) => (Outcome::Ok, self.apply_reserve(&plan)),
                    Err(ReserveError::InsufficientStock(s)) => (
                        Outcome::Short(
                            s.iter()
                                .map(|x| (idx_of_variant(x.variant_id), x.requested, x.available))
                                .collect(),
                        ),
                        vec![],
                    ),
                    Err(ReserveError::ReservationMismatch) => (Outcome::Mismatch, vec![]),
                    Err(ReserveError::ReservationState) => (Outcome::State, vec![]),
                }
            }
            Op::Commit(o) => self.run_transition(*o, plan_commit),
            Op::Release(o) => self.run_transition(*o, plan_release),
            Op::Restock(o) => self.run_transition(*o, plan_restock),
        }
    }

    fn run_transition(
        &mut self,
        order: u8,
        plan: fn(&[Stock], &[Reservation]) -> Result<TransitionPlan, ReservationError>,
    ) -> (Outcome, Vec<u8>) {
        let existing = self.order_rows(oid(order));
        match plan(&self.stocks, &existing) {
            Ok(p) => (Outcome::Ok, self.apply_transition(oid(order), &p)),
            Err(ReservationError::NoReservation) => (Outcome::NoReservation, vec![]),
            Err(ReservationError::ReservationState) => (Outcome::State, vec![]),
            Err(ReservationError::Inconsistent(_)) => (Outcome::Invalid, vec![]),
        }
    }
}

fn op_strategy() -> impl Strategy<Value = Op> {
    let variant = 0..VARIANTS + 1; // +1: varian yang tidak ada
    let order = 0..ORDERS;
    prop_oneof![
        3 => prop::collection::vec((variant.clone(), -12i64..=25), 1..4).prop_map(Op::Adjust),
        4 => (order.clone(), prop::collection::vec((variant, 0u32..8), 1..4))
            .prop_map(|(o, rows)| Op::Reserve(o, rows)),
        2 => order.clone().prop_map(Op::Commit),
        2 => order.clone().prop_map(Op::Release),
        2 => order.prop_map(Op::Restock),
    ]
}

fn ref_status(status: ReservationStatus) -> RefStatus {
    match status {
        ReservationStatus::Reserved => RefStatus::Reserved,
        ReservationStatus::Committed => RefStatus::Committed,
        ReservationStatus::Released => RefStatus::Released,
        ReservationStatus::Restocked => RefStatus::Restocked,
    }
}

/// Keadaan sistem sama dengan model (P11).
fn assert_same_state(sys: &Sys, model: &RefInventory) {
    for s in &sys.stocks {
        let m = model.stocks[&idx_of_variant(s.variant_id)];
        assert_eq!(
            (i64::from(s.on_hand), i64::from(s.reserved)),
            (m.on_hand, m.reserved)
        );
    }
    let mine: BTreeMap<(u8, u8), (u32, RefStatus)> = sys
        .reservations
        .iter()
        .map(|r| {
            (
                (
                    u8::try_from(r.order_id.as_uuid().as_u128() - 1_000).unwrap_or(u8::MAX),
                    idx_of_variant(r.variant_id),
                ),
                (r.quantity.get(), ref_status(r.status)),
            )
        })
        .collect();
    assert_eq!(mine, model.reservations);
}

/// P1 dan P6: invarian dan konservasi buku mutasi.
fn assert_invariants(sys: &Sys) {
    let mut sums: HashMap<VariantId, (i64, i64)> = HashMap::new();
    let mut last: HashMap<VariantId, (u32, u32)> = HashMap::new();
    for m in &sys.movements {
        let entry = sums.entry(m.variant_id).or_default();
        entry.0 += m.delta_on_hand;
        entry.1 += m.delta_reserved;
        assert_eq!(
            (i64::from(m.on_hand_after), i64::from(m.reserved_after)),
            *entry,
            "nilai sesudah harus sama dengan jumlah berjalan"
        );
        last.insert(m.variant_id, (m.on_hand_after, m.reserved_after));
    }
    for s in &sys.stocks {
        assert!(s.reserved <= s.on_hand, "0 <= reserved <= on_hand");
        assert_eq!(
            sums[&s.variant_id],
            (i64::from(s.on_hand), i64::from(s.reserved))
        );
        assert_eq!(last[&s.variant_id], (s.on_hand, s.reserved));
        let open: u32 = sys
            .reservations
            .iter()
            .filter(|r| r.variant_id == s.variant_id && r.status == ReservationStatus::Reserved)
            .map(|r| r.quantity.get())
            .sum();
        assert_eq!(open, s.reserved, "reserved = jumlah reservasi reserved");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// P1, P4, P5, P6, P9, P11: urutan operasi acak setara model dan menjaga invarian.
    #[test]
    fn random_sequences_match_the_reference_model(ops in prop::collection::vec(op_strategy(), 1..40)) {
        let mut sys = Sys::new();
        let mut model = RefInventory::new(VARIANTS);
        let mut was_low: HashMap<u8, bool> = HashMap::new();
        for op in &ops {
            let (got, low) = sys.run(op);
            let (want, want_low) = model.apply(op);
            // Varian yang tidak ada (indeks VARIANTS) tidak punya stok pada model.
            prop_assert_eq!(&got, &want, "{:?}", op);
            let mut low_sorted = low.clone();
            low_sorted.sort_unstable();
            prop_assert_eq!(low_sorted, want_low, "{:?}", op);
            // P9: tidak pernah dua kali berturut-turut tanpa naik di atas batas di antaranya.
            for v in &low {
                prop_assert!(!was_low.get(v).copied().unwrap_or(false), "{:?}", op);
            }
            for s in &sys.stocks {
                let key = idx_of_variant(s.variant_id);
                was_low.insert(key, s.available() <= s.effective_threshold());
            }
            if matches!(op, Op::Commit(_)) {
                prop_assert!(low.is_empty(), "commit tidak menghasilkan StokMenipis");
            }
            assert_same_state(&sys, &model);
            assert_invariants(&sys);
        }
    }

    /// P4: operasi yang sama dua kali sama dengan sekali; rencana kedua kosong.
    #[test]
    fn repeating_an_operation_changes_nothing_the_second_time(ops in prop::collection::vec(op_strategy(), 1..25)) {
        let mut sys = Sys::new();
        for op in &ops {
            let (first, _) = sys.run(op);
            let snapshot = (sys.stocks.clone(), sys.reservations.clone(), sys.movements.len());
            let (second, low) = sys.run(op);
            if matches!(op, Op::Reserve(..) | Op::Commit(_) | Op::Release(_) | Op::Restock(_)) && first == Outcome::Ok {
                prop_assert_eq!(second, Outcome::Ok);
                prop_assert!(low.is_empty());
                prop_assert_eq!(&snapshot.0, &sys.stocks);
                prop_assert_eq!(&snapshot.1, &sys.reservations);
                prop_assert_eq!(snapshot.2, sys.movements.len());
            } else if !matches!(op, Op::Adjust(_)) {
                // Penolakan tidak mengubah apa pun, juga saat diulang.
                prop_assert_eq!(&snapshot.0, &sys.stocks);
            }
        }
    }

    /// P7: efek tiap operasi pada Available.
    #[test]
    fn each_operation_has_its_documented_effect_on_available(
        stock in 0u32..50, reserved_part in 0u32..50, qty in 1u32..20
    ) {
        let on_hand = stock + reserved_part;
        let base = Stock { variant_id: vid(0), on_hand, reserved: reserved_part, low_stock_threshold: None };
        let order = oid(0);
        let q = super::quantity::Quantity::new(qty).unwrap();
        // reserve mengurangi Available sebesar qty (bila cukup)
        let items = [(vid(0), q)];
        match plan_reserve(std::slice::from_ref(&base), &[], order, &items) {
            Ok(plan) => {
                prop_assert!(qty <= base.available());
                prop_assert_eq!(plan.stock_updates[0].reserved, reserved_part + qty);
                prop_assert_eq!(plan.stock_updates[0].on_hand, on_hand);
            }
            Err(ReserveError::InsufficientStock(s)) => {
                prop_assert!(qty > base.available());
                prop_assert_eq!(s[0].available, base.available());
            }
            Err(other) => prop_assert!(false, "{other:?}"),
        }
        // commit/release/restock pada reservasi sah
        let held = Stock { reserved: reserved_part.max(qty), on_hand: on_hand.max(qty), ..base.clone() };
        let res = |status| Reservation { order_id: order, variant_id: vid(0), quantity: q, status };
        let commit = plan_commit(std::slice::from_ref(&held), &[res(ReservationStatus::Reserved)]).unwrap();
        prop_assert_eq!(commit.stock_updates[0].on_hand, held.on_hand - qty);
        prop_assert_eq!(commit.stock_updates[0].reserved, held.reserved - qty);
        let release = plan_release(std::slice::from_ref(&held), &[res(ReservationStatus::Reserved)]).unwrap();
        prop_assert_eq!(release.stock_updates[0].reserved, held.reserved - qty);
        prop_assert_eq!(release.stock_updates[0].on_hand, held.on_hand);
        let restock = plan_restock(std::slice::from_ref(&held), &[res(ReservationStatus::Committed)]).unwrap();
        prop_assert_eq!(restock.stock_updates[0].on_hand, held.on_hand + qty);
        prop_assert_eq!(restock.stock_updates[0].reserved, held.reserved);
    }
}

/// P5: tabel transisi lengkap untuk semua status awal dan operasi.
type Plan = fn(&[Stock], &[Reservation]) -> Result<TransitionPlan, ReservationError>;

#[test]
fn transition_table_matches_the_design() {
    use ReservationStatus::{Committed, Released, Reserved, Restocked};
    let q = super::quantity::Quantity::new(2).unwrap();
    let stock = Stock {
        variant_id: vid(0),
        on_hand: 10,
        reserved: 2,
        low_stock_threshold: None,
    };
    let ops: [(Plan, [Option<Option<ReservationStatus>>; 4]); 3] = [
        // Hasil: None = ditolak, Some(None) = no-op, Some(Some(s)) = ke status s.
        (plan_commit, [Some(Some(Committed)), Some(None), None, None]),
        (plan_release, [Some(Some(Released)), None, Some(None), None]),
        (
            plan_restock,
            [None, Some(Some(Restocked)), None, Some(None)],
        ),
    ];
    for (plan, expected) in ops {
        for (status, want) in [Reserved, Committed, Released, Restocked]
            .into_iter()
            .zip(expected)
        {
            let reservation = Reservation {
                order_id: oid(0),
                variant_id: vid(0),
                quantity: q,
                status,
            };
            let got = plan(std::slice::from_ref(&stock), &[reservation]);
            match want {
                None => assert_eq!(got, Err(ReservationError::ReservationState)),
                Some(None) => assert!(got.unwrap().is_noop()),
                Some(Some(to)) => {
                    let p = got.unwrap();
                    assert_eq!(p.status_changes[0].status, to);
                }
            }
        }
    }
}

#[test]
fn default_threshold_is_five() {
    assert_eq!(DEFAULT_LOW_STOCK_THRESHOLD, 5);
}
