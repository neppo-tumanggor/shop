//! Alamat pengiriman Indonesia yang sudah divalidasi (SPEC-002 C4, Requirement 5).

use std::fmt;

use crate::error::{FieldError, ValidationError};
use crate::text::{NonEmptyString, TextError, collapse_spaces};

const ADDRESS_INVALID: &str = "ADDRESS_INVALID";
const REQUIRED: &str = "REQUIRED";
const TOO_LONG: &str = "TOO_LONG";
const INVALID_FORMAT: &str = "INVALID_FORMAT";

const MAX_RECIPIENT: usize = 100;
const MAX_STREET: usize = 200;
const MAX_REGION: usize = 100;
const MAX_NOTES: usize = 200;

fn invalid(field: &'static str, code: &'static str) -> ValidationError {
    ValidationError::new(ADDRESS_INVALID, vec![FieldError { field, code }])
}

/// Nomor ponsel Indonesia dalam format `+62…` (10–15 digit setelah `+`).
///
/// `Debug` menyamarkan nomor (`+62****1234`); `Display` menampilkan utuh untuk label kirim.
#[derive(Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(transparent))]
pub struct Phone(String);

impl Phone {
    /// Menormalkan dan memeriksa nomor ponsel.
    ///
    /// Spasi, `-`, dan `.` dihapus; awalan `08`, `62`, atau `+62` diubah menjadi `+62…`.
    ///
    /// # Errors
    /// [`ValidationError`] (`ADDRESS_INVALID`, kolom `phone`) bila kosong, berawalan lain,
    /// memuat bukan digit, atau tidak 10–15 digit.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        let compact: String = raw
            .chars()
            .filter(|ch| !matches!(ch, ' ' | '-' | '.'))
            .collect();
        if compact.is_empty() {
            return Err(invalid("phone", REQUIRED));
        }
        let digits = if let Some(rest) = compact.strip_prefix("+62") {
            format!("62{rest}")
        } else if let Some(rest) = compact.strip_prefix("62") {
            format!("62{rest}")
        } else if let Some(rest) = compact.strip_prefix("08") {
            format!("628{rest}")
        } else {
            return Err(invalid("phone", INVALID_FORMAT));
        };
        if !digits.chars().all(|ch| ch.is_ascii_digit()) || !(10..=15).contains(&digits.len()) {
            return Err(invalid("phone", INVALID_FORMAT));
        }
        Ok(Self(format!("+{digits}")))
    }

    /// Nomor utuh dalam format `+62…`.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Phone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for Phone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Nomor sudah dipastikan ASCII, jadi pemotongan per byte aman.
        let tail = &self.0[self.0.len() - 4..];
        write!(f, "Phone(+62****{tail})")
    }
}

/// Kode pos Indonesia: tepat 5 digit.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(transparent))]
pub struct PostalCode(String);

impl PostalCode {
    /// Memeriksa kode pos.
    ///
    /// # Errors
    /// [`ValidationError`] (`ADDRESS_INVALID`, kolom `postal_code`) bila bukan 5 digit `0-9`.
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        let text = raw.trim();
        if text.is_empty() {
            return Err(invalid("postal_code", REQUIRED));
        }
        if text.len() != 5 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(invalid("postal_code", INVALID_FORMAT));
        }
        Ok(Self(text.to_owned()))
    }

    /// Kode pos 5 digit.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Provinsi dan kota/kabupaten yang dinormalkan (huruf kecil, spasi tunggal).
///
/// Dipakai konteks Pengiriman untuk mencocokkan tarif ongkir.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RegionKey {
    province: String,
    city: String,
}

impl RegionKey {
    /// Membuat kunci dari teks provinsi dan kota apa adanya.
    #[must_use]
    pub fn new(province: &str, city: &str) -> Self {
        Self {
            province: collapse_spaces(province).to_lowercase(),
            city: collapse_spaces(city).to_lowercase(),
        }
    }

    /// Provinsi yang dinormalkan.
    #[must_use]
    pub fn province(&self) -> &str {
        &self.province
    }

