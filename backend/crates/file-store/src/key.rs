//! Kunci berkas yang aman: tidak mungkin keluar dari folder akar.

use crate::FileStoreError;

/// Panjang maksimal seluruh kunci.
const MAX_LEN: usize = 200;

/// Kunci berkas, mis. `catalog/images/<uuid>.jpg`.
///
/// Segmen dipisah `/`, tiap segmen 1 sampai 100 karakter dari `[A-Za-z0-9._-]` dan tidak
/// diawali titik (jadi tidak ada `..`, tidak ada berkas tersembunyi atau berkas sementara).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileKey(String);

fn segment_ok(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= 100
        && !segment.starts_with('.')
        && segment
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

impl FileKey {
    /// Membangun kunci dari teks.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::InvalidKey`] bila kosong, terlalu panjang, berawalan `/`, memuat `\`,
    /// NUL, `..`, segmen kosong, atau karakter di luar himpunan aman.
    pub fn new(raw: &str) -> Result<Self, FileStoreError> {
        if raw.is_empty() || raw.len() > MAX_LEN || !raw.split('/').all(segment_ok) {
            return Err(FileStoreError::InvalidKey);
        }
        Ok(Self(raw.to_owned()))
    }

    /// Kunci sebagai teks.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Segmen-segmen kunci.
    pub(crate) fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }
}

impl std::fmt::Display for FileKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Memeriksa awalan untuk `list`: boleh diakhiri `/` atau potongan nama, tetapi tiap segmen
/// lengkapnya aman.
pub(crate) fn validate_prefix(prefix: &str) -> Result<(), FileStoreError> {
    if prefix.len() > MAX_LEN || prefix.starts_with('/') {
        return Err(FileStoreError::InvalidKey);
    }
    let trimmed = prefix.strip_suffix('/').unwrap_or(prefix);
    if trimmed.is_empty() {
        return Ok(());
    }
    if trimmed.split('/').all(segment_ok) {
        Ok(())
    } else {
        Err(FileStoreError::InvalidKey)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_keys() {
        for ok in ["a", "catalog/images/0192f5a0.jpg", "a-b_c.d/e"] {
            assert_eq!(FileKey::new(ok).unwrap().as_str(), ok);
        }
    }

    #[test]
    fn rejects_unsafe_keys() {
        for bad in [
            "", "/abs", "a//b", "a/", "../x", "a/../b", "a/./b", ".hidden", "a\\b", "a\0b", "a b",
            "é", "a/.tmp-1",
        ] {
            assert!(FileKey::new(bad).is_err(), "{bad:?}");
        }
        assert!(FileKey::new(&"a".repeat(201)).is_err());
        assert!(FileKey::new(&"a".repeat(101)).is_err());
    }

    #[test]
    fn prefix_rules() {
        assert!(validate_prefix("").is_ok());
        assert!(validate_prefix("catalog/images/").is_ok());
        assert!(validate_prefix("catalog/ima").is_ok());
        assert!(validate_prefix("/etc").is_err());
        assert!(validate_prefix("../").is_err());
        assert!(validate_prefix(&"a".repeat(201)).is_err());
    }

    #[test]
    fn display_and_segments() {
        let key = FileKey::new("a/b.jpg").unwrap();
        assert_eq!(key.to_string(), "a/b.jpg");
        assert_eq!(key.segments().collect::<Vec<_>>(), ["a", "b.jpg"]);
    }
}
