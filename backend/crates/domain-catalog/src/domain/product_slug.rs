//! Slug produk: dibuat dari nama memakai `slugify` SPEC-010 (SPEC-011 Requirement 3).
//!
//! Ruang nama slug produk terpisah dari kategori. Slug eksplisit diperiksa pemanggil dengan
//! [`super::slug::validate_slug`]; fungsi di sini hanya menurunkan slug otomatis.

use std::collections::HashSet;

use super::slug::{slugify_with_fallback, unique_slug};

/// Slug pengganti bila nama tidak menghasilkan satu huruf atau angka pun.
pub const FALLBACK_PRODUCT_SLUG: &str = "produk";

/// Slug otomatis dari `name`: `slugify` (hasil kosong menjadi `produk`), lalu akhiran `-2`, `-3`,
/// … sampai tidak ada di `taken` (Requirement 3.1, 3.2). Deterministik.
#[must_use]
#[allow(clippy::implicit_hasher)] // Himpunan kecil hasil kueri `LIKE`; API sederhana lebih berharga.
pub fn product_slug(name: &str, taken: &HashSet<String>) -> String {
    unique_slug(&slugify_with_fallback(name, FALLBACK_PRODUCT_SLUG), taken)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use crate::domain::slug::validate_slug;
    use proptest::prelude::*;

    #[test]
    fn examples() {
        let none = HashSet::new();
        assert_eq!(
            product_slug("Kaos Polos Lengan Pendek", &none),
            "kaos-polos-lengan-pendek"
        );
        assert_eq!(product_slug("!!!", &none), "produk");
        assert_eq!(product_slug("", &none), "produk");
        assert_eq!(product_slug("Kategori", &none), "kategori");
        let taken: HashSet<String> = ["kaos", "kaos-2"].map(str::to_owned).into();
        assert_eq!(product_slug("Kaos", &taken), "kaos-3");
    }

    proptest! {
        /// P1 (slug): sah, tidak terpakai, deterministik, dan tak pernah menghasilkan duplikat.
        #[test]
        fn generated_slugs_are_valid_unique_and_deterministic(
            names in proptest::collection::vec("\\PC{0,100}", 1..30),
            seed in proptest::collection::hash_set("[a-z0-9]{1,6}(-[a-z0-9]{1,3}){0,2}", 0..10),
        ) {
            let mut taken = seed;
            for name in &names {
                let slug = product_slug(name, &taken);
                prop_assert!(validate_slug(&slug).is_ok(), "{slug}");
                prop_assert!(!taken.contains(&slug));
                prop_assert_eq!(&slug, &product_slug(name, &taken));
                taken.insert(slug);
            }
        }
    }
}
