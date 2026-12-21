//! `Auth_Layer`: cookie sesi → Principal, CSRF, `Origin`, dan `must_change_password`
//! (SPEC-006 C6, Requirement 5 sampai 6 dan 10.2).
//!
//! Urutan pemeriksaan: (1) cookie sah dan belum kedaluwarsa → 401 `AUTH_REQUIRED`; (2) untuk
//! metode pengubah: `Origin` cocok `PUBLIC_ORIGIN` bila ada, dan `X-CSRF-Token` cocok → 403
//! `CSRF_INVALID`; (3) `must_change_password` → hanya tiga rute, selain itu 403
//! `PASSWORD_CHANGE_REQUIRED`; (4) pembaruan `last_seen_at` bila perlu. Handler baru berjalan
//! sesudahnya.

use std::sync::Arc;

use axum::Extension;
use axum::extract::{MatchedPath, Request};
use axum::http::{Method, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use domain_admin_access::AccessError;

use super::AdminRuntime;
use super::cookie::read_session_cookie;
use crate::errors::ApiError;

/// Nama header `CSRF_Token`.
pub const CSRF_HEADER: &str = "x-csrf-token";

/// Rute yang tetap terbuka selama `must_change_password` (Requirement 10.2): metode dan jalur
/// tanpa awalan `/api/v1`.
const ALLOWED_WHEN_PASSWORD_CHANGE_REQUIRED: [(&str, &str); 3] = [
    ("GET", "/admin/me"),
    ("POST", "/admin/me/password"),
    ("POST", "/admin/auth/logout"),
];

/// Awalan jalur API.
const API_PREFIX: &str = "/api/v1";

/// Metode yang tidak mengubah data tidak butuh `CSRF_Token` (Requirement 6.2, 6.3).
fn is_safe_method(method: &Method) -> bool {
    matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS)
}

fn password_change_allows(method: &Method, path: &str) -> bool {
    let path = path.strip_prefix(API_PREFIX).unwrap_or(path);
    ALLOWED_WHEN_PASSWORD_CHANGE_REQUIRED
        .iter()
        .any(|(allowed_method, allowed_path)| {
            method.as_str() == *allowed_method && path == *allowed_path
        })
}

fn reject(error: &AccessError) -> Response {
    ApiError::from(error).into_response()
}

/// Middleware rute: mengubah cookie menjadi `AuthContext` di extension permintaan.
pub async fn authenticate_request(
    runtime: Option<Extension<Arc<AdminRuntime>>>,
    mut request: Request,
    next: Next,
) -> Response {
    // Tanpa runtime (konfigurasi salah) rute admin tertutup, bukan terbuka.
    let Some(Extension(runtime)) = runtime else {
        tracing::error!("AdminRuntime tidak terpasang; rute admin ditolak");
        return ApiError::generic("INTERNAL_ERROR").into_response();
    };
    let Some(token) = read_session_cookie(request.headers()) else {
        return reject(&AccessError::Unauthenticated);
    };
    let ctx = match runtime.access.authenticate(&token).await {
        Ok(ctx) => ctx,
        Err(error) => return reject(&error),
    };

    if !is_safe_method(request.method()) {
        if let Some(origin) = request.headers().get(header::ORIGIN) {
            let matches = origin
                .to_str()
                .is_ok_and(|text| runtime.origin_matches(text));
            if !matches {
                return reject(&AccessError::CsrfInvalid);
            }
        }
        let presented = request
            .headers()
            .get(CSRF_HEADER)
            .and_then(|value| value.to_str().ok());
        if !presented.is_some_and(|text| ctx.csrf_matches(text)) {
            return reject(&AccessError::CsrfInvalid);
        }
    }

    if ctx.principal.must_change_password {
        let path = request
            .extensions()
            .get::<MatchedPath>()
            .map_or_else(|| request.uri().path(), MatchedPath::as_str);
        if !password_change_allows(request.method(), path) {
            return reject(&AccessError::PasswordChangeRequired);
        }
    }

    if ctx.should_touch
        && let Err(error) = runtime.access.touch_session(ctx.session_id).await
    {
        tracing::warn!(error = %error, "gagal memperbarui waktu aktif sesi");
    }
    request.extensions_mut().insert(ctx);
    next.run(request).await
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_three_routes_are_open_while_the_password_must_change() {
        assert!(password_change_allows(&Method::GET, "/api/v1/admin/me"));
        assert!(password_change_allows(
            &Method::POST,
            "/api/v1/admin/me/password"
        ));
        assert!(password_change_allows(
            &Method::POST,
            "/api/v1/admin/auth/logout"
        ));
        assert!(!password_change_allows(&Method::POST, "/api/v1/admin/me"));
        assert!(!password_change_allows(
            &Method::GET,
            "/api/v1/admin/me/password"
        ));
        assert!(!password_change_allows(&Method::GET, "/api/v1/admin/users"));
        assert!(!password_change_allows(&Method::GET, "/api/v1/admin/me/"));
        assert!(!password_change_allows(
            &Method::DELETE,
            "/api/v1/admin/auth/logout"
        ));
    }

    #[test]
    fn only_get_head_options_skip_csrf() {
        for method in [Method::GET, Method::HEAD, Method::OPTIONS] {
            assert!(is_safe_method(&method));
        }
        for method in [Method::POST, Method::PUT, Method::PATCH, Method::DELETE] {
            assert!(!is_safe_method(&method));
        }
    }
}
