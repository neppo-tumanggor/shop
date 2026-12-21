//! Rute profil sendiri dan manajemen pengguna admin (SPEC-006 C7, Requirement 8.6, 9, 10).

use axum::extract::State;
use axum::http::StatusCode;
use axum::{Extension, Json};
use domain_admin_access::{
    AdminUser, AuthContext, Change, CreateUser, Permission, Principal, Role, permissions_of,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use shared_kernel::{AdminUserId, FieldError, PageRequest, ValidationError};
use time::format_description::well_known::Rfc3339;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use super::admin_route::{Access, admin_route};
use crate::errors::ApiError;
use crate::extract::{ApiJson, ApiPath, ApiQuery, Validate};
use crate::state::AppState;

/// Panjang maksimum kolom teks masukan.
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

/// Admin yang masuk.
#[derive(Debug, Serialize, ToSchema)]
pub struct PrincipalView {
    /// Id akun.
    pub id: String,
    /// Nama.
    pub name: String,
    /// Email.
    pub email: String,
    /// Peran: `owner`, `admin`, atau `staff`.
    pub role: String,
    /// Wajib mengganti kata sandi.
    pub must_change_password: bool,
}

impl From<&Principal> for PrincipalView {
    fn from(principal: &Principal) -> Self {
        Self {
            id: principal.id.to_string(),
            name: principal.name.clone(),
            email: principal.email.clone(),
            role: principal.role.as_str().to_owned(),
            must_change_password: principal.must_change_password,
        }
    }
}

/// Profil sendiri.
#[derive(Debug, Serialize, ToSchema)]
pub struct MeResponse {
    /// Id akun.
    pub id: String,
    /// Nama.
    pub name: String,
    /// Email.
    pub email: String,
    /// Peran.
    pub role: String,
    /// Nama izin yang dimiliki perannya.
    pub permissions: Vec<String>,
    /// Wajib mengganti kata sandi.
    pub must_change_password: bool,
    /// `CSRF_Token` baru; token sebelumnya tidak berlaku lagi.
    pub csrf_token: String,
}

/// Satu akun admin; tanpa hash kata sandi atau rahasia TOTP.
#[derive(Debug, Serialize, ToSchema)]
pub struct UserView {
    /// Id akun.
    pub id: String,
    /// Email.
    pub email: String,
    /// Nama.
    pub name: String,
    /// Peran.
    pub role: String,
    /// Akun aktif.
    pub active: bool,
    /// Wajib mengganti kata sandi.
    pub must_change_password: bool,
    /// Status 2FA: `none`, `pending`, atau `active`.
    pub totp_state: String,
    /// Waktu dibuat (RFC 3339, UTC).
    pub created_at: String,
}

impl From<&AdminUser> for UserView {
    fn from(user: &AdminUser) -> Self {
        Self {
            id: user.id().to_string(),
            email: user.email().to_owned(),
            name: user.name().to_owned(),
            role: user.role().as_str().to_owned(),
            active: user.is_active(),
            must_change_password: user.must_change_password(),
            totp_state: user.totp().as_str().to_owned(),
            created_at: user.created_at().format(&Rfc3339).unwrap_or_default(),
        }
    }
}

/// Satu halaman akun.
#[derive(Debug, Serialize, ToSchema)]
pub struct UserListResponse {
    /// Akun pada halaman ini.
    pub items: Vec<UserView>,
    /// Kursor halaman berikutnya; `null` bila habis.
    pub next_cursor: Option<String>,
}

/// Satu peran dan izinnya.
#[derive(Debug, Serialize, ToSchema)]
pub struct RoleView {
    /// Nama peran.
    pub role: String,
    /// Nama izin.
    pub permissions: Vec<String>,
}

/// Parameter paginasi.
#[derive(Debug, Deserialize, IntoParams)]
pub struct ListQuery {
    /// Jumlah item, 1–100 (bawaan 20).
    pub limit: Option<u16>,
    /// Kursor dari `next_cursor`.
    pub after: Option<String>,
}

impl Validate for ListQuery {}

impl Validate for AdminUserId {}

/// Masukan ganti kata sandi sendiri.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangePasswordRequest {
    /// Kata sandi saat ini.
    pub current_password: String,
    /// Kata sandi baru.
    pub new_password: String,
}

