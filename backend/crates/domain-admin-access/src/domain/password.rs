//! Kebijakan kata sandi (SPEC-006 C2, Requirement 3.2 dan 3.3). Murni, tanpa I/O.

use std::collections::HashSet;
use std::fmt;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;

/// Panjang minimum dalam titik kode setelah NFKC.
pub const MIN_LEN: usize = 12;
/// Panjang maksimum dalam titik kode setelah NFKC.
pub const MAX_LEN: usize = 128;

/// Daftar 1.000 kata sandi umum, satu per baris, huruf kecil.
const COMMON_LIST: &str = include_str!("common_passwords.txt");

/// Aturan yang bisa dilanggar sebuah kata sandi. Tidak pernah membawa nilai masukan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PasswordRule {
    /// Kurang dari 12 karakter.
    TooShort,
    /// Lebih dari 128 karakter.
    TooLong,
    /// Sama dengan email pemiliknya.
    SameAsEmail,
    /// Sama dengan nama pemiliknya.
    SameAsName,
    /// Ada dalam daftar kata sandi umum.
    TooCommon,
    /// Sama dengan kata sandi saat ini (hanya saat mengganti).
    SameAsCurrent,
}

impl PasswordRule {
    /// Kode kesalahan kolom untuk API.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::TooShort => "TOO_SHORT",
            Self::TooLong => "TOO_LONG",
            Self::SameAsEmail => "SAME_AS_EMAIL",
            Self::SameAsName => "SAME_AS_NAME",
            Self::TooCommon => "TOO_COMMON",
            Self::SameAsCurrent => "SAME_AS_CURRENT",
        }
    }
}

/// Normalisasi NFKC sebelum hash, verifikasi, dan pemeriksaan kebijakan (Requirement 3.3).
#[must_use]
pub fn normalize_password(raw: &str) -> String {
    raw.nfkc().collect()
}

fn common_set() -> &'static HashSet<String> {
    static SET: OnceLock<HashSet<String>> = OnceLock::new();
    SET.get_or_init(|| {
        COMMON_LIST
            .lines()
            .map(|line| normalize_password(line.trim()).to_lowercase())
            .filter(|line| !line.is_empty())
            .collect()
    })
}

/// Banyak entri unik dalam daftar kata sandi umum bawaan.
#[must_use]
pub fn common_password_count() -> usize {
    common_set().len()
}

/// Kebijakan kata sandi baru: hanya panjang, bukan identitas, dan bukan kata sandi umum. Tanpa
/// aturan komposisi (huruf besar, angka, simbol).
#[derive(Debug, Clone, Copy)]
pub struct PasswordPolicy;

impl PasswordPolicy {
    /// Memeriksa `candidate` terhadap semua aturan dan mengembalikan semua yang dilanggar.
    ///
    /// Tidak pernah panic untuk string apa pun. Perbandingan dengan email dan nama tidak
    /// membedakan huruf besar/kecil dan memakai bentuk NFKC.
    ///
    /// # Errors
    ///
    /// [`PasswordError`] berisi aturan yang dilanggar (tanpa nilai kata sandi).
    pub fn check(candidate: &str, email: &str, name: &str) -> Result<(), PasswordError> {
        let normalized = normalize_password(candidate);
        let lowered = normalized.to_lowercase();
        let length = normalized.chars().count();
        let mut rules = Vec::new();
        if length < MIN_LEN {
            rules.push(PasswordRule::TooShort);
        }
        if length > MAX_LEN {
            rules.push(PasswordRule::TooLong);
        }
        if same_text(&lowered, email) {
            rules.push(PasswordRule::SameAsEmail);
        }
        if same_text(&lowered, name) {
            rules.push(PasswordRule::SameAsName);
        }
        if common_set().contains(&lowered) {
            rules.push(PasswordRule::TooCommon);
        }
        if rules.is_empty() {
            Ok(())
        } else {
            Err(PasswordError { rules })
        }
    }
}

fn same_text(lowered_candidate: &str, other: &str) -> bool {
    let other: String = other.nfkc().collect::<String>().to_lowercase();
    let other = other.trim();
    !other.is_empty() && lowered_candidate == other
}

/// Kata sandi melanggar satu atau lebih aturan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordError {
    /// Aturan yang dilanggar, urut tetap.
    pub rules: Vec<PasswordRule>,
}

impl fmt::Display for PasswordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("kata sandi melanggar aturan")?;
        for (index, rule) in self.rules.iter().enumerate() {
            f.write_str(if index == 0 { ": " } else { ", " })?;
            f.write_str(rule.code())?;
        }
        Ok(())
    }
}

impl std::error::Error for PasswordError {}

/// Hash kata sandi berformat PHC. `Debug` disamarkan (Requirement 1.4).
#[derive(Clone, PartialEq, Eq)]
pub struct PasswordHash(String);

impl PasswordHash {
    /// Membungkus teks PHC dari database atau hasil hash.
    #[must_use]
    pub fn from_phc(phc: impl Into<String>) -> Self {
        Self(phc.into())
    }

