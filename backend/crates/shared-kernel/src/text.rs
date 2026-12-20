//! String tak kosong dan helper normalisasi spasi (SPEC-002 C5, Requirement 6).

use crate::error::{DomainError, ErrorKind};

/// Kesalahan membuat [`NonEmptyString`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TextError {
    /// Teks kosong setelah dipangkas.
    #[error("teks tidak boleh kosong")]
    Empty,
    /// Teks melebihi batas karakter.
    #[error("teks melebihi {max} karakter")]
    TooLong {
        /// Batas panjang dalam karakter.
        max: usize,
    },
}

impl DomainError for TextError {
    fn code(&self) -> &'static str {
        "TEXT_INVALID"
    }

    fn kind(&self) -> ErrorKind {
        ErrorKind::Validation
    }
}

/// Teks yang sudah dipangkas, tidak kosong, dan tidak melebihi batas karakter.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize), serde(transparent))]
pub struct NonEmptyString(String);

impl NonEmptyString {
    /// Membuat teks tak kosong; spasi di tepi dipangkas, panjang dihitung dalam karakter.
    ///
    /// # Errors
    /// [`TextError::Empty`] bila kosong setelah dipangkas, [`TextError::TooLong`] bila
    /// lebih dari `max_chars` karakter.
    pub fn new(text: &str, max_chars: usize) -> Result<Self, TextError> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(TextError::Empty);
        }
        if trimmed.chars().count() > max_chars {
            return Err(TextError::TooLong { max: max_chars });
        }
        Ok(Self(trimmed.to_owned()))
    }

    /// Isi teks.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for NonEmptyString {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for NonEmptyString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Memangkas tepi dan menyatukan rangkaian spasi menjadi satu spasi.
pub(crate) fn collapse_spaces(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn trims_and_keeps_text() {
        assert_eq!(
            NonEmptyString::new("  Budi  ", 10).unwrap().as_str(),
            "Budi"
        );
    }

    #[test]
    fn rejects_empty_and_blank() {
        assert_eq!(NonEmptyString::new("", 10), Err(TextError::Empty));
        assert_eq!(NonEmptyString::new(" \t\n", 10), Err(TextError::Empty));
    }

    #[test]
    fn counts_characters_not_bytes() {
        // 3 emoji = 12 byte tetapi 3 karakter.
        assert!(NonEmptyString::new("😀😀😀", 3).is_ok());
        assert_eq!(
            NonEmptyString::new("😀😀😀😀", 3),
            Err(TextError::TooLong { max: 3 })
        );
    }

    #[test]
    fn boundary_is_inclusive() {
        assert!(NonEmptyString::new("abc", 3).is_ok());
        assert!(NonEmptyString::new("abcd", 3).is_err());
    }

    #[test]
    fn error_contract() {
        assert_eq!(TextError::Empty.code(), "TEXT_INVALID");
        assert_eq!(TextError::Empty.kind(), ErrorKind::Validation);
        assert_eq!(
            TextError::TooLong { max: 2 }.to_string(),
            "teks melebihi 2 karakter"
        );
    }

    #[test]
    fn display_and_as_ref() {
        let text = NonEmptyString::new("abc", 5).unwrap();
        assert_eq!(text.to_string(), "abc");
        assert_eq!(text.as_ref(), "abc");
    }

    #[test]
    fn collapse_spaces_works() {
        assert_eq!(collapse_spaces("  a   b \n c "), "a b c");
        assert_eq!(collapse_spaces("   "), "");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]
        #[test]
        fn never_panics_and_respects_limit(s in ".*", max in 0usize..50) {
            if let Ok(text) = NonEmptyString::new(&s, max) {
                prop_assert!(!text.as_str().is_empty());
                prop_assert!(text.as_str().chars().count() <= max);
            }
        }
    }
}