impl std::fmt::Debug for ChangePasswordRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ChangePasswordRequest(***)")
    }
}

impl Validate for ChangePasswordRequest {
    fn validate(&self) -> Result<(), ValidationError> {
        if self.current_password.len() > MAX_FIELD_LEN {
            return Err(too_long("current_password"));
        }
        if self.new_password.len() > MAX_FIELD_LEN {
            return Err(too_long("new_password"));
        }
        Ok(())
    }
}

/// Masukan akun baru.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateUserRequest {
    /// Email.
    pub email: String,
    /// Nama.
    pub name: String,
    /// Peran: `owner`, `admin`, atau `staff`.
    pub role: String,
    /// Kata sandi awal; akun wajib menggantinya saat masuk pertama.
    pub password: String,
}

impl std::fmt::Debug for CreateUserRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CreateUserRequest(***)")
    }
}

fn parse_role(text: &str) -> Result<Role, ValidationError> {
    Role::parse(text).ok_or_else(|| {
        ValidationError::new(
            "VALIDATION_FAILED",
            vec![FieldError {
                field: "role",
                code: "INVALID_VALUE",
            }],
        )
    })
}

impl Validate for CreateUserRequest {
    fn validate(&self) -> Result<(), ValidationError> {
        parse_role(&self.role)?;
        for (field, value) in [
            ("email", &self.email),
            ("name", &self.name),
            ("password", &self.password),
        ] {
            if value.len() > MAX_FIELD_LEN {
                return Err(too_long(field));
            }
        }
        Ok(())
    }
}

/// Masukan perubahan akun; kolom yang tidak dikirim tidak diubah.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateUserRequest {
    /// Nama baru.
    pub name: Option<String>,
    /// Peran baru.
    pub role: Option<String>,
    /// Status aktif baru.
    pub active: Option<bool>,
}

impl Validate for UpdateUserRequest {
    fn validate(&self) -> Result<(), ValidationError> {
        if let Some(role) = &self.role {
            parse_role(role)?;
        }
        if self
            .name
            .as_ref()
            .is_some_and(|name| name.len() > MAX_FIELD_LEN)
        {
            return Err(too_long("name"));
        }
        Ok(())
    }
}

fn example_user() -> serde_json::Value {
    json!({"id": "0193a1b2-0000-7000-8000-000000000001", "email": "staf@toko.example", "name": "Staf Gudang",
           "role": "staff", "active": true, "must_change_password": true, "totp_state": "none",
           "created_at": "2026-12-21T03:00:00Z"})
}

