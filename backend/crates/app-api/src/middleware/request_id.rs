//! `Request_Id`: validasi atau buat baru, dan tulis ke header respons (SPEC-005 C4, Requirement 4.1–4.2).

use axum::extract::Request;
use axum::http::HeaderValue;
use axum::middleware::Next;
use axum::response::Response;

/// Nama header permintaan dan respons.
pub const HEADER: &str = "x-request-id";

/// Pengenal satu permintaan; disimpan sebagai extension permintaan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestId(pub String);

fn is_acceptable(text: &str) -> bool {
    (8..=64).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Memakai `incoming` bila cocok `^[A-Za-z0-9_-]{8,64}$`; selain itu UUID v7 baru.
#[must_use]
pub fn accept_request_id(incoming: Option<&str>) -> RequestId {
    match incoming {
        Some(value) if is_acceptable(value) => RequestId(value.to_owned()),
        _ => RequestId(uuid::Uuid::now_v7().to_string()),
    }
}

/// Middleware lapisan 1: setiap respons membawa tepat satu `X-Request-Id`.
pub async fn request_id(mut request: Request, next: Next) -> Response {
    let incoming = request
        .headers()
        .get(HEADER)
        .and_then(|value| value.to_str().ok());
    let id = accept_request_id(incoming);
    request.extensions_mut().insert(id.clone());
    let mut response = next.run(request).await;
    if let Ok(value) = HeaderValue::from_str(&id.0) {
        response.headers_mut().insert(HEADER, value);
    }
    response
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn valid_values_are_reused() {
        assert_eq!(accept_request_id(Some("abcd1234")).0, "abcd1234");
        let longest = "a".repeat(64);
        assert_eq!(accept_request_id(Some(&longest)).0, longest);
        assert_eq!(accept_request_id(Some("A_b-9_Zz")).0, "A_b-9_Zz");
    }

    #[test]
    fn boundaries_and_bad_characters_are_replaced() {
        for bad in [
            "",
            "abcdefg",
            &"a".repeat(65),
            "abcd 1234",
            "abcd1234\n",
            "abcd.1234",
            "abcdéfgh",
        ] {
            let id = accept_request_id(Some(bad)).0;
            assert_ne!(id, bad);
            assert_eq!(id.len(), 36, "{bad:?}");
        }
        assert_eq!(accept_request_id(None).0.len(), 36);
    }

    proptest! {
        /// P4: nilai dipakai bila dan hanya bila cocok pola; selain itu UUID v7.
        #[test]
        fn p4_accept_iff_matches_pattern(input in ".{0,100}") {
            let id = accept_request_id(Some(&input)).0;
            let matches = (8..=64).contains(&input.chars().count())
                && input.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
            if matches {
                prop_assert_eq!(id, input);
            } else {
                let parsed = uuid::Uuid::parse_str(&id).unwrap();
                prop_assert_eq!(parsed.get_version_num(), 7);
            }
        }
    }
}
