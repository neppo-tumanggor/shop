//! Amplop event dan validasinya (SPEC-004 C1, Requirement 2).

use serde_json::Value;
use shared_kernel::{AdminUserId, Clock, CustomerId, EventId, Timestamp};
use sqlx::types::Uuid;

use crate::error::OutboxError;

/// Batas ukuran payload setelah serialisasi (64 KiB).
pub const MAX_PAYLOAD_BYTES: usize = 65_536;

/// Kedalaman maksimum payload yang dipindai; lebih dalam dari ini ditolak.
const MAX_SCAN_DEPTH: usize = 32;

/// Potongan nama kunci (huruf kecil) yang dilarang di payload (RISK-015).
const FORBIDDEN_FRAGMENTS: &[&str] = &[
    "password",
    "kata_sandi",
    "secret",
    "token",
    "otp",
    "totp",
    "api_key",
];

/// Jenis pelaku sebuah Event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActorKind {
    /// Admin toko.
    Admin,
    /// Pembeli.
    Customer,
    /// Sistem (job, proses otomatis); tanpa id.
    System,
}

impl ActorKind {
    /// Nilai teks yang disimpan di kolom `actor_kind`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Customer => "customer",
            Self::System => "system",
        }
    }

    /// Kebalikan [`ActorKind::as_str`]; `None` untuk nilai tak dikenal.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "admin" => Some(Self::Admin),
            "customer" => Some(Self::Customer),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

/// Pelaku sebuah Event: jenis dan id (kosong untuk `system`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actor {
    /// Jenis pelaku.
    pub kind: ActorKind,
    /// Id pelaku; wajib untuk `admin` dan `customer`, dilarang untuk `system`.
    pub id: Option<Uuid>,
}

impl Actor {
    /// Admin dengan id.
    #[must_use]
    pub fn admin(id: AdminUserId) -> Self {
        Self {
            kind: ActorKind::Admin,
            id: Some(id.as_uuid()),
        }
    }

    /// Pembeli dengan id.
    #[must_use]
    pub fn customer(id: CustomerId) -> Self {
        Self {
            kind: ActorKind::Customer,
            id: Some(id.as_uuid()),
        }
    }

    /// Sistem, tanpa id.
    #[must_use]
    pub const fn system() -> Self {
        Self {
            kind: ActorKind::System,
            id: None,
        }
    }

    /// Aturan: `system` tanpa id, selain itu dengan id.
    fn is_valid(&self) -> bool {
        (self.kind == ActorKind::System) == self.id.is_none()
    }
}

/// Event yang belum ditulis. Hanya bisa dibuat lewat [`NewEvent::new`], yang memvalidasi semuanya.
#[derive(Debug, Clone, PartialEq)]
pub struct NewEvent {
    pub(crate) id: EventId,
    pub(crate) event_type: String,
    pub(crate) version: u16,
    pub(crate) occurred_at: Timestamp,
    pub(crate) actor: Actor,
    pub(crate) payload: Value,
}

impl NewEvent {
    /// Membuat Event baru: `id` UUID v7 baru dan `occurred_at` dari `clock`.
    ///
    /// Aturan: `event_type` `PascalCase` alfanumerik 3–64 karakter, `version` 1–32767 (kolom `smallint`), `actor` sesuai
    /// jenisnya, `payload` objek JSON ≤ 64 KiB (setelah serialisasi) tanpa kunci terlarang
    /// (`password`, `kata_sandi`, `secret`, `token`, `otp`, `totp`, `api_key`; tanpa membedakan
    /// huruf besar/kecil) pada kedalaman mana pun, dan tidak bersarang lebih dari 32 tingkat.
    /// Fungsi ini tidak pernah panic.
    ///
    /// # Errors
    ///
    /// Salah satu `EVENT_TYPE_INVALID`, `EVENT_VERSION_INVALID`, `EVENT_ACTOR_INVALID`,
    /// `EVENT_PAYLOAD_INVALID`, `EVENT_PAYLOAD_FORBIDDEN_FIELD` (hanya nama kunci), atau
    /// `EVENT_PAYLOAD_TOO_LARGE`.
    pub fn new(
        clock: &dyn Clock,
        event_type: &str,
        version: u16,
        actor: Actor,
        payload: Value,
    ) -> Result<Self, OutboxError> {
        if !is_valid_event_type(event_type) {
            return Err(OutboxError::EventTypeInvalid);
        }
        if version == 0 || i16::try_from(version).is_err() {
            return Err(OutboxError::EventVersionInvalid);
        }
        if !actor.is_valid() {
            return Err(OutboxError::EventActorInvalid);
        }
        if !payload.is_object() {
            return Err(OutboxError::EventPayloadInvalid);
        }
        scan_forbidden_fields(&payload)?;
        // Serialisasi `Value` tidak bisa gagal (kunci selalu string); gagal dianggap tidak sah.
        let size = serde_json::to_vec(&payload)
            .map_err(|_| OutboxError::EventPayloadInvalid)?
            .len();
        if size > MAX_PAYLOAD_BYTES {
            return Err(OutboxError::EventPayloadTooLarge);
        }
        Ok(Self {
            id: EventId::new(),
            event_type: event_type.to_owned(),
            version,
            occurred_at: clock.now(),
            actor,
            payload,
        })
    }

