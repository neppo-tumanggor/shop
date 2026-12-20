//! Paginasi berbasis kursor (SPEC-002 C7, Requirement 8).

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::error::{DomainError, ErrorKind};

/// Batas atau kursor paginasi tidak sah.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PaginationError {
    /// `limit` di luar 1–100.
    #[error("limit harus antara 1 dan 100")]
    InvalidLimit,
    /// Kursor rusak atau tidak dapat dibaca.
    #[error("kursor tidak valid")]
    InvalidCursor,
}

impl DomainError for PaginationError {
    fn code(&self) -> &'static str {
        "PAGINATION_INVALID"
    }

    fn kind(&self) -> ErrorKind {
        ErrorKind::Validation
    }
}

/// Panjang maksimum teks kursor yang diterima; mencegah masukan raksasa.
const MAX_CURSOR_LEN: usize = 512;

/// Posisi terakhir pada daftar: kunci urut (boleh kosong) dan ID terakhir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    sort_key: String,
    id: uuid::Uuid,
}

impl Cursor {
    /// Membuat kursor dari kunci urut dan ID item terakhir.
    #[must_use]
    pub fn new(sort_key: impl Into<String>, id: uuid::Uuid) -> Self {
        Self {
            sort_key: sort_key.into(),
            id,
        }
    }

    /// Kunci urut (kosong bila urutan bawaan memakai ID saja).
    #[must_use]
    pub fn sort_key(&self) -> &str {
        &self.sort_key
    }

    /// ID item terakhir.
    #[must_use]
    pub fn id(&self) -> uuid::Uuid {
        self.id
    }

    /// Menyandikan menjadi teks base64url tanpa padding: `"<sort_key>|<uuid>"`.
    #[must_use]
    pub fn encode(&self) -> String {
        URL_SAFE_NO_PAD.encode(format!("{}|{}", self.sort_key, self.id.hyphenated()))
    }

    /// Membaca kursor dari teks hasil [`Cursor::encode`].
    ///
    /// # Errors
    /// [`PaginationError::InvalidCursor`] bila teks rusak.
    pub fn decode(text: &str) -> Result<Self, PaginationError> {
        if text.len() > MAX_CURSOR_LEN {
            return Err(PaginationError::InvalidCursor);
        }
        let bytes = URL_SAFE_NO_PAD
            .decode(text)
            .map_err(|_| PaginationError::InvalidCursor)?;
        let raw = String::from_utf8(bytes).map_err(|_| PaginationError::InvalidCursor)?;
        // UUID ada di akhir, jadi kunci urut boleh memuat `|`.
        let (sort_key, id) = raw.rsplit_once('|').ok_or(PaginationError::InvalidCursor)?;
        if id.len() != 36 {
            return Err(PaginationError::InvalidCursor);
        }
        let id = uuid::Uuid::parse_str(id).map_err(|_| PaginationError::InvalidCursor)?;
        Ok(Self::new(sort_key, id))
    }
}

/// Permintaan satu halaman: `limit` 1–100 (bawaan 20) dan kursor sesudahnya.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageRequest {
    limit: u16,
    after: Option<Cursor>,
}

impl PageRequest {
    /// Batas bawaan.
    pub const DEFAULT_LIMIT: u16 = 20;
    /// Batas maksimum.
    pub const MAX_LIMIT: u16 = 100;

    /// Membuat permintaan dari parameter mentah API.
    ///
    /// # Errors
    /// [`PaginationError::InvalidLimit`] bila `limit` di luar 1–100;
    /// [`PaginationError::InvalidCursor`] bila `after` rusak.
    pub fn new(limit: Option<u16>, after: Option<&str>) -> Result<Self, PaginationError> {
        let limit = limit.unwrap_or(Self::DEFAULT_LIMIT);
        if limit == 0 || limit > Self::MAX_LIMIT {
            return Err(PaginationError::InvalidLimit);
        }
        let after = after.map(Cursor::decode).transpose()?;
        Ok(Self { limit, after })
    }

    /// Jumlah item per halaman.
    #[must_use]
    pub fn limit(&self) -> u16 {
        self.limit
    }

    /// Kursor sesudah halaman sebelumnya; `None` untuk halaman pertama.
    #[must_use]
    pub fn after(&self) -> Option<&Cursor> {
        self.after.as_ref()
    }
}

impl Default for PageRequest {
    fn default() -> Self {
        Self {
            limit: Self::DEFAULT_LIMIT,
            after: None,
        }
    }
}