    /// Kota/kabupaten yang dinormalkan.
    #[must_use]
    pub fn city(&self) -> &str {
        &self.city
    }
}

/// Data alamat mentah dari API; belum divalidasi.
#[derive(Clone)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
pub struct AddressInput {
    /// Nama penerima.
    pub recipient_name: String,
    /// Nomor ponsel (`08…`, `62…`, atau `+62…`).
    pub phone: String,
    /// Alamat jalan.
    pub street: String,
    /// Kecamatan.
    pub district: String,
    /// Kota/kabupaten.
    pub city: String,
    /// Provinsi.
    pub province: String,
    /// Kode pos 5 digit.
    pub postal_code: String,
    /// Catatan untuk kurir (opsional).
    pub notes: Option<String>,
}

impl fmt::Debug for AddressInput {
    // Data mentah berisi data pribadi; jangan sampai masuk log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AddressInput").finish_non_exhaustive()
    }
}

/// Alamat pengiriman yang sudah divalidasi. Hanya bisa dibuat lewat `Address::try_from`.
///
/// ```
/// use shared_kernel::{Address, AddressInput};
/// let input = AddressInput {
///     recipient_name: "Budi Santoso".into(),
///     phone: "0812-3456-7890".into(),
///     street: "Jl. Merdeka No. 1".into(),
///     district: "Gambir".into(),
///     city: "Jakarta Pusat".into(),
///     province: "DKI Jakarta".into(),
///     postal_code: "10110".into(),
///     notes: None,
/// };
/// let address = Address::try_from(input).unwrap();
/// assert_eq!(address.phone().as_str(), "+6281234567890");
/// ```
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(try_from = "AddressInput")
)]
pub struct Address {
    recipient_name: NonEmptyString,
    phone: Phone,
    street: NonEmptyString,
    district: NonEmptyString,
    city: NonEmptyString,
    province: NonEmptyString,
    postal_code: PostalCode,
    notes: Option<NonEmptyString>,
}

/// Memeriksa satu kolom teks dan mencatat kesalahannya.
fn text_field(
    field: &'static str,
    raw: &str,
    max: usize,
    errors: &mut Vec<FieldError>,
) -> Option<NonEmptyString> {
    match NonEmptyString::new(&collapse_spaces(raw), max) {
        Ok(text) => Some(text),
        Err(error) => {
            let code = match error {
                TextError::Empty => REQUIRED,
                TextError::TooLong { .. } => TOO_LONG,
            };
            errors.push(FieldError { field, code });
            None
        }
    }
}

/// Mengubah hasil validasi satu kolom menjadi nilai atau mencatat kesalahannya.
fn collect<T>(result: Result<T, ValidationError>, errors: &mut Vec<FieldError>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            errors.extend(error.fields);
            None
        }
    }
}

impl TryFrom<AddressInput> for Address {
    type Error = ValidationError;

    /// Semua kesalahan dikumpulkan sekaligus agar formulir bisa menandai semua kolom.
    ///
    /// Spasi berlebih dipangkas di semua kolom (rangkaian spasi, termasuk baris baru,
    /// menjadi satu spasi); catatan yang kosong menjadi `None`.
    fn try_from(input: AddressInput) -> Result<Self, Self::Error> {
        let mut errors = Vec::new();
        let recipient_name = text_field(
            "recipient_name",
            &input.recipient_name,
            MAX_RECIPIENT,
            &mut errors,
        );
        let phone = collect(Phone::parse(&input.phone), &mut errors);
        let street = text_field("street", &input.street, MAX_STREET, &mut errors);
        let district = text_field("district", &input.district, MAX_REGION, &mut errors);
        let city = text_field("city", &input.city, MAX_REGION, &mut errors);
        let province = text_field("province", &input.province, MAX_REGION, &mut errors);
        let postal_code = collect(PostalCode::parse(&input.postal_code), &mut errors);
        let notes = match input.notes.as_deref().map(collapse_spaces) {
            Some(text) if !text.is_empty() => text_field("notes", &text, MAX_NOTES, &mut errors),
            _ => None,
        };

        match (
            recipient_name,
            phone,
            street,
            district,
            city,
            province,
            postal_code,
        ) {
            (
                Some(recipient_name),
                Some(phone),
                Some(street),
                Some(district),
                Some(city),
                Some(province),
                Some(postal_code),
            ) if errors.is_empty() => Ok(Self {
                recipient_name,
                phone,
                street,
                district,
                city,
                province,
                postal_code,
                notes,
            }),
            _ => Err(ValidationError::new(ADDRESS_INVALID, errors)),
        }
    }
}