    /// Id Event; dipakai pemanggil sebagai kunci idempotensi dan untuk korelasi log.
    #[must_use]
    pub fn id(&self) -> EventId {
        self.id
    }
}

/// Event yang dibaca dari database dan diberikan kepada Consumer.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Id Event; kunci idempotensi Consumer.
    pub id: EventId,
    /// Tipe Event, mis. `OrderPlaced`.
    pub event_type: String,
    /// Versi skema payload (1–32767).
    pub version: u16,
    /// Saat kejadian (UTC, dari `Clock`).
    pub occurred_at: Timestamp,
    /// Pelaku.
    pub actor: Actor,
    /// Isi Event (objek JSON).
    pub payload: Value,
}

/// `^[A-Z][A-Za-z0-9]{2,63}$` tanpa dependensi regex.
fn is_valid_event_type(text: &str) -> bool {
    let bytes = text.as_bytes();
    (3..=64).contains(&bytes.len())
        && bytes[0].is_ascii_uppercase()
        && bytes.iter().all(u8::is_ascii_alphanumeric)
}

fn is_forbidden_key(key: &str) -> bool {
    let lower = key.to_lowercase();
    FORBIDDEN_FRAGMENTS
        .iter()
        .any(|fragment| lower.contains(fragment))
}

/// Memindai semua kunci objek secara iteratif (tanpa rekursi); kedalaman > 32 ditolak.
fn scan_forbidden_fields(root: &Value) -> Result<(), OutboxError> {
    let mut stack: Vec<(&Value, usize)> = vec![(root, 1)];
    while let Some((value, depth)) = stack.pop() {
        let children: Box<dyn Iterator<Item = &Value>> = match value {
            Value::Object(map) => {
                if let Some(key) = map.keys().find(|key| is_forbidden_key(key)) {
                    return Err(OutboxError::EventPayloadForbiddenField { field: key.clone() });
                }
                Box::new(map.values())
            }
            Value::Array(items) => Box::new(items.iter()),
            _ => continue,
        };
        if depth > MAX_SCAN_DEPTH {
            return Err(OutboxError::EventPayloadInvalid);
        }
        stack.extend(children.map(|child| (child, depth + 1)));
    }
    Ok(())
}

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)] // Kode uji (standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;
    use shared_kernel::ManualClock;

    fn clock() -> ManualClock {
        ManualClock::at(Timestamp::from_unix_timestamp(1_800_000_000).unwrap())
    }

    fn make(
        event_type: &str,
        version: u16,
        actor: Actor,
        payload: Value,
    ) -> Result<NewEvent, OutboxError> {
        NewEvent::new(&clock(), event_type, version, actor, payload)
    }

    fn code(result: Result<NewEvent, OutboxError>) -> &'static str {
        use shared_kernel::DomainError;
        result.map_or_else(|e| e.code(), |_| "OK")
    }

    fn nested(depth: usize) -> Value {
        let mut value = json!({"leaf": 1});
        for _ in 1..depth {
            value = json!({"n": value});
        }
        value
    }

    #[test]
    fn valid_event_takes_time_from_clock_and_gets_a_fresh_id() {
        let a = make("OrderPlaced", 1, Actor::system(), json!({"order": "x"})).unwrap();
        let b = make("OrderPlaced", 1, Actor::system(), json!({})).unwrap();
        assert_eq!(a.occurred_at, clock().now());
        assert_ne!(a.id(), b.id());
        assert_eq!((a.event_type.as_str(), a.version), ("OrderPlaced", 1));
    }

    #[test]
    fn event_type_pattern_boundaries() {
        let long_ok = format!("A{}", "b".repeat(63));
        let too_long = format!("A{}", "b".repeat(64));
        for ok in ["Abc", "ABC", "A12", long_ok.as_str()] {
            assert_eq!(code(make(ok, 1, Actor::system(), json!({}))), "OK", "{ok}");
        }
        for bad in [
            "",
            "Ab",
            "abc",
            "1bc",
            "Ab c",
            "Ab_c",
            "Abç",
            "Ab-c",
            too_long.as_str(),
        ] {
            assert_eq!(
                code(make(bad, 1, Actor::system(), json!({}))),
                "EVENT_TYPE_INVALID",
                "{bad}"
            );
        }
    }

    #[test]
    fn version_range_is_one_to_i16_max() {
        let too_big = u16::try_from(i16::MAX).unwrap() + 1;
        assert_eq!(
            code(make("OrderPlaced", 0, Actor::system(), json!({}))),
            "EVENT_VERSION_INVALID"
        );
        assert_eq!(
            code(make("OrderPlaced", too_big, Actor::system(), json!({}))),
            "EVENT_VERSION_INVALID"
        );
        assert_eq!(
            code(make("OrderPlaced", 1, Actor::system(), json!({}))),
            "OK"
        );
        assert_eq!(
            code(make("OrderPlaced", too_big - 1, Actor::system(), json!({}))),
            "OK"
        );
    }

    #[test]
    fn actor_rules() {
        let id = Uuid::now_v7();
        let admin_without_id = Actor {
            kind: ActorKind::Admin,
            id: None,
        };
        let customer_without_id = Actor {
            kind: ActorKind::Customer,
            id: None,
        };
        let system_with_id = Actor {
            kind: ActorKind::System,
            id: Some(id),
        };
        for bad in [admin_without_id, customer_without_id, system_with_id] {
            assert_eq!(
                code(make("OrderPlaced", 1, bad, json!({}))),
                "EVENT_ACTOR_INVALID"
            );
        }
        let admin = Actor::admin(AdminUserId::new());
        let customer = Actor::customer(CustomerId::new());
        for good in [admin, customer, Actor::system()] {
            assert_eq!(code(make("OrderPlaced", 1, good, json!({}))), "OK");
        }
    }

    #[test]
    fn actor_kind_text_round_trip() {
        for kind in [ActorKind::Admin, ActorKind::Customer, ActorKind::System] {
            assert_eq!(ActorKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ActorKind::parse("root"), None);
    }

    #[test]
    fn payload_must_be_an_object() {
        for bad in [
            json!(null),
            json!(1),
            json!("x"),
            json!([1, 2]),
            json!(true),
        ] {
            assert_eq!(
                code(make("OrderPlaced", 1, Actor::system(), bad)),
                "EVENT_PAYLOAD_INVALID"
            );
        }
    }

    #[test]
    fn payload_size_limit_is_exactly_64_kib() {
        // {"k":"<n>"} = 8 byte tambahan di luar isi string.
        let overhead = serde_json::to_vec(&json!({"k": ""})).unwrap().len();
        let at_limit = json!({"k": "x".repeat(MAX_PAYLOAD_BYTES - overhead)});
        let over = json!({"k": "x".repeat(MAX_PAYLOAD_BYTES - overhead + 1)});
        assert_eq!(
            serde_json::to_vec(&at_limit).unwrap().len(),
            MAX_PAYLOAD_BYTES
        );
        assert_eq!(
            code(make("OrderPlaced", 1, Actor::system(), at_limit)),
            "OK"
        );
        assert_eq!(
            code(make("OrderPlaced", 1, Actor::system(), over)),
            "EVENT_PAYLOAD_TOO_LARGE"
        );
    }

    #[test]
    fn forbidden_keys_are_found_at_any_depth_and_case_and_only_the_key_is_reported() {
        let cases = [
            json!({"Password": "rahasia-nilai"}),
            json!({"user": {"profile": {"API_KEY": "nilai"}}}),
            json!({"items": [{"ok": 1}, {"x": [{"refreshToken": "nilai"}]}]}),
            json!({"kata_sandi_baru": "nilai"}),
            json!({"client_secret": "nilai"}),
            json!({"totp_code": "nilai"}),
            json!({"otp": "nilai"}),
        ];
        for payload in cases {
            let error = make("OrderPlaced", 1, Actor::system(), payload).unwrap_err();
            let text = error.to_string();
            assert!(
                text.starts_with("EVENT_PAYLOAD_FORBIDDEN_FIELD: "),
                "{text}"
            );
            assert!(!text.contains("nilai"), "nilai bocor: {text}");
        }
        assert_eq!(
            make(
                "OrderPlaced",
                1,
                Actor::system(),
                json!({"a": {"Token": 1}})
            )
            .unwrap_err()
            .to_string(),
            "EVENT_PAYLOAD_FORBIDDEN_FIELD: Token"
        );
        // Nilai yang berisi kata terlarang bukan masalah; hanya kunci.
        assert_eq!(
            code(make(
                "OrderPlaced",
                1,
                Actor::system(),
                json!({"note": "password token"})
            )),
            "OK"
        );
    }

    #[test]
    fn depth_limit_is_32_levels() {
        assert_eq!(
            code(make("OrderPlaced", 1, Actor::system(), nested(32))),
            "OK"
        );
        assert_eq!(
            code(make("OrderPlaced", 1, Actor::system(), nested(33))),
            "EVENT_PAYLOAD_INVALID"
        );
        assert_eq!(
            code(make("OrderPlaced", 1, Actor::system(), nested(100))),
            "EVENT_PAYLOAD_INVALID"
        );
    }

    fn arb_json() -> impl Strategy<Value = Value> {
        let leaf = prop_oneof![
            Just(Value::Null),
            any::<bool>().prop_map(Value::from),
            any::<i64>().prop_map(Value::from),
            ".{0,12}".prop_map(Value::from),
        ];
        leaf.prop_recursive(6, 64, 6, |inner| {
            prop_oneof![
                prop::collection::vec(inner.clone(), 0..5).prop_map(Value::Array),
                prop::collection::hash_map(".{0,10}", inner, 0..5)
                    .prop_map(|m| Value::Object(m.into_iter().collect())),
            ]
        })
    }

    fn arb_actor() -> impl Strategy<Value = Actor> {
        (0u8..3, prop::option::of(any::<u128>())).prop_map(|(k, id)| Actor {
            kind: [ActorKind::Admin, ActorKind::Customer, ActorKind::System][usize::from(k)],
            id: id.map(Uuid::from_u128),
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        // P7: tidak panic; bila diterima semua aturan terpenuhi; bila ditolak kodenya dikenal.
        #[test]
        fn p7_envelope_validation(
            event_type in ".{0,80}",
            version in any::<u16>(),
            actor in arb_actor(),
            payload in arb_json(),
        ) {
            const CODES: [&str; 6] = [
                "EVENT_TYPE_INVALID", "EVENT_VERSION_INVALID", "EVENT_PAYLOAD_INVALID",
                "EVENT_PAYLOAD_TOO_LARGE", "EVENT_PAYLOAD_FORBIDDEN_FIELD", "EVENT_ACTOR_INVALID",
            ];
            match make(&event_type, version, actor, payload.clone()) {
                Ok(event) => {
                    prop_assert!(is_valid_event_type(&event.event_type));
                    prop_assert!(event.version >= 1);
                    prop_assert!(actor.is_valid());
                    prop_assert!(event.payload.is_object());
                    prop_assert!(serde_json::to_vec(&event.payload).unwrap().len() <= MAX_PAYLOAD_BYTES);
                    prop_assert!(scan_forbidden_fields(&event.payload).is_ok());
                }
                Err(error) => {
                    use shared_kernel::DomainError;
                    prop_assert!(CODES.contains(&error.code()));
                }
            }
        }

        // Pemindai menemukan kunci terlarang yang disisipkan di kedalaman acak.
        #[test]
        fn forbidden_key_is_always_found(depth in 1usize..=15, key in prop::sample::select(FORBIDDEN_FRAGMENTS)) {
            let mut value = json!({ key.to_uppercase(): 1 });
            for _ in 1..depth {
                value = json!({"n": [value]});
            }
            let found = matches!(
                scan_forbidden_fields(&value),
                Err(OutboxError::EventPayloadForbiddenField { .. })
            );
            prop_assert!(found);
        }
    }
}
