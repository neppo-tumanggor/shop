//! Uang dalam rupiah bulat (SPEC-002 C1, Requirement 2, BR-004).

use std::fmt;

use crate::error::{DomainError, ErrorKind};

/// Kesalahan operasi uang.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MoneyError {
    /// Nilai atau hasil pengurangan negatif.
    #[error("nilai uang tidak boleh negatif")]
    Negative,
    /// Hasil melewati `i64::MAX`.
    #[error("hasil perhitungan uang melewati batas")]
    Overflow,
    /// Persen diskon di luar 0–10.000 basis poin.
    #[error("persen harus antara 0 dan 10.000 basis poin")]
    RateOutOfRange,
}

impl DomainError for MoneyError {
    fn code(&self) -> &'static str {
        match self {
            Self::Negative => "MONEY_NEGATIVE",
            Self::Overflow => "MONEY_OVERFLOW",
            Self::RateOutOfRange => "MONEY_RATE_INVALID",
        }
    }

    fn kind(&self) -> ErrorKind {
        ErrorKind::Validation
    }
}

/// Basis poin persen: 0 sampai 10.000 (100,00 %).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BasisPoints(u16);

impl BasisPoints {
    /// Batas atas: 100,00 %.
    pub const MAX: u16 = 10_000;

    /// Membuat basis poin.
    ///
    /// # Errors
    /// [`MoneyError::RateOutOfRange`] bila `value` lebih dari 10.000.
    pub fn new(value: u16) -> Result<Self, MoneyError> {
        if value > Self::MAX {
            return Err(MoneyError::RateOutOfRange);
        }
        Ok(Self(value))
    }

    /// Nilai dalam basis poin.
    #[must_use]
    pub fn value(self) -> u16 {
        self.0
    }
}

/// Uang dalam rupiah bulat, 0 sampai `i64::MAX`.
///
/// Tidak ada operator `+`, `-`, `*`; gunakan metode terperiksa agar overflow tidak diam-diam.
///
/// ```
/// use shared_kernel::Rupiah;
/// let harga = Rupiah::new(1_250_000).unwrap();
/// assert_eq!(harga.to_string(), "Rp 1.250.000");
/// assert!(Rupiah::new(-1).is_err());
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "i64", into = "i64")
)]
pub struct Rupiah(i64);

impl Rupiah {
    /// Nol rupiah.
    pub const ZERO: Self = Self(0);

    /// Membuat Rupiah dari bilangan bulat.
    ///
    /// # Errors
    /// [`MoneyError::Negative`] bila `value` negatif.
    pub fn new(value: i64) -> Result<Self, MoneyError> {
        if value < 0 {
            return Err(MoneyError::Negative);
        }
        Ok(Self(value))
    }

    /// Nilai dalam rupiah.
    #[must_use]
    pub fn value(self) -> i64 {
        self.0
    }

    /// Penjumlahan terperiksa.
    ///
    /// # Errors
    /// [`MoneyError::Overflow`] bila hasil melewati `i64::MAX`.
    pub fn checked_add(self, other: Self) -> Result<Self, MoneyError> {
        self.0
            .checked_add(other.0)
            .map(Self)
            .ok_or(MoneyError::Overflow)
    }

    /// Pengurangan terperiksa.
    ///
    /// # Errors
    /// [`MoneyError::Negative`] bila `other` lebih besar dari `self`.
    pub fn checked_sub(self, other: Self) -> Result<Self, MoneyError> {
        if other.0 > self.0 {
            return Err(MoneyError::Negative);
        }
        Ok(Self(self.0 - other.0))
    }

    /// Pengurangan yang dibatasi nol, untuk diskon yang tidak boleh membuat total negatif.
    #[must_use]
    pub fn saturating_sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0).max(0))
    }

    /// Perkalian dengan jumlah barang.
    ///
    /// # Errors
    /// [`MoneyError::Overflow`] bila hasil melewati `i64::MAX`.
    pub fn checked_mul_qty(self, qty: u32) -> Result<Self, MoneyError> {
        self.0
            .checked_mul(i64::from(qty))
            .map(Self)
            .ok_or(MoneyError::Overflow)
    }

    /// Besar diskon persen, dibulatkan ke bawah: `floor(nilai * rate / 10_000)`.
    ///
    /// Hasilnya tidak pernah melebihi nilai asal.
    #[must_use]
    pub fn percent_off(self, rate: BasisPoints) -> Self {
        let product = i128::from(self.0) * i128::from(rate.0);
        // Hasil <= nilai asal (rate <= 10.000), jadi selalu muat di i64.
        Self(i64::try_from(product / 10_000).unwrap_or(self.0))
    }

    /// Menjumlahkan banyak nilai.
    ///
    /// # Errors
    /// [`MoneyError::Overflow`] bila jumlah melewati `i64::MAX`.
    pub fn sum<I: IntoIterator<Item = Self>>(items: I) -> Result<Self, MoneyError> {
        items.into_iter().try_fold(Self::ZERO, Self::checked_add)
    }
}