impl Address {
    /// Kunci wilayah (provinsi + kota/kabupaten) untuk mencocokkan tarif ongkir.
    #[must_use]
    pub fn region_key(&self) -> RegionKey {
        RegionKey::new(self.province.as_str(), self.city.as_str())
    }

    /// Nama penerima.
    #[must_use]
    pub fn recipient_name(&self) -> &str {
        self.recipient_name.as_str()
    }

    /// Nomor ponsel.
    #[must_use]
    pub fn phone(&self) -> &Phone {
        &self.phone
    }

    /// Alamat jalan.
    #[must_use]
    pub fn street(&self) -> &str {
        self.street.as_str()
    }

    /// Kecamatan.
    #[must_use]
    pub fn district(&self) -> &str {
        self.district.as_str()
    }

    /// Kota/kabupaten.
    #[must_use]
    pub fn city(&self) -> &str {
        self.city.as_str()
    }

    /// Provinsi.
    #[must_use]
    pub fn province(&self) -> &str {
        self.province.as_str()
    }

    /// Kode pos.
    #[must_use]
    pub fn postal_code(&self) -> &PostalCode {
        &self.postal_code
    }

    /// Catatan untuk kurir, bila ada.
    #[must_use]
    pub fn notes(&self) -> Option<&str> {
        self.notes.as_ref().map(NonEmptyString::as_str)
    }
}

impl fmt::Debug for Address {
    // Hanya data wilayah dan ponsel tersamar; nama dan jalan adalah data pribadi.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Address")
            .field("phone", &self.phone)
            .field("city", &self.city.as_str())
            .field("province", &self.province.as_str())
            .field("postal_code", &self.postal_code.as_str())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn input() -> AddressInput {
        AddressInput {
            recipient_name: "Budi Santoso".into(),
            phone: "0812-3456-7890".into(),
            street: "Jl. Merdeka No. 1".into(),
            district: "Gambir".into(),
            city: "Jakarta Pusat".into(),
            province: "DKI Jakarta".into(),
            postal_code: "10110".into(),
            notes: Some("Titip satpam".into()),
        }
    }

    fn fields(error: &ValidationError) -> Vec<(&'static str, &'static str)> {
        error.fields.iter().map(|f| (f.field, f.code)).collect()
    }

    #[test]
    fn valid_address_is_normalized() {
        let address = Address::try_from(AddressInput {
            recipient_name: "  Budi   Santoso ".into(),
            notes: Some("   ".into()),
            ..input()
        })
        .unwrap();
        assert_eq!(address.recipient_name(), "Budi Santoso");
        assert_eq!(address.phone().as_str(), "+6281234567890");
        assert_eq!(address.street(), "Jl. Merdeka No. 1");
        assert_eq!(address.district(), "Gambir");
        assert_eq!(address.city(), "Jakarta Pusat");
        assert_eq!(address.province(), "DKI Jakarta");
        assert_eq!(address.postal_code().as_str(), "10110");
        assert_eq!(address.notes(), None);
    }

    #[test]
    fn notes_are_kept_when_present() {
        let address = Address::try_from(input()).unwrap();
        assert_eq!(address.notes(), Some("Titip satpam"));
    }

    #[test]
    fn phone_prefixes_normalize_equally() {
        for raw in [
            "081234567890",
            "6281234567890",
            "+6281234567890",
            "+62 812-3456.7890",
        ] {
            assert_eq!(
                Phone::parse(raw).unwrap().as_str(),
                "+6281234567890",
                "{raw}"
            );
        }
    }