/// Satu halaman hasil dan kursor halaman berikutnya (`None` bila sudah habis).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Page<T> {
    /// Item pada halaman ini.
    pub items: Vec<T>,
    /// Kursor untuk halaman berikutnya.
    pub next_cursor: Option<String>,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn defaults_and_bounds() {
        assert_eq!(PageRequest::new(None, None).unwrap().limit(), 20);
        assert_eq!(PageRequest::default().limit(), 20);
        assert_eq!(PageRequest::new(Some(1), None).unwrap().limit(), 1);
        assert_eq!(PageRequest::new(Some(100), None).unwrap().limit(), 100);
        assert_eq!(
            PageRequest::new(Some(0), None),
            Err(PaginationError::InvalidLimit)
        );
        assert_eq!(
            PageRequest::new(Some(101), None),
            Err(PaginationError::InvalidLimit)
        );
    }

    #[test]
    fn after_cursor_is_decoded() {
        let cursor = Cursor::new("", uuid::Uuid::now_v7());
        let request = PageRequest::new(Some(5), Some(&cursor.encode())).unwrap();
        assert_eq!(request.after(), Some(&cursor));
        assert_eq!(PageRequest::new(None, None).unwrap().after(), None);
    }

    #[test]
    fn bad_after_is_invalid_cursor() {
        assert_eq!(
            PageRequest::new(None, Some("###")),
            Err(PaginationError::InvalidCursor)
        );
    }

    #[test]
    fn cursor_with_pipe_in_sort_key_roundtrips() {
        let cursor = Cursor::new("a|b|c", uuid::Uuid::now_v7());
        assert_eq!(Cursor::decode(&cursor.encode()), Ok(cursor.clone()));
        assert_eq!(cursor.sort_key(), "a|b|c");
    }

    #[test]
    fn rejects_malformed_cursors() {
        let b64 = |s: &str| URL_SAFE_NO_PAD.encode(s);
        let long = "a".repeat(MAX_CURSOR_LEN + 1);
        for bad in [
            String::new(),
            "!!!".to_owned(),
            b64("tanpa-pemisah"),
            b64("|bukan-uuid"),
            b64("x|0192f5a0123478bc8def0123456789ab"),
            b64("x|0192f5a0-1234-7abc-8def-0123456789zz"),
            URL_SAFE_NO_PAD.encode([0xff, 0xfe, b'|']),
            long,
        ] {
            assert_eq!(
                Cursor::decode(&bad),
                Err(PaginationError::InvalidCursor),
                "{bad}"
            );
        }
    }

    #[test]
    fn accepts_maximum_length_cursor() {
        // Kursor sah sepanjang batas tetap diterima.
        let id = uuid::Uuid::now_v7();
        let key = "k".repeat(300);
        let encoded = Cursor::new(key.clone(), id).encode();
        assert!(encoded.len() <= MAX_CURSOR_LEN);
        assert_eq!(Cursor::decode(&encoded).unwrap().sort_key(), key);
    }

    #[test]
    fn error_contract() {
        assert_eq!(PaginationError::InvalidLimit.code(), "PAGINATION_INVALID");
        assert_eq!(PaginationError::InvalidCursor.kind(), ErrorKind::Validation);
    }

    #[test]
    fn page_serializes_with_snake_case() {
        let page = Page {
            items: vec![1, 2],
            next_cursor: None,
        };
        assert_eq!(
            serde_json::to_string(&page).unwrap(),
            r#"{"items":[1,2],"next_cursor":null}"#
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1000))]

        // P11
        #[test]
        fn p11_decode_never_panics(s in ".*") {
            let _ = Cursor::decode(&s);
        }

        #[test]
        fn p11_decode_never_panics_on_valid_base64(bytes in proptest::collection::vec(any::<u8>(), 0..100)) {
            let _ = Cursor::decode(&URL_SAFE_NO_PAD.encode(bytes));
        }

        #[test]
        fn p11_roundtrip(key in ".{0,50}", bits in any::<u128>()) {
            let cursor = Cursor::new(key, uuid::Uuid::from_u128(bits));
            prop_assert_eq!(Cursor::decode(&cursor.encode()), Ok(cursor));
        }

        #[test]
        fn limit_is_valid_iff_in_range(limit in any::<u16>()) {
            prop_assert_eq!(PageRequest::new(Some(limit), None).is_ok(), (1..=100).contains(&limit));
        }
    }
}