    /// Teks PHC untuk disimpan atau diverifikasi.
    #[must_use]
    pub fn as_phc(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PasswordHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PasswordHash(***)")
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const EMAIL: &str = "pemilik@contoh.com";
    const NAME: &str = "Siti Rahayu Wijaya";

    /// Fixture bersama dengan frontend (SPEC-007 P10): aturan panjang harus sama di kedua sisi.
    #[test]
    fn length_rule_matches_the_shared_frontend_fixture() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../tools/fixtures/password-length.json"
        ))
        .unwrap();
        let cases = fixture["cases"].as_array().unwrap();
        assert!(cases.len() > 8);
        for case in cases {
            let text = case["text"].as_str().unwrap();
            let expected_len = usize::try_from(case["length"].as_u64().unwrap()).unwrap();
            let expected_ok = case["ok"].as_bool().unwrap();
            assert_eq!(
                normalize_password(text).chars().count(),
                expected_len,
                "{}",
                case["name"]
            );
            let rules = PasswordPolicy::check(text, EMAIL, NAME)
                .err()
                .map_or_default(|error| error.rules);
            let length_ok =
                !rules.contains(&PasswordRule::TooShort) && !rules.contains(&PasswordRule::TooLong);
            assert_eq!(length_ok, expected_ok, "{}", case["name"]);
        }
    }

    #[test]
    fn the_common_list_has_exactly_one_thousand_entries() {
        assert_eq!(common_password_count(), 1000);
    }

    #[test]
    fn boundaries_are_inclusive_at_12_and_128() {
        let ok =
            |n: usize| PasswordPolicy::check(&"k".repeat(n).replace("kkkk", "kqzx"), EMAIL, NAME);
        assert_eq!(ok(11).unwrap_err().rules, vec![PasswordRule::TooShort]);
        assert!(ok(12).is_ok());
        assert!(ok(128).is_ok());
        assert_eq!(ok(129).unwrap_err().rules, vec![PasswordRule::TooLong]);
    }

    #[test]
    fn length_counts_code_points_after_nfkc() {
        // 12 emoji = 12 titik kode (tetapi 48 byte).
        assert!(PasswordPolicy::check(&"🔑".repeat(12), EMAIL, NAME).is_ok());
        assert!(PasswordPolicy::check(&"🔑".repeat(11), EMAIL, NAME).is_err());
        // "ｋｋｋｋ" lebar penuh dinormalkan menjadi "kkkk" (NFKC) tetapi panjang tetap sama;
        // "ﬁ" (ligatur) menjadi dua huruf, sehingga 6 ligatur = 12 karakter.
        assert!(PasswordPolicy::check(&"ﬁ".repeat(6), EMAIL, NAME).is_ok());
    }

    #[test]
    fn identity_and_common_passwords_are_rejected_case_insensitively() {
        assert_eq!(
            PasswordPolicy::check("PEMILIK@contoh.com", EMAIL, NAME)
                .unwrap_err()
                .rules,
            vec![PasswordRule::SameAsEmail]
        );
        assert_eq!(
            PasswordPolicy::check("siti rahayu wijaya", EMAIL, NAME)
                .unwrap_err()
                .rules,
            vec![PasswordRule::SameAsName]
        );
        let common = COMMON_LIST.lines().find(|l| l.len() >= MIN_LEN).unwrap();
        assert_eq!(
            PasswordPolicy::check(&common.to_uppercase(), EMAIL, NAME)
                .unwrap_err()
                .rules,
            vec![PasswordRule::TooCommon]
        );
    }

    #[test]
    fn no_composition_rules_and_unicode_is_accepted() {
        assert!(PasswordPolicy::check("semuahurufkecilpanjang", EMAIL, NAME).is_ok());
        assert!(PasswordPolicy::check("kata sandi dengan spasi", EMAIL, NAME).is_ok());
        assert!(PasswordPolicy::check("パスワードは長いほうが安全です", EMAIL, NAME).is_ok());
    }

    #[test]
    fn an_empty_identity_never_matches_an_empty_password() {
        let error = PasswordPolicy::check("", "", "").unwrap_err();
        assert_eq!(error.rules, vec![PasswordRule::TooShort]);
    }

    #[test]
    fn several_rules_are_reported_together_without_the_value() {
        let error =
            PasswordPolicy::check("pemilik@contoh.com", "pemilik@contoh.com", "").unwrap_err();
        assert!(error.rules.contains(&PasswordRule::SameAsEmail));
        let text = error.to_string();
        assert!(text.contains("SAME_AS_EMAIL") && !text.contains("pemilik"));
    }

    #[test]
    fn hash_debug_is_masked() {
        let hash = PasswordHash::from_phc("$argon2id$v=19$rahasia");
        assert_eq!(format!("{hash:?}"), "PasswordHash(***)");
        assert_eq!(hash.as_phc(), "$argon2id$v=19$rahasia");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        // P2: tidak pernah panic; diterima tepat bila 12–128 titik kode (NFKC), bukan identitas,
        // dan tidak umum.
        #[test]
        fn p2_accepted_iff_all_rules_hold(
            candidate in "\\PC{0,200}",
            email in "[a-z]{0,8}@[a-z]{0,6}\\.com",
            name in "\\PC{0,20}",
        ) {
            let normalized = normalize_password(&candidate);
            let lowered = normalized.to_lowercase();
            let length = normalized.chars().count();
            let expected_ok = (MIN_LEN..=MAX_LEN).contains(&length)
                && !same_text(&lowered, &email)
                && !same_text(&lowered, &name)
                && !common_set().contains(&lowered);
            prop_assert_eq!(PasswordPolicy::check(&candidate, &email, &name).is_ok(), expected_ok);
        }

        #[test]
        fn p2_huge_inputs_do_not_panic(len in 100_000usize..120_000) {
            let huge = "ж".repeat(len);
            prop_assert_eq!(
                PasswordPolicy::check(&huge, EMAIL, NAME).unwrap_err().rules,
                vec![PasswordRule::TooLong]
            );
        }
    }
}
