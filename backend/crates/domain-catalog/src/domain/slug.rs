//! Pembuatan dan validasi slug kategori (SPEC-010 Requirement 3).

use std::collections::HashSet;

use shared_kernel::{FieldError, ValidationError};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Panjang maksimum slug.
pub const SLUG_MAX: usize = 80;

/// Slug pengganti bila nama tidak menghasilkan satu huruf atau angka pun.
pub const FALLBACK_SLUG: &str = "kategori";

/// Huruf Latin khusus yang tidak terurai oleh NFKD; tabel tetap tanpa pustaka transliterasi.
fn special(c: char) -> Option<&'static str> {
    Some(match c {
        'ß' => "ss",
        'æ' => "ae",
        'œ' => "oe",
        'ø' => "o",
        'đ' | 'ð' => "d",
        'ł' => "l",
        'þ' => "th",
        'ı' => "i",
        _ => return None,
    })
}

/// Membuat slug dari nama (Requirement 3.1): NFKD, tanpa tanda diakritik, huruf kecil, semua
/// urutan karakter di luar `[a-z0-9]` menjadi satu `-`, tanpa `-` di tepi, paling banyak 80
/// karakter; hasil kosong menjadi [`FALLBACK_SLUG`]. Deterministik dan idempoten.
#[must_use]
pub fn slugify(name: &str) -> String {
    slugify_with_fallback(name, FALLBACK_SLUG)
}

/// Seperti [`slugify`], tetapi hasil kosong menjadi `fallback` (produk memakai `produk`,
/// SPEC-011 Requirement 3.1). `fallback` harus slug yang sah.
#[must_use]
pub fn slugify_with_fallback(name: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for c in name.nfkd().filter(|c| !is_combining_mark(*c)) {
        for lower in c.to_lowercase() {
            let mapped: &str;
            let mut buf = [0_u8; 4];
            if let Some(text) = special(lower) {
                mapped = text;
            } else {
                mapped = lower.encode_utf8(&mut buf);
            }
            for ch in mapped.chars() {
                if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
                    if pending_dash && !out.is_empty() {
                        out.push('-');
                    }
                    pending_dash = false;
                    out.push(ch);
                } else {
                    pending_dash = true;
                }
            }
        }
    }
    out.truncate(SLUG_MAX);
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Memeriksa slug eksplisit terhadap pola `^[a-z0-9]+(-[a-z0-9]+)*$` dengan panjang 1 sampai 80
/// (Requirement 3.3).
///
/// # Errors
///
/// [`ValidationError`] pada kolom `slug` dengan kode `REQUIRED`, `TOO_LONG`, atau `INVALID_FORMAT`.
pub fn validate_slug(slug: &str) -> Result<(), ValidationError> {
    let code = if slug.is_empty() {
        "REQUIRED"
    } else if slug.len() > SLUG_MAX {
        "TOO_LONG"
    } else if !matches_pattern(slug) {
        "INVALID_FORMAT"
    } else {
        return Ok(());
    };
    Err(ValidationError::new(
        "VALIDATION_FAILED",
        vec![FieldError {
            field: "slug",
            code,
        }],
    ))
}

fn matches_pattern(slug: &str) -> bool {
    slug.split('-').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    })
}