    #[test]
    fn phone_length_boundaries() {
        // 10 digit setelah '+' (62 + 8 digit) sah; 9 tidak. 15 sah; 16 tidak.
        assert!(Phone::parse("+62 8123 4567").is_ok());
        assert!(Phone::parse("+62 8123 456").is_err());
        assert!(Phone::parse(&format!("+62{}", "8".repeat(13))).is_ok());
        assert!(Phone::parse(&format!("+62{}", "8".repeat(14))).is_err());
    }

    #[test]
    fn phone_rejects_bad_formats() {
        for raw in [
            "",
            "   ",
            "0212345678",
            "+1 555 123 4567",
            "08abc4567890",
            "+62+812345678",
        ] {
            let error = Phone::parse(raw).unwrap_err();
            assert_eq!(error.code, "ADDRESS_INVALID");
            assert_eq!(error.fields[0].field, "phone");
        }
        assert_eq!(Phone::parse("").unwrap_err().fields[0].code, "REQUIRED");
    }

    #[test]
    fn debug_masks_phone() {
        let address = Address::try_from(input()).unwrap();
        let debug = format!("{address:?} {:?} {:?}", address.phone(), input());
        assert!(debug.contains("Address") && debug.contains("AddressInput"));
        assert!(debug.contains("+62****7890"));
        assert!(!debug.contains("81234567890"));
        assert!(!debug.contains("Budi"));
        assert!(!debug.contains("Merdeka"));
        assert_eq!(address.phone().to_string(), "+6281234567890");
    }

    #[test]
    fn postal_code_must_be_five_digits() {
        assert!(PostalCode::parse("10110").is_ok());
        assert!(PostalCode::parse(" 10110 ").is_ok());
        for bad in ["1011", "101100", "1011a", "１０１１０", "10 10"] {
            assert_eq!(
                fields(&PostalCode::parse(bad).unwrap_err()),
                vec![("postal_code", "INVALID_FORMAT")],
                "{bad}"
            );
        }
        assert_eq!(
            PostalCode::parse("").unwrap_err().fields[0].code,
            "REQUIRED"
        );
    }

    #[test]
    fn all_errors_are_reported_together() {
        let error = Address::try_from(AddressInput {
            recipient_name: " ".into(),
            phone: "123".into(),
            street: String::new(),
            district: String::new(),
            city: String::new(),
            province: String::new(),
            postal_code: "12".into(),
            notes: None,
        })
        .unwrap_err();
        assert_eq!(error.code, "ADDRESS_INVALID");
        assert_eq!(
            fields(&error),
            vec![
                ("recipient_name", "REQUIRED"),
                ("phone", "INVALID_FORMAT"),
                ("street", "REQUIRED"),
                ("district", "REQUIRED"),
                ("city", "REQUIRED"),
                ("province", "REQUIRED"),
                ("postal_code", "INVALID_FORMAT"),
            ]
        );
    }

    #[test]
    fn length_limits_are_enforced_at_the_boundary() {
        let ok = |f: fn(&mut AddressInput, String), n: usize| {
            let mut a = input();
            f(&mut a, "a".repeat(n));
            Address::try_from(a)
        };
        assert!(ok(|a, s| a.recipient_name = s, 100).is_ok());
        assert!(ok(|a, s| a.recipient_name = s, 101).is_err());
        assert!(ok(|a, s| a.street = s, 200).is_ok());
        assert!(ok(|a, s| a.street = s, 201).is_err());
        assert!(ok(|a, s| a.district = s, 100).is_ok());
        assert!(ok(|a, s| a.district = s, 101).is_err());
        assert!(ok(|a, s| a.city = s, 100).is_ok());
        assert!(ok(|a, s| a.city = s, 101).is_err());
        assert!(ok(|a, s| a.province = s, 100).is_ok());
        assert!(ok(|a, s| a.province = s, 101).is_err());
        assert!(ok(|a, s| a.notes = Some(s), 200).is_ok());
        let error = ok(|a, s| a.notes = Some(s), 201).unwrap_err();
        assert_eq!(fields(&error), vec![("notes", "TOO_LONG")]);
    }