/// `GET /admin/me`.
#[utoipa::path(
    get, path = "/admin/me", operation_id = "adminMe", tag = "admin-users",
    summary = "Profil sendiri, izin, dan CSRF_Token baru",
    responses((status = 200, description = "Profil", body = MeResponse,
        example = json!({"id": "0193a1b2-0000-7000-8000-000000000001", "name": "Pemilik", "email": "pemilik@toko.example",
                         "role": "owner", "permissions": ["orders.read"], "must_change_password": false, "csrf_token": "x1y..."})))
)]
pub(crate) async fn me(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<MeResponse>, ApiError> {
    let view = state.admin.access.me(&ctx).await?;
    Ok(Json(MeResponse {
        id: view.principal.id.to_string(),
        name: view.principal.name,
        email: view.principal.email,
        role: view.principal.role.as_str().to_owned(),
        permissions: view
            .permissions
            .iter()
            .map(|p| p.name().to_owned())
            .collect(),
        must_change_password: view.principal.must_change_password,
        csrf_token: view.csrf_token.expose().to_owned(),
    }))
}

/// `POST /admin/me/password`.
#[utoipa::path(
    post, path = "/admin/me/password", operation_id = "adminChangePassword", tag = "admin-users",
    summary = "Mengganti kata sandi sendiri",
    request_body = ChangePasswordRequest,
    responses((status = 204, description = "Kata sandi diganti; Session lain dicabut"))
)]
pub(crate) async fn change_password(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiJson(input): ApiJson<ChangePasswordRequest>,
) -> Result<StatusCode, ApiError> {
    state
        .admin
        .access
        .change_password(&ctx, &input.current_password, &input.new_password)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /admin/users`.
#[utoipa::path(
    get, path = "/admin/users", operation_id = "adminListUsers", tag = "admin-users",
    summary = "Daftar pengguna admin",
    params(ListQuery),
    responses((status = 200, description = "Satu halaman akun", body = UserListResponse,
        example = json!({"items": [example_user()], "next_cursor": null})))
)]
pub(crate) async fn list_users(
    State(state): State<AppState>,
    ApiQuery(query): ApiQuery<ListQuery>,
) -> Result<Json<UserListResponse>, ApiError> {
    let request = PageRequest::new(query.limit, query.after.as_deref())
        .map_err(|error| ApiError::from_domain(&error))?;
    let page = state.admin.access.list_users(&request).await?;
    Ok(Json(UserListResponse {
        items: page.items.iter().map(UserView::from).collect(),
        next_cursor: page.next_cursor,
    }))
}

/// `POST /admin/users`.
#[utoipa::path(
    post, path = "/admin/users", operation_id = "adminCreateUser", tag = "admin-users",
    summary = "Membuat pengguna admin",
    request_body = CreateUserRequest,
    responses((status = 201, description = "Akun dibuat", body = UserView, example = json!(example_user())))
)]
pub(crate) async fn create_user(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiJson(input): ApiJson<CreateUserRequest>,
) -> Result<(StatusCode, Json<UserView>), ApiError> {
    let role = parse_role(&input.role)?;
    let created = state
        .admin
        .access
        .create_user(
            ctx.principal.id,
            CreateUser {
                email: input.email,
                name: input.name,
                role,
                password: input.password,
            },
        )
        .await?;
    Ok((StatusCode::CREATED, Json(UserView::from(&created))))
}

/// `PATCH /admin/users/{id}`.
#[utoipa::path(
    patch, path = "/admin/users/{id}", operation_id = "adminUpdateUser", tag = "admin-users",
    summary = "Mengubah nama, peran, atau status pengguna admin",
    params(("id" = String, Path, description = "Id akun")),
    request_body = UpdateUserRequest,
    responses((status = 200, description = "Akun diperbarui", body = UserView, example = json!(example_user())),
              (status = 404, description = "Akun tidak ditemukan"),
              (status = 409, description = "LAST_OWNER atau SELF_CHANGE_FORBIDDEN"))
)]
pub(crate) async fn update_user(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiPath(id): ApiPath<AdminUserId>,
    ApiJson(input): ApiJson<UpdateUserRequest>,
) -> Result<Json<UserView>, ApiError> {
    let role = input.role.as_deref().map(parse_role).transpose()?;
    let updated = state
        .admin
        .access
        .update_user(
            ctx.principal.id,
            id,
            Change {
                name: input.name,
                role,
                active: input.active,
            },
        )
        .await?;
    Ok(Json(UserView::from(&updated)))
}

/// `DELETE /admin/users/{id}`: menonaktifkan, tidak menghapus baris.
#[utoipa::path(
    delete, path = "/admin/users/{id}", operation_id = "adminDeactivateUser", tag = "admin-users",
    summary = "Menonaktifkan pengguna admin",
    params(("id" = String, Path, description = "Id akun")),
    responses((status = 204, description = "Akun dinonaktifkan dan semua Session-nya dicabut"),
              (status = 404, description = "Akun tidak ditemukan"),
              (status = 409, description = "LAST_OWNER atau SELF_CHANGE_FORBIDDEN"))
)]
pub(crate) async fn deactivate_user(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiPath(id): ApiPath<AdminUserId>,
) -> Result<StatusCode, ApiError> {
    state
        .admin
        .access
        .deactivate_user(ctx.principal.id, id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /admin/users/{id}/totp/reset`.
#[utoipa::path(
    post, path = "/admin/users/{id}/totp/reset", operation_id = "adminResetTotp", tag = "admin-users",
    summary = "Mereset 2FA pengguna admin",
    params(("id" = String, Path, description = "Id akun")),
    responses((status = 204, description = "2FA direset; semua Session akun itu dicabut"),
              (status = 404, description = "Akun tidak ditemukan"))
)]
pub(crate) async fn reset_totp(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    ApiPath(id): ApiPath<AdminUserId>,
) -> Result<StatusCode, ApiError> {
    state.admin.access.reset_totp(ctx.principal.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /admin/roles`.
#[utoipa::path(
    get, path = "/admin/roles", operation_id = "adminListRoles", tag = "admin-users",
    summary = "Peran dan izinnya",
    responses((status = 200, description = "Semua peran", body = Vec<RoleView>,
        example = json!([{"role": "owner", "permissions": ["orders.read"]}])))
)]
pub async fn list_roles() -> Json<Vec<RoleView>> {
    Json(
        Role::ALL
            .iter()
            .map(|role| RoleView {
                role: role.as_str().to_owned(),
                permissions: permissions_of(*role)
                    .iter()
                    .map(|p| p.name().to_owned())
                    .collect(),
            })
            .collect(),
    )
}

/// Rute profil dan pengguna; semuanya lewat `admin_route`.
#[must_use]
pub fn router(router: OpenApiRouter<AppState>) -> OpenApiRouter<AppState> {
    let manage = Access::Permission(Permission::UsersManage);
    let router = admin_route(router, Access::Authenticated, routes!(me));
    let router = admin_route(router, Access::Authenticated, routes!(change_password));
    let router = admin_route(router, manage, routes!(list_users, create_user));
    let router = admin_route(router, manage, routes!(update_user, deactivate_user));
    let router = admin_route(router, manage, routes!(reset_totp));
    admin_route(router, manage, routes!(list_roles))
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    fn long() -> String {
        "a".repeat(MAX_FIELD_LEN + 1)
    }

    #[test]
    fn over_long_fields_are_rejected_with_the_field_name_only() {
        let change = |current: String, new: String| ChangePasswordRequest {
            current_password: current,
            new_password: new,
        };
        assert!(change("a".into(), "b".into()).validate().is_ok());
        assert!(change(long(), "b".into()).validate().is_err());
        assert!(change("a".into(), long()).validate().is_err());

        let create = |email: String, name: String, password: String| CreateUserRequest {
            email,
            name,
            role: "staff".into(),
            password,
        };
        assert!(
            create("a@b.co".into(), "N".into(), "p".into())
                .validate()
                .is_ok()
        );
        assert!(create(long(), "N".into(), "p".into()).validate().is_err());
        assert!(
            create("a@b.co".into(), long(), "p".into())
                .validate()
                .is_err()
        );
        assert!(
            create("a@b.co".into(), "N".into(), long())
                .validate()
                .is_err()
        );
        let bad_role = CreateUserRequest {
            role: "raja".into(),
            ..create("a@b.co".into(), "N".into(), "p".into())
        };
        assert!(bad_role.validate().is_err());

        let update = |name: Option<String>, role: Option<&str>| UpdateUserRequest {
            name,
            role: role.map(str::to_owned),
            active: None,
        };
        assert!(update(Some("N".into()), Some("admin")).validate().is_ok());
        assert!(update(Some(long()), None).validate().is_err());
        assert!(update(None, Some("raja")).validate().is_err());
    }

    #[test]
    fn debug_of_secret_bearing_requests_is_masked() {
        let change = ChangePasswordRequest {
            current_password: "RAHASIA-1".into(),
            new_password: "RAHASIA-2".into(),
        };
        let create = CreateUserRequest {
            email: "a@b.co".into(),
            name: "N".into(),
            role: "staff".into(),
            password: "RAHASIA-3".into(),
        };
        let text = format!("{change:?} {create:?}");
        assert!(!text.contains("RAHASIA"), "{text}");
    }
}
