//! Rute autentikasi admin: `login`, `totp/enroll`, `totp` (publik, dibatasi Throttle) dan
//! `logout` (SPEC-006 C7, Requirement 4 dan 5).
//!
//! Ketiga rute publik memakai pembentuk biasa (`routes!`) dan dikecualikan lewat daftar izin
//! eksplisit di uji arsitektur; `logout` butuh Session sehingga lewat `admin_route`.

use axum::Extension;
use axum::Json;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use domain_admin_access::AuthContext;
use serde::{Deserialize, Serialize};
use shared_kernel::{FieldError, ValidationError};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::admin_route::{Access, admin_route};
use super::admin_users::PrincipalView;
use crate::auth::client_ip::Client;
use crate::auth::cookie::{expired_cookie, session_cookie};
use crate::errors::ApiError;
use crate::extract::{ApiJson, Validate};
use crate::state::AppState;
use axum::extract::State;

/// Panjang maksimum kolom teks masukan (melindungi dari badan raksasa sebelum hash).
const MAX_FIELD_LEN: usize = 1024;

fn too_long(field: &'static str) -> ValidationError {
    ValidationError::new(
        "VALIDATION_FAILED",
        vec![FieldError {
            field,
            code: "TOO_LONG",
        }],
    )
}

/// Masukan langkah pertama login.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LoginRequest {
    /// Email akun.
    #[schema(example = "pemilik@toko.example")]
    pub email: String,
    /// Kata sandi.
    #[schema(example = "kata sandi yang panjang")]
    pub password: String,
}

impl std::fmt::Debug for LoginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoginRequest(***)")
    }
}

impl Validate for LoginRequest {
    fn validate(&self) -> Result<(), ValidationError> {
        if self.email.len() > MAX_FIELD_LEN {
            return Err(too_long("email"));
        }
        if self.password.len() > MAX_FIELD_LEN {
            return Err(too_long("password"));
        }
        Ok(())
    }
}

/// Hasil langkah pertama login.
#[derive(Debug, Serialize, ToSchema)]
pub struct LoginResponse {
    /// Token Challenge untuk langkah kode TOTP (berlaku 5 menit).
    pub mfa_token: String,
    /// Apakah 2FA sudah terdaftar.
    pub totp_enrolled: bool,
    /// Wajib mengganti kata sandi setelah masuk.
    pub must_change_password: bool,
}

/// Masukan pendaftaran 2FA.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EnrollRequest {
    /// Token Challenge dari login.
    pub mfa_token: String,
}

impl std::fmt::Debug for EnrollRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("EnrollRequest(***)")
    }
}

impl Validate for EnrollRequest {
    fn validate(&self) -> Result<(), ValidationError> {
        if self.mfa_token.len() > MAX_FIELD_LEN {
            return Err(too_long("mfa_token"));
        }
        Ok(())
    }
}

/// Rahasia TOTP yang baru dibuat; ditampilkan sekali.
#[derive(Debug, Serialize, ToSchema)]
pub struct EnrollResponse {
    /// Rahasia dalam base32.
    pub secret: String,
    /// URI `otpauth://` untuk dipindai aplikasi autentikator.
    pub otpauth_uri: String,
}

/// Masukan langkah kedua login.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TotpRequest {
    /// Token Challenge dari login.
    pub mfa_token: String,
    /// Kode 6 digit dari aplikasi autentikator.
    #[schema(example = "123456")]
    pub code: String,
}

impl std::fmt::Debug for TotpRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TotpRequest(***)")
    }
}

impl Validate for TotpRequest {
    fn validate(&self) -> Result<(), ValidationError> {
        if self.mfa_token.len() > MAX_FIELD_LEN {
            return Err(too_long("mfa_token"));
        }
        if self.code.len() > 32 {
            return Err(too_long("code"));
        }
        Ok(())
    }
}

/// Login penuh berhasil.
#[derive(Debug, Serialize, ToSchema)]
pub struct SignedInResponse {
    /// Admin yang masuk.
    pub principal: PrincipalView,
    /// `CSRF_Token` untuk header `X-CSRF-Token` pada permintaan yang mengubah data.
    pub csrf_token: String,
}

/// `POST /admin/auth/login`: email dan kata sandi → Challenge.
#[utoipa::path(
    post, path = "/admin/auth/login", operation_id = "adminLogin", tag = "admin-auth",
    summary = "Masuk admin, langkah 1: email dan kata sandi",
    request_body = LoginRequest,
    responses((status = 200, description = "Kata sandi benar; lanjutkan dengan kode TOTP",
        body = LoginResponse,
        example = json!({"mfa_token": "k3j...", "totp_enrolled": true, "must_change_password": false}))),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn login(
    State(state): State<AppState>,
    Client(client): Client,
    ApiJson(input): ApiJson<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    let outcome = state
        .admin
        .access
        .login(&input.email, &input.password, &client)
        .await?;
    Ok(Json(LoginResponse {
        mfa_token: outcome.mfa_token.expose().to_owned(),
        totp_enrolled: outcome.totp_enrolled,
        must_change_password: outcome.must_change_password,
    }))
}

