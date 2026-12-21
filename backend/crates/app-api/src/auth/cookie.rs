//! Cookie sesi admin (SPEC-006 C4, Requirement 5.2).
//!
//! `__Host-admin_session=<token>; Path=/; Secure; HttpOnly; SameSite=Strict`. Awalan `__Host-`
//! memaksa `Secure`, `Path=/`, dan tanpa `Domain`. Cookie tidak berisi data selain token dan
//! tanpa `Max-Age` (cookie sesi peramban); kedaluwarsa dijaga server.

use axum::http::{HeaderMap, HeaderValue, header};

/// Nama cookie sesi.
pub const COOKIE_NAME: &str = "__Host-admin_session";

const ATTRIBUTES: &str = "Path=/; Secure; HttpOnly; SameSite=Strict";

/// Nilai `Set-Cookie` untuk Session baru.
#[must_use]
pub fn session_cookie(token: &str) -> HeaderValue {
    // Token base64url hanya memuat karakter yang sah di header; bila tidak, cookie kosong.
    HeaderValue::from_str(&format!("{COOKIE_NAME}={token}; {ATTRIBUTES}"))
        .unwrap_or_else(|_| expired_cookie())
}

/// Nilai `Set-Cookie` yang mengakhiri cookie sesi (logout).
#[must_use]
pub fn expired_cookie() -> HeaderValue {
    HeaderValue::from_static(
        "__Host-admin_session=; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=0",
    )
}

/// Membaca token cookie sesi dari semua header `Cookie`; `None` bila tidak ada atau kosong.
#[must_use]
pub fn read_session_cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|line| line.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, value)| *name == COOKIE_NAME && !value.is_empty())
        .map(|(_, value)| value.to_owned())
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_cookie_has_exactly_the_required_attributes() {
        let value = session_cookie("abc_DEF-123");
        assert_eq!(
            value.to_str().unwrap(),
            "__Host-admin_session=abc_DEF-123; Path=/; Secure; HttpOnly; SameSite=Strict"
        );
        let text = value.to_str().unwrap();
        assert!(!text.contains("Domain") && !text.contains("Max-Age") && !text.contains("Expires"));
    }

    #[test]
    fn expired_cookie_clears_the_value() {
        let text = expired_cookie();
        let text = text.to_str().unwrap();
        assert!(text.starts_with("__Host-admin_session=;"));
        assert!(text.contains("Max-Age=0") && text.contains("Secure") && text.contains("HttpOnly"));
    }

    #[test]
    fn invalid_header_bytes_fall_back_to_the_expired_cookie() {
        assert_eq!(session_cookie("bad\nvalue"), expired_cookie());
    }

    #[test]
    fn reads_the_cookie_among_others_and_across_header_lines() {
        let mut headers = HeaderMap::new();
        headers.append(
            header::COOKIE,
            HeaderValue::from_static("a=1; __Host-admin_session=tok123; b=2"),
        );
        assert_eq!(read_session_cookie(&headers).as_deref(), Some("tok123"));
        let mut split = HeaderMap::new();
        split.append(header::COOKIE, HeaderValue::from_static("a=1"));
        split.append(
            header::COOKIE,
            HeaderValue::from_static("__Host-admin_session=zzz"),
        );
        assert_eq!(read_session_cookie(&split).as_deref(), Some("zzz"));
    }

    #[test]
    fn ignores_missing_empty_and_look_alike_cookies() {
        assert_eq!(read_session_cookie(&HeaderMap::new()), None);
        for text in [
            "__Host-admin_session=",
            "admin_session=x",
            "x__Host-admin_session=y",
            "__Host-admin_session",
        ] {
            let mut headers = HeaderMap::new();
            headers.insert(header::COOKIE, HeaderValue::from_str(text).unwrap());
            assert_eq!(read_session_cookie(&headers), None, "{text}");
        }
    }
}
