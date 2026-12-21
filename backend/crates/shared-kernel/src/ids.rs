//! ID bertipe berbasis UUID v7 (SPEC-002 C2, Requirement 3, ADR-010).

use crate::error::{DomainError, ErrorKind};

/// Teks yang diberikan bukan UUID standar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("ID bukan UUID yang valid")]
pub struct IdError;

impl DomainError for IdError {
    fn code(&self) -> &'static str {
        "INVALID_ID"
    }

    fn kind(&self) -> ErrorKind {
        ErrorKind::Validation
    }
}

/// Mem-parse UUID berformat standar 8-4-4-4-12 (huruf besar/kecil diterima).
fn parse_uuid(text: &str) -> Result<uuid::Uuid, IdError> {
    // `Uuid::parse_str` juga menerima bentuk `urn:` dan `{...}`; di sini hanya bentuk standar.
    if text.len() != 36 {
        return Err(IdError);
    }
    uuid::Uuid::parse_str(text).map_err(|_| IdError)
}

/// Mendefinisikan newtype ID yang tidak bisa tertukar dengan ID jenis lain.
macro_rules! define_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
        #[cfg_attr(feature = "sqlx", derive(sqlx::Type), sqlx(transparent))]
        #[cfg_attr(
            feature = "serde",
            derive(serde::Serialize, serde::Deserialize),
            serde(try_from = "String", into = "String")
        )]
        pub struct $name(uuid::Uuid);

        impl $name {
            /// Membuat ID baru (UUID v7, terurut menurut waktu pembuatan).
            // Sengaja tanpa `Default`: nilai bawaan yang acak menyesatkan.
            #[allow(clippy::new_without_default)]
            #[must_use]
            pub fn new() -> Self {
                Self(uuid::Uuid::now_v7())
            }

            /// Membungkus UUID mentah, mis. dari basis data.
            #[must_use]
            pub fn from_uuid(uuid: uuid::Uuid) -> Self {
                Self(uuid)
            }

            /// UUID mentah di dalamnya.
            #[must_use]
            pub fn as_uuid(&self) -> uuid::Uuid {
                self.0
            }

            /// Mem-parse teks UUID standar.
            ///
            /// # Errors
            /// [`IdError`] (`INVALID_ID`) bila teks bukan UUID berformat standar.
            pub fn parse(text: &str) -> Result<Self, IdError> {
                parse_uuid(text).map(Self)
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                std::fmt::Display::fmt(&self.0.hyphenated(), f)
            }
        }

        impl std::str::FromStr for $name {
            type Err = IdError;

            fn from_str(text: &str) -> Result<Self, Self::Err> {
                Self::parse(text)
            }
        }

        impl TryFrom<String> for $name {
            type Error = IdError;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                Self::parse(&text)
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> Self {
                id.to_string()
            }
        }
    };
}

define_id!(
    /// ID produk.
    ProductId
);
define_id!(
    /// ID varian produk (juga kunci stok varian).
    VariantId
);
define_id!(
    /// ID kategori.
    CategoryId
);
define_id!(
    /// ID gambar produk (juga nama berkas di penyimpanan).
    ImageId
);
define_id!(
    /// ID keranjang.
    CartId
);
define_id!(
    /// ID pesanan.
    OrderId
);
define_id!(
    /// ID pembayaran.
    PaymentId
);
define_id!(
    /// ID tarif ongkir.
    ShippingRateId
);
define_id!(
    /// ID pengiriman.
    ShipmentId
);
define_id!(
    /// ID pelanggan.
    CustomerId
);
define_id!(
    /// ID alamat tersimpan.
    AddressId
);
define_id!(
    /// ID kupon.
    CouponId
);
define_id!(
    /// ID pengguna admin.
    AdminUserId
);
define_id!(
    /// ID catatan audit.
    AuditEntryId
);
define_id!(
    /// ID peristiwa (event outbox).
    EventId
);

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn new_is_uuid_v7() {
        assert_eq!(OrderId::new().as_uuid().get_version_num(), 7);
    }

    #[test]
    fn display_is_lowercase_hyphenated() {
        let id = OrderId::parse("0192F5A0-1234-7ABC-8DEF-0123456789AB").unwrap();
        assert_eq!(id.to_string(), "0192f5a0-1234-7abc-8def-0123456789ab");
    }

    #[test]
    fn parse_rejects_garbage_and_other_formats() {
        for bad in [
            "",
            "abc",
            "0192f5a0-1234-7abc-8def-0123456789a",
            "0192f5a0-1234-7abc-8def-0123456789abc",
            "0192f5a0123478bc8def0123456789ab",
            "urn:uuid:0192f5a0-1234-7abc-8def-0123456789ab",
            "{0192f5a0-1234-7abc-8def-0123456789ab}",
            "zzzzzzzz-1234-7abc-8def-0123456789ab",
        ] {
            assert_eq!(OrderId::parse(bad), Err(IdError), "{bad}");
        }
    }

    #[test]
    fn error_contract() {
        assert_eq!(IdError.code(), "INVALID_ID");
        assert_eq!(IdError.kind(), ErrorKind::Validation);
    }

    #[test]
    fn from_str_and_uuid_conversions() {
        let id = ProductId::new();
        assert_eq!(id.to_string().parse::<ProductId>(), Ok(id));
        assert_eq!(ProductId::from_uuid(id.as_uuid()), id);
        assert_eq!(String::from(id), id.to_string());
    }

    #[test]
    fn json_is_quoted_string_and_rejects_bad_input() {
        let id = CustomerId::new();
        assert_eq!(serde_json::to_string(&id).unwrap(), format!("\"{id}\""));
        assert!(serde_json::from_str::<CustomerId>("\"nope\"").is_err());
        assert!(serde_json::from_str::<CustomerId>("123").is_err());
    }

    #[test]
    fn every_aggregate_has_an_id_type() {
        // Memastikan semua tipe ID di C2 ada dan dapat dibuat.
        let uuids = [
            ProductId::new().as_uuid(),
            VariantId::new().as_uuid(),
            CategoryId::new().as_uuid(),
            CartId::new().as_uuid(),
            OrderId::new().as_uuid(),
            PaymentId::new().as_uuid(),
            ShippingRateId::new().as_uuid(),
            ShipmentId::new().as_uuid(),
            CustomerId::new().as_uuid(),
            AddressId::new().as_uuid(),
            CouponId::new().as_uuid(),
            AdminUserId::new().as_uuid(),
            AuditEntryId::new().as_uuid(),
            EventId::new().as_uuid(),
        ];
        assert_eq!(uuids.len(), 14);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        // P6 (bagian ID)
        #[test]
        fn p6_roundtrip(bits in any::<u128>()) {
            let id = OrderId::from_uuid(uuid::Uuid::from_u128(bits));
            prop_assert_eq!(OrderId::parse(&id.to_string()), Ok(id));
            let json = serde_json::to_string(&id).unwrap();
            prop_assert_eq!(serde_json::from_str::<OrderId>(&json).unwrap(), id);
        }

        // Tidak panic untuk teks apa pun.
        #[test]
        fn parse_never_panics(s in ".*") {
            let _ = OrderId::parse(&s);
        }
    }

    // P7: urutan teks = urutan pembuatan (UUID v7 monoton dalam satu thread).
    #[test]
    fn p7_ids_sort_by_creation_order() {
        let ids: Vec<String> = (0..2_000).map(|_| OrderId::new().to_string()).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids, sorted);
    }
}