impl TryFrom<i64> for Rupiah {
    type Error = MoneyError;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Rupiah> for i64 {
    fn from(value: Rupiah) -> Self {
        value.0
    }
}

impl fmt::Debug for Rupiah {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Rupiah({})", self.0)
    }
}

impl fmt::Display for Rupiah {
    /// Format Indonesia dengan titik pemisah ribuan: `Rp 1.250.000`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let digits = self.0.to_string();
        let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
        for (index, ch) in digits.chars().enumerate() {
            if index > 0 && (digits.len() - index).is_multiple_of(3) {
                grouped.push('.');
            }
            grouped.push(ch);
        }
        write!(f, "Rp {grouped}")
    }
}

#[cfg(feature = "sqlx")]
mod sqlx_support {
    use super::Rupiah;
    use sqlx::encode::IsNull;
    use sqlx::error::BoxDynError;
    use sqlx::postgres::{PgArgumentBuffer, PgTypeInfo, PgValueRef};
    use sqlx::{Decode, Encode, Postgres, Type};

    impl Type<Postgres> for Rupiah {
        fn type_info() -> PgTypeInfo {
            <i64 as Type<Postgres>>::type_info()
        }

        fn compatible(ty: &PgTypeInfo) -> bool {
            <i64 as Type<Postgres>>::compatible(ty)
        }
    }