/// `POST /admin/auth/totp/enroll`: membuat rahasia TOTP untuk akun yang belum mendaftar.
#[utoipa::path(
    post, path = "/admin/auth/totp/enroll", operation_id = "adminTotpEnroll", tag = "admin-auth",
    summary = "Mendaftarkan 2FA: membuat rahasia TOTP",
    request_body = EnrollRequest,
    responses((status = 200, description = "Rahasia ditampilkan sekali", body = EnrollResponse,
        example = json!({"secret": "JBSWY3DPEHPK3PXP", "otpauth_uri": "otpauth://totp/Toko:pemilik%40toko.example?secret=JBSWY3DPEHPK3PXP"}))),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn totp_enroll(
    State(state): State<AppState>,
    ApiJson(input): ApiJson<EnrollRequest>,
) -> Result<Json<EnrollResponse>, ApiError> {
    let enrollment = state.admin.access.enroll_totp(&input.mfa_token).await?;
    Ok(Json(EnrollResponse {
        secret: enrollment.secret,
        otpauth_uri: enrollment.otpauth_uri,
    }))
}

/// `POST /admin/auth/totp`: kode TOTP → Session (cookie) dan `CSRF_Token`.
#[utoipa::path(
    post, path = "/admin/auth/totp", operation_id = "adminTotpVerify", tag = "admin-auth",
    summary = "Masuk admin, langkah 2: kode TOTP",
    request_body = TotpRequest,
    responses((status = 200, description = "Masuk; cookie sesi dikirim lewat Set-Cookie",
        body = SignedInResponse,
        example = json!({"principal": {"id": "0193...", "name": "Pemilik", "email": "pemilik@toko.example", "role": "owner", "must_change_password": false}, "csrf_token": "x1y..."}))),
    extensions(("x-permission" = json!("public")))
)]
pub(crate) async fn totp_verify(
    State(state): State<AppState>,
    Client(client): Client,
    ApiJson(input): ApiJson<TotpRequest>,
) -> Result<impl IntoResponse, ApiError> {
    let signed_in = state
        .admin
        .access
        .verify_totp(&input.mfa_token, &input.code, &client)
        .await?;
    let body = SignedInResponse {
        principal: PrincipalView::from(&signed_in.principal),
        csrf_token: signed_in.csrf_token.expose().to_owned(),
    };
    Ok((
        [(
            header::SET_COOKIE,
            session_cookie(signed_in.session_token.expose()),
        )],
        Json(body),
    ))
}

/// `POST /admin/auth/logout`: menghapus Session dan cookie.
#[utoipa::path(
    post, path = "/admin/auth/logout", operation_id = "adminLogout", tag = "admin-auth",
    summary = "Keluar admin",
    responses((status = 204, description = "Session dihapus dan cookie dikedaluwarsakan"))
)]
pub(crate) async fn logout(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<impl IntoResponse, ApiError> {
    state.admin.access.logout(&ctx).await?;
    Ok((
        StatusCode::NO_CONTENT,
        [(header::SET_COOKIE, expired_cookie())],
    ))
}

/// Rute autentikasi: tiga publik dengan `routes!`, `logout` lewat `admin_route`.
#[must_use]
pub fn router(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    let router = router
        .routes(routes!(login))
        .routes(routes!(totp_enroll))
        .routes(routes!(totp_verify));
    admin_route(router, Access::Authenticated, routes!(logout))
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    fn long() -> String {
        "a".repeat(MAX_FIELD_LEN + 1)
    }

    #[test]
    fn over_long_inputs_are_rejected_and_normal_ones_pass() {
        let login = |email: String, password: String| LoginRequest { email, password };
        assert!(login("a@b.co".into(), "p".into()).validate().is_ok());
        assert!(login(long(), "p".into()).validate().is_err());
        assert!(login("a@b.co".into(), long()).validate().is_err());
        let enroll = |mfa_token: String| EnrollRequest { mfa_token };
        assert!(enroll("t".into()).validate().is_ok());
        assert!(enroll(long()).validate().is_err());
        let totp = |mfa_token: String, code: String| TotpRequest { mfa_token, code };
        assert!(totp("t".into(), "123456".into()).validate().is_ok());
        assert!(totp(long(), "123456".into()).validate().is_err());
        assert!(totp("t".into(), long()).validate().is_err());
    }

    #[test]
    fn debug_of_secret_bearing_requests_is_masked() {
        let login = LoginRequest {
            email: "a@b.co".into(),
            password: "RAHASIA-1".into(),
        };
        let totp = TotpRequest {
            mfa_token: "RAHASIA-2".into(),
            code: "123456".into(),
        };
        let text = format!("{login:?} {totp:?}");
        assert!(
            !text.contains("RAHASIA") && !text.contains("123456"),
            "{text}"
        );
    }
}
