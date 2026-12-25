//! Kata kunci pencarian, rentang harga, dan skor relevansi (SPEC-013 C1, Requirement 4 dan 5).
//!
//! Semua fungsi murni. Normalisasi (NFKC lalu huruf kecil) dicerminkan di SQL oleh kolom turunan
//! `name_search`; pola `LIKE` meng-escape `\`, `%`, dan `_` sehingga ketiganya menjadi huruf biasa.

use shared_kernel::{FieldError, Rupiah, ValidationError};
use unicode_normalization::UnicodeNormalization;

use super::listing::contains_pattern;

/// Panjang minimum kata kunci (titik kode, setelah dinormalisasi).
pub const QUERY_MIN: usize = 2;
/// Panjang maksimum kata kunci (titik kode, setelah dinormalisasi).
pub const QUERY_MAX: usize = 80;
/// Jumlah kata unik maksimum.
pub const WORDS_MAX: usize = 8;

/// Pergeseran skor pada nilai kursor relevansi: `skor × 2^56 + mikrodetik created_at`.
const SCORE_SHIFT: u32 = 56;

fn invalid(field: &'static str, code: &'static str) -> ValidationError {
    ValidationError::new("VALIDATION_FAILED", vec![FieldError { field, code }])
}

/// Normalisasi teks yang dicocokkan: NFKC lalu huruf kecil (urutan sama dengan kolom `name_search`).
#[must_use]
pub fn normalize_text(raw: &str) -> String {
    raw.nfkc().collect::<String>().to_lowercase()
}

/// Kata kunci pencarian yang sudah dinormalisasi: 1 sampai 8 kata unik.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    words: Vec<String>,
    phrase: String,
}

impl SearchQuery {
    /// Membentuk kata kunci dari masukan mentah.
    ///
    /// # Errors
    ///
    /// [`ValidationError`] pada kolom `q`: `OUT_OF_RANGE` (panjang di luar 2 sampai 80 titik kode
    /// atau lebih dari 8 kata unik) atau `INVALID` (memuat karakter kontrol).
    pub fn parse(raw: &str) -> Result<Self, ValidationError> {
        let normalized = normalize_text(raw);
        if normalized.chars().any(char::is_control) {
            return Err(invalid("q", "INVALID"));
        }
        let phrase = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
        let length = phrase.chars().count();
        if !(QUERY_MIN..=QUERY_MAX).contains(&length) {
            return Err(invalid("q", "OUT_OF_RANGE"));
        }
        let mut words: Vec<String> = Vec::new();
        for word in phrase.split(' ') {
            if !words.iter().any(|w| w == word) {
                words.push(word.to_owned());
            }
        }
        if words.len() > WORDS_MAX {
            return Err(invalid("q", "OUT_OF_RANGE"));
        }
        Ok(Self { words, phrase })
    }

    /// Kata unik menurut urutan kemunculan.
    #[must_use]
    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// Kalimat ternormalisasi (spasi tunggal).
    #[must_use]
    pub fn phrase(&self) -> &str {
        &self.phrase
    }

    /// Pola `LIKE` "mengandung" untuk tiap kata.
    #[must_use]
    pub fn word_patterns(&self) -> Vec<String> {
        self.words.iter().map(|w| contains_pattern(w)).collect()
    }

    /// Pola `LIKE` "diawali" untuk seluruh kalimat.
    #[must_use]
    pub fn prefix(&self) -> String {
        prefix_pattern(&self.phrase)
    }
}

/// Pola `LIKE` "diawali teks": `teks%` dengan `\`, `%`, dan `_` di-escape. Pasangan
/// [`contains_pattern`].
#[must_use]
pub fn prefix_pattern(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 1);
    for c in raw.chars() {
        if matches!(c, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('%');
    out
}

/// Rentang harga inklusif untuk filter varian aktif (Requirement 4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PriceRange {
    /// Batas bawah.
    pub min: Option<Rupiah>,
    /// Batas atas.
    pub max: Option<Rupiah>,
}