    impl Encode<'_, Postgres> for Rupiah {
        fn encode_by_ref(&self, buf: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
            <i64 as Encode<Postgres>>::encode_by_ref(&self.0, buf)
        }
    }

    impl Decode<'_, Postgres> for Rupiah {
        fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
            let raw = <i64 as Decode<Postgres>>::decode(value)?;
            Ok(Self::new(raw)?)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn rp(value: i64) -> Rupiah {
        Rupiah::new(value).unwrap()
    }

    fn any_rupiah() -> impl Strategy<Value = Rupiah> {
        (0..=i64::MAX).prop_map(rp)
    }

    #[test]
    fn rejects_negative() {
        assert_eq!(Rupiah::new(-1), Err(MoneyError::Negative));
        assert_eq!(Rupiah::try_from(i64::MIN), Err(MoneyError::Negative));
    }

    #[test]
    fn accepts_zero_and_max() {
        assert_eq!(Rupiah::new(0), Ok(Rupiah::ZERO));
        assert_eq!(Rupiah::new(i64::MAX).unwrap().value(), i64::MAX);
        assert_eq!(i64::from(rp(42)), 42);
        assert_eq!(Rupiah::default(), Rupiah::ZERO);
    }

    #[test]
    fn add_overflow_at_boundary() {
        assert_eq!(rp(i64::MAX).checked_add(rp(1)), Err(MoneyError::Overflow));
        assert_eq!(rp(i64::MAX - 1).checked_add(rp(1)), Ok(rp(i64::MAX)));
    }

    #[test]
    fn sub_and_saturating_sub_at_boundary() {
        assert_eq!(rp(5).checked_sub(rp(5)), Ok(rp(0)));
        assert_eq!(rp(5).checked_sub(rp(6)), Err(MoneyError::Negative));
        assert_eq!(rp(5).saturating_sub(rp(6)), rp(0));
        assert_eq!(rp(6).saturating_sub(rp(5)), rp(1));
    }

    #[test]
    fn mul_qty_boundary() {
        assert_eq!(rp(10).checked_mul_qty(0), Ok(rp(0)));
        assert_eq!(rp(10).checked_mul_qty(3), Ok(rp(30)));
        assert_eq!(rp(i64::MAX).checked_mul_qty(2), Err(MoneyError::Overflow));
        assert_eq!(rp(i64::MAX).checked_mul_qty(1), Ok(rp(i64::MAX)));
    }

    #[test]
    fn percent_off_rounds_down() {
        let bp = |v| BasisPoints::new(v).unwrap();
        // 10 % dari 999 = 99,9 -> 99
        assert_eq!(rp(999).percent_off(bp(1_000)), rp(99));
        assert_eq!(rp(1_000).percent_off(bp(1_000)), rp(100));
        assert_eq!(rp(1).percent_off(bp(9_999)), rp(0));
        assert_eq!(rp(i64::MAX).percent_off(bp(10_000)), rp(i64::MAX));
        assert_eq!(rp(i64::MAX).percent_off(bp(5_000)), rp(i64::MAX / 2));
    }

    #[test]
    fn basis_points_range() {
        assert_eq!(BasisPoints::new(10_000).unwrap().value(), 10_000);
        assert_eq!(BasisPoints::new(10_001), Err(MoneyError::RateOutOfRange));
    }

    #[test]
    fn sum_of_items() {
        assert_eq!(Rupiah::sum([rp(1), rp(2), rp(3)]), Ok(rp(6)));
        assert_eq!(Rupiah::sum([]), Ok(Rupiah::ZERO));
        assert_eq!(
            Rupiah::sum([rp(i64::MAX), rp(1)]),
            Err(MoneyError::Overflow)
        );
    }

    #[test]
    fn display_indonesian_format() {
        assert_eq!(rp(0).to_string(), "Rp 0");
        assert_eq!(rp(7).to_string(), "Rp 7");
        assert_eq!(rp(999).to_string(), "Rp 999");
        assert_eq!(rp(1_000).to_string(), "Rp 1.000");
        assert_eq!(rp(12_345).to_string(), "Rp 12.345");
        assert_eq!(rp(1_250_000).to_string(), "Rp 1.250.000");
        assert_eq!(rp(i64::MAX).to_string(), "Rp 9.223.372.036.854.775.807");
    }

    #[test]
    fn debug_shows_value() {
        assert_eq!(format!("{:?}", rp(5)), "Rupiah(5)");
    }

    #[test]
    fn error_codes_are_stable() {
        assert_eq!(MoneyError::Negative.code(), "MONEY_NEGATIVE");
        assert_eq!(MoneyError::Overflow.code(), "MONEY_OVERFLOW");
        assert_eq!(MoneyError::RateOutOfRange.code(), "MONEY_RATE_INVALID");
        assert_eq!(MoneyError::Overflow.kind(), ErrorKind::Validation);
    }

    #[test]
    fn json_is_plain_integer() {
        assert_eq!(serde_json::to_string(&rp(1_250_000)).unwrap(), "1250000");
        assert_eq!(serde_json::from_str::<Rupiah>("0").unwrap(), rp(0));
    }

    #[test]
    fn json_rejects_negative_and_fraction() {
        assert!(serde_json::from_str::<Rupiah>("-1").is_err());
        assert!(serde_json::from_str::<Rupiah>("1.5").is_err());
        assert!(serde_json::from_str::<Rupiah>("\"10\"").is_err());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]
        // P1
        #[test]
        fn p1_checked_add_matches_i128(a in any_rupiah(), b in any_rupiah()) {
            let wide = i128::from(a.value()) + i128::from(b.value());
            match a.checked_add(b) {
                Ok(sum) => prop_assert_eq!(i128::from(sum.value()), wide),
                Err(e) => {
                    prop_assert_eq!(e, MoneyError::Overflow);
                    prop_assert!(wide > i128::from(i64::MAX));
                }
            }
        }

        // P2
        #[test]
        fn p2_sub_never_negative(a in any_rupiah(), b in any_rupiah()) {
            match a.checked_sub(b) {
                Ok(d) => {
                    prop_assert!(a >= b);
                    prop_assert_eq!(d.value(), a.value() - b.value());
                }
                Err(e) => {
                    prop_assert_eq!(e, MoneyError::Negative);
                    prop_assert!(a < b);
                }
            }
            prop_assert_eq!(a.saturating_sub(b).value(), (a.value() - b.value()).max(0));
        }

        // P3
        #[test]
        fn p3_add_commutative_associative_sum(
            a in 0..=i64::MAX / 4, b in 0..=i64::MAX / 4, c in 0..=i64::MAX / 4
        ) {
            let (a, b, c) = (rp(a), rp(b), rp(c));
            prop_assert_eq!(a.checked_add(b), b.checked_add(a));
            prop_assert_eq!(
                a.checked_add(b).and_then(|x| x.checked_add(c)),
                b.checked_add(c).and_then(|x| a.checked_add(x))
            );
            prop_assert_eq!(
                Rupiah::sum([a, b, c]),
                a.checked_add(b).and_then(|x| x.checked_add(c))
            );
        }

        // P4
        #[test]
        fn p4_percent_off_bounds_and_monotonic(
            a in any_rupiah(), bp1 in 0u16..=10_000, bp2 in 0u16..=10_000
        ) {
            let r1 = BasisPoints::new(bp1).unwrap();
            let r2 = BasisPoints::new(bp2).unwrap();
            let off = a.percent_off(r1);
            prop_assert!(off <= a);
            prop_assert_eq!(a.percent_off(BasisPoints::new(0).unwrap()), Rupiah::ZERO);
            prop_assert_eq!(a.percent_off(BasisPoints::new(10_000).unwrap()), a);
            if bp1 <= bp2 {
                prop_assert!(off <= a.percent_off(r2));
            }
            let exact = i128::from(a.value()) * i128::from(bp1) / 10_000;
            prop_assert_eq!(i128::from(off.value()), exact);
        }

        // P5
        #[test]
        fn p5_mul_qty_matches_i128(a in any_rupiah(), q in any::<u32>()) {
            let wide = i128::from(a.value()) * i128::from(q);
            match a.checked_mul_qty(q) {
                Ok(p) => prop_assert_eq!(i128::from(p.value()), wide),
                Err(e) => {
                    prop_assert_eq!(e, MoneyError::Overflow);
                    prop_assert!(wide > i128::from(i64::MAX));
                }
            }
        }

        // P6 (bagian Rupiah)
        #[test]
        fn p6_json_roundtrip(a in any_rupiah()) {
            let json = serde_json::to_string(&a).unwrap();
            prop_assert_eq!(serde_json::from_str::<Rupiah>(&json).unwrap(), a);
        }
    }
}