    #[test]
    fn region_key_ignores_case_and_spacing() {
        let a = RegionKey::new("DKI  Jakarta", " Jakarta   Pusat ");
        let b = RegionKey::new("dki jakarta", "JAKARTA PUSAT");
        assert_eq!(a, b);
        assert_eq!(a.province(), "dki jakarta");
        assert_eq!(a.city(), "jakarta pusat");
        assert_eq!(Address::try_from(input()).unwrap().region_key(), a);
    }

    #[test]
    fn json_roundtrip_and_validation_on_read() {
        let address = Address::try_from(input()).unwrap();
        let json = serde_json::to_string(&address).unwrap();
        assert!(json.contains("\"phone\":\"+6281234567890\""));
        assert_eq!(serde_json::from_str::<Address>(&json).unwrap(), address);
        let bad = json.replace("10110", "1");
        assert!(serde_json::from_str::<Address>(&bad).is_err());
    }

    #[test]
    fn input_deserializes_with_optional_notes() {
        let json = r#"{"recipient_name":"A","phone":"081234567890","street":"S","district":"D",
            "city":"C","province":"P","postal_code":"12345"}"#;
        let input: AddressInput = serde_json::from_str(json).unwrap();
        assert!(Address::try_from(input).is_ok());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        // P8
        #[test]
        fn p8_phone_normalization_is_idempotent(tail in "[0-9]{8,13}") {
            let forms = [format!("08{tail}"), format!("628{tail}"), format!("+628{tail}")];
            let results: Vec<_> = forms.iter().map(|raw| Phone::parse(raw)).collect();
            // Ketiga awalan untuk nomor yang sama memberi hasil sama.
            prop_assert_eq!(&results[0], &results[1]);
            prop_assert_eq!(&results[1], &results[2]);
            if let Ok(phone) = &results[0] {
                prop_assert_eq!(&Phone::parse(phone.as_str()).unwrap(), phone);
            }
        }

        // P9
        #[test]
        fn p9_region_key_stable(
            province in "[a-zA-Z]{1,10}( [a-zA-Z]{1,10}){0,2}",
            city in "[a-zA-Z]{1,10}( [a-zA-Z]{1,10}){0,2}",
            pad in " {1,4}",
        ) {
            let loud = RegionKey::new(
                &format!("{pad}{}{pad}", province.to_uppercase().replace(' ', &pad)),
                &format!("{pad}{}{pad}", city.to_uppercase().replace(' ', &pad)),
            );
            prop_assert_eq!(loud, RegionKey::new(&province.to_lowercase(), &city.to_lowercase()));
        }

        // P10
        #[test]
        fn p10_arbitrary_input_never_panics_and_valid_results_obey_rules(
            name in ".{0,120}", phone in ".{0,25}", street in ".{0,220}",
            district in ".{0,120}", city in ".{0,120}", province in ".{0,120}",
            postal in ".{0,8}", notes in proptest::option::of(".{0,220}"),
        ) {
            let result = Address::try_from(AddressInput {
                recipient_name: name, phone, street, district, city, province,
                postal_code: postal, notes,
            });
            if let Ok(a) = result {
                let within = |s: &str, max: usize| {
                    !s.is_empty() && s.chars().count() <= max && s == collapse_spaces(s)
                };
                prop_assert!(within(a.recipient_name(), 100));
                prop_assert!(within(a.street(), 200));
                prop_assert!(within(a.district(), 100));
                prop_assert!(within(a.city(), 100));
                prop_assert!(within(a.province(), 100));
                prop_assert!(a.notes().is_none_or(|n| within(n, 200)));
                prop_assert!(a.phone().as_str().starts_with("+62"));
                prop_assert!((10..=15).contains(&(a.phone().as_str().len() - 1)));
                prop_assert!(a.postal_code().as_str().len() == 5
                    && a.postal_code().as_str().bytes().all(|b| b.is_ascii_digit()));
            }
        }
    }
}
