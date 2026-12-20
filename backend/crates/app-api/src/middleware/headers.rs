//! Header keamanan dan penyamaran header sensitif (SPEC-005 C5, Requirement 5).
//!
//! Header hanya ditambahkan bila belum ada (`if_not_present`). Tidak ada `Server`/`X-Powered-By`
//! dan tidak ada lapisan CORS; HSTS dan CSP halaman diurus Caddy dan Next.js.

use axum::http::{HeaderName, HeaderValue, header};
use tower_http::sensitive_headers::{
    SetSensitiveRequestHeadersLayer, SetSensitiveResponseHeadersLayer,
};
use tower_http::set_header::SetResponseHeaderLayer;

/// Nilai `Content-Security-Policy` untuk API (tanpa muatan aktif).
pub const CSP: &str = "default-src 'none'; frame-ancestors 'none'";

fn static_header(name: HeaderName, value: &'static str) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value))
}

/// Menandai `Cookie` dan `Authorization` pada permintaan sebagai sensitif.
#[must_use]
pub fn sensitive_request() -> SetSensitiveRequestHeadersLayer {
    SetSensitiveRequestHeadersLayer::new([header::COOKIE, header::AUTHORIZATION])
}

/// Menandai `Set-Cookie` pada respons sebagai sensitif.
#[must_use]
pub fn sensitive_response() -> SetSensitiveResponseHeadersLayer {
    SetSensitiveResponseHeadersLayer::new([header::SET_COOKIE])
}

/// `X-Content-Type-Options: nosniff`.
#[must_use]
pub fn content_type_options() -> SetResponseHeaderLayer<HeaderValue> {
    static_header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
}

/// `Referrer-Policy: no-referrer`.
#[must_use]
pub fn referrer_policy() -> SetResponseHeaderLayer<HeaderValue> {
    static_header(header::REFERRER_POLICY, "no-referrer")
}

/// `Content-Security-Policy` ketat.
#[must_use]
pub fn content_security_policy() -> SetResponseHeaderLayer<HeaderValue> {
    static_header(header::CONTENT_SECURITY_POLICY, CSP)
}

/// `Cache-Control: no-store` bawaan.
#[must_use]
pub fn cache_control() -> SetResponseHeaderLayer<HeaderValue> {
    static_header(header::CACHE_CONTROL, "no-store")
}