impl PriceRange {
    /// Membentuk rentang dari nilai mentah.
    ///
    /// # Errors
    ///
    /// [`ValidationError`] pada kolom `price_min` atau `price_max` (`OUT_OF_RANGE` bila negatif),
    /// atau `price_min` (`INVALID`) bila `price_min > price_max`.
    pub fn new(min: Option<i64>, max: Option<i64>) -> Result<Self, ValidationError> {
        let convert = |value: Option<i64>, field: &'static str| {
            value
                .map(|v| Rupiah::new(v).map_err(|_| invalid(field, "OUT_OF_RANGE")))
                .transpose()
        };
        let min = convert(min, "price_min")?;
        let max = convert(max, "price_max")?;
        if let (Some(low), Some(high)) = (min, max)
            && low > high
        {
            return Err(invalid("price_min", "INVALID"));
        }
        Ok(Self { min, max })
    }

    /// Benar bila tidak ada batas.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }

    /// Benar bila `price` berada dalam rentang.
    #[must_use]
    pub fn contains(&self, price: Rupiah) -> bool {
        self.min.is_none_or(|m| price >= m) && self.max.is_none_or(|m| price <= m)
    }
}

/// Skor relevansi nama produk: 2 bila diawali kalimat kunci, 1 bila semua kata ada di nama, 0 bila
/// tidak. Cermin `CASE` di SQL.
#[must_use]
pub fn relevance(name: &str, query: &SearchQuery) -> u8 {
    let name = normalize_text(name);
    if name.starts_with(query.phrase()) {
        2
    } else {
        u8::from(query.words().iter().all(|w| name.contains(w.as_str())))
    }
}

/// Nilai kunci urut relevansi: `skor × 2^56 + mikrodetik`. Mikrodetik saat ini ≈ 1,8 × 10^15,
/// jauh di bawah 2^56, sehingga urutan nilai sama dengan urutan (skor, waktu).
#[must_use]
pub fn relevance_value(score: u8, micros: i64) -> i64 {
    (i64::from(score) << SCORE_SHIFT) + micros
}