/// Slug unik: `base` bila belum terpakai, selain itu `base-2`, `base-3`, … (Requirement 3.2).
/// `base` dipotong seperlunya agar total tetap paling banyak 80 karakter.
#[must_use]
#[allow(clippy::implicit_hasher)] // Himpunan kecil (≤ 500); API sederhana lebih berharga.
pub fn unique_slug(base: &str, taken: &HashSet<String>) -> String {
    let base = if validate_slug(base).is_ok() {
        base
    } else {
        FALLBACK_SLUG
    };
    if !taken.contains(base) {
        return base.to_owned();
    }
    (2_u32..=u32::MAX)
        .map(|n| {
            let suffix = format!("-{n}");
            let room = SLUG_MAX.saturating_sub(suffix.len());
            let head = &base[..base.len().min(room)];
            format!("{}{suffix}", head.trim_end_matches('-'))
        })
        .find(|candidate| !taken.contains(candidate))
        .unwrap_or_else(|| base.to_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn slugify_examples() {
        for (name, expected) in [
            ("Baju Pria", "baju-pria"),
            ("  Café & Crème!  ", "cafe-creme"),
            ("Straße", "strasse"),
            ("Ærø Đồ", "aero-do"),
            ("Œuvre Łódź Þor ı Ðe", "oeuvre-lodz-thor-i-de"),
            ("---", "kategori"),
            ("日本語", "kategori"),
            ("A--B__C", "a-b-c"),
            ("100% Katun", "100-katun"),
            ("", "kategori"),
        ] {
            assert_eq!(slugify(name), expected, "{name}");
        }
    }

    #[test]
    fn slugify_cuts_at_80_without_trailing_dash() {
        let long = format!("{} b", "a".repeat(79));
        let slug = slugify(&long);
        assert_eq!(slug, "a".repeat(79));
        assert_eq!(slugify(&"x".repeat(200)).len(), 80);
    }

    #[test]
    fn validate_slug_cases() {
        for ok in ["a", "baju-pria", "a1-b2", &"a".repeat(80)] {
            assert!(validate_slug(ok).is_ok(), "{ok}");
        }
        for (bad, code) in [
            ("", "REQUIRED"),
            ("-a", "INVALID_FORMAT"),
            ("a-", "INVALID_FORMAT"),
            ("a--b", "INVALID_FORMAT"),
            ("A", "INVALID_FORMAT"),
            ("a b", "INVALID_FORMAT"),
            ("é", "INVALID_FORMAT"),
        ] {
            assert_eq!(
                validate_slug(bad).unwrap_err().fields[0].code,
                code,
                "{bad}"
            );
        }
        assert_eq!(
            validate_slug(&"a".repeat(81)).unwrap_err().fields[0].code,
            "TOO_LONG"
        );
    }

    #[test]
    fn unique_slug_appends_counters() {
        let mut taken = HashSet::new();
        assert_eq!(unique_slug("baju", &taken), "baju");
        taken.insert("baju".to_owned());
        assert_eq!(unique_slug("baju", &taken), "baju-2");
        taken.insert("baju-2".to_owned());
        assert_eq!(unique_slug("baju", &taken), "baju-3");
    }

    #[test]
    fn unique_slug_keeps_room_for_the_suffix() {
        let base = "a".repeat(80);
        let taken = HashSet::from([base.clone()]);
        let next = unique_slug(&base, &taken);
        assert_eq!(next.len(), 80);
        assert!(next.ends_with("-2"));
        assert!(validate_slug(&next).is_ok());
    }

    proptest! {
        /// P1: slugify selalu menghasilkan slug sah, idempoten, dan deterministik.
        #[test]
        fn p1_slugify_is_valid_idempotent_and_deterministic(s in ".{0,120}") {
            let slug = slugify(&s);
            prop_assert!(validate_slug(&slug).is_ok(), "{slug}");
            prop_assert_eq!(slugify(&slug), slug.clone());
            prop_assert_eq!(slugify(&s), slug);
        }

        /// P2: unique_slug tidak pernah menghasilkan duplikat.
        #[test]
        fn p2_unique_slug_never_collides(
            bases in proptest::collection::vec("[a-z0-9]{1,3}(-[a-z0-9]{1,3}){0,2}", 1..30),
            long in proptest::bool::ANY,
        ) {
            let mut taken = HashSet::new();
            for base in bases {
                let base = if long { format!("{base}{}", "z".repeat(78)) } else { base };
                let base = slugify(&base);
                let got = unique_slug(&base, &taken);
                prop_assert!(!taken.contains(&got));
                prop_assert!(validate_slug(&got).is_ok());
                prop_assert!(got.len() <= SLUG_MAX);
                if !taken.contains(&base) {
                    prop_assert_eq!(&got, &base);
                }
                taken.insert(got);
            }
        }
    }
}