/// Kebalikan [`relevance_value`]: `(skor, mikrodetik)`.
#[must_use]
pub fn split_relevance_value(value: i64) -> (u8, i64) {
    let micros = value & ((1_i64 << SCORE_SHIFT) - 1);
    let score = u8::try_from(value >> SCORE_SHIFT).unwrap_or(u8::MAX);
    (score, micros)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn parse_normalizes_and_dedupes() {
        let q = SearchQuery::parse("  Kaos   POLOS kaos ").unwrap();
        assert_eq!(q.words(), ["kaos", "polos"]);
        assert_eq!(q.phrase(), "kaos polos kaos");
    }

    #[test]
    fn parse_rejects_bounds_and_controls() {
        assert!(SearchQuery::parse("a").is_err());
        assert!(SearchQuery::parse(" a ").is_err());
        assert!(SearchQuery::parse(&"a".repeat(81)).is_err());
        assert!(SearchQuery::parse(&"a".repeat(80)).is_ok());
        assert!(SearchQuery::parse("ka\u{0}os").is_err());
        assert!(SearchQuery::parse("ka\tos").is_err());
        assert!(SearchQuery::parse("a b c d e f g h i").is_err());
        assert!(SearchQuery::parse("a a a a a a a a a b").is_ok());
        assert!(SearchQuery::parse("ab ab ab ab ab ab ab ab ab ab").is_ok());
    }

    #[test]
    fn parse_error_names_field_q() {
        let e = SearchQuery::parse("").unwrap_err();
        assert_eq!(e.fields[0].field, "q");
        assert_eq!(e.fields[0].code, "OUT_OF_RANGE");
        let e = SearchQuery::parse("a\u{7}b").unwrap_err();
        assert_eq!(e.fields[0].code, "INVALID");
    }

    #[test]
    fn patterns_escape_wildcards() {
        assert_eq!(prefix_pattern("100%_a\\"), "100\\%\\_a\\\\%");
        let q = SearchQuery::parse("50% off_").unwrap();
        assert_eq!(q.word_patterns(), ["%50\\%%", "%off\\_%"]);
        assert_eq!(q.prefix(), "50\\% off\\_%");
    }

    #[test]
    fn price_range_rules() {
        assert!(PriceRange::new(None, None).unwrap().is_empty());
        assert!(PriceRange::new(Some(0), Some(0)).is_ok());
        assert_eq!(
            PriceRange::new(Some(-1), None).unwrap_err().fields[0].field,
            "price_min"
        );
        assert_eq!(
            PriceRange::new(None, Some(-1)).unwrap_err().fields[0].field,
            "price_max"
        );
        let e = PriceRange::new(Some(10), Some(9)).unwrap_err();
        assert_eq!(e.fields[0].field, "price_min");
        let r = PriceRange::new(Some(10), Some(20)).unwrap();
        assert!(r.contains(Rupiah::new(10).unwrap()));
        assert!(r.contains(Rupiah::new(20).unwrap()));
        assert!(!r.contains(Rupiah::new(9).unwrap()));
        assert!(!r.contains(Rupiah::new(21).unwrap()));
    }

    #[test]
    fn price_range_is_empty_only_without_any_bound() {
        assert!(PriceRange::new(None, None).unwrap().is_empty());
        assert!(!PriceRange::new(Some(1), None).unwrap().is_empty());
        assert!(!PriceRange::new(None, Some(1)).unwrap().is_empty());
        assert!(!PriceRange::new(Some(1), Some(2)).unwrap().is_empty());
    }

    #[test]
    fn parse_allows_exactly_the_maximum_number_of_words() {
        let eight = "a1 b2 c3 d4 e5 f6 g7 h8";
        assert_eq!(SearchQuery::parse(eight).unwrap().words().len(), WORDS_MAX);
        let nine = format!("{eight} i9");
        assert_eq!(
            SearchQuery::parse(&nine).unwrap_err().fields[0].code,
            "OUT_OF_RANGE"
        );
    }

    #[test]
    fn relevance_groups() {
        let q = SearchQuery::parse("kaos pol").unwrap();
        assert_eq!(relevance("Kaos Polos", &q), 2);
        let q = SearchQuery::parse("polos kaos").unwrap();
        assert_eq!(relevance("Kaos Polos", &q), 1);
        assert_eq!(relevance("Celana", &q), 0);
    }

    proptest! {
        /// TC-162 / P4: `parse` total; hasil sah atau galat pada `q`; normalisasi dua kali sama.
        #[test]
        fn parse_is_total_and_idempotent(raw in "\\PC{0,100}") {
            match SearchQuery::parse(&raw) {
                Ok(q) => {
                    prop_assert!((1..=WORDS_MAX).contains(&q.words().len()));
                    prop_assert!(q.words().iter().all(|w| !w.is_empty() && !w.contains(char::is_whitespace)));
                    prop_assert!((QUERY_MIN..=QUERY_MAX).contains(&q.phrase().chars().count()));
                    let again = SearchQuery::parse(q.phrase());
                    // Teks hasil huruf kecil tertentu (mis. `İ`) bisa berubah pada NFKC kedua; untuk
                    // semua teks lain hasilnya identik.
                    if let Ok(again) = again
                        && normalize_text(q.phrase()) == q.phrase()
                    {
                        prop_assert_eq!(again, q);
                    }
                }
                Err(e) => {
                    prop_assert_eq!(e.fields.len(), 1);
                    prop_assert_eq!(e.fields[0].field, "q");
                }
            }
        }

        /// TC-162 / P3: penyandian skor dan waktu mempertahankan urutan dan dapat dibaca kembali.
        #[test]
        fn relevance_value_preserves_order(
            s1 in 0u8..=2, s2 in 0u8..=2,
            t1 in 946_684_800_000_000_i64..7_258_118_400_000_000,
            t2 in 946_684_800_000_000_i64..7_258_118_400_000_000,
        ) {
            let (a, b) = (relevance_value(s1, t1), relevance_value(s2, t2));
            prop_assert_eq!((s1, t1).cmp(&(s2, t2)), a.cmp(&b));
            prop_assert_eq!(split_relevance_value(a), (s1, t1));
        }

        /// Pencocokan `contains` dalam Rust tidak pernah memperlakukan `%`, `_`, `\` sebagai wildcard.
        #[test]
        fn relevance_matches_literal_text(name in "[a-z%_\\\\]([a-z%_\\\\]| [a-z%_\\\\]){1,10}") {
            if let Ok(q) = SearchQuery::parse(&name) {
                prop_assert_eq!(relevance(&name, &q), 2);
            }
        }
    }
}
