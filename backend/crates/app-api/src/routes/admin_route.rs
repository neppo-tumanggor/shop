//! `admin_route`: satu-satunya cara membuat rute admin yang dilindungi (SPEC-006 C6, Requirement 8).
//!
//! Fungsi ini sekaligus (1) memasang [`authenticate_request`] lalu [`require_permission`] pada
//! rute, dan (2) menulis `x-permission` di `OpenAPI` dari `Access` yang sama, sehingga izin yang
//! ditegakkan dan yang didokumentasikan adalah satu nilai (tidak ada rute admin yang bisa lupa
//! dijaga; RISK-005). Uji arsitektur menggagalkan CI bila rute `/admin/` selain `login`, `totp`,
//! dan `totp/enroll` didaftarkan dengan cara lain.
//!
//! # Contoh: membuat rute admin baru
//!
//! ```ignore
//! /// Handler: `Extension<AuthContext>` berisi Principal yang sudah lolos auth dan izin.
//! #[utoipa::path(
//!     get, path = "/admin/orders", operation_id = "listOrders", tag = "orders",
//!     summary = "Daftar pesanan",
//!     responses((status = 200, description = "Daftar", body = OrderList, example = json!({...}))),
//!     // Jangan tulis `x-permission` sendiri: admin_route menuliskannya dari izin di bawah.
//! )]
//! async fn list_orders(Extension(ctx): Extension<AuthContext>) -> Result<Json<OrderList>, ApiError> { .. }
//!
//! // Di `routes/admin_orders.rs`:
//! admin_route(router, Access::Permission(Permission::OrdersRead), routes!(list_orders))
//! ```
//!
//! Izin baru ditambahkan di `domain-admin-access` (matriks `permissions_of`), bukan di sini.

use axum::middleware::{from_fn, from_fn_with_state};
use domain_admin_access::Permission;
use serde_json::json;
use utoipa::openapi::extensions::Extensions;
use utoipa::openapi::path::{Operation, PathItem};
use utoipa::openapi::{ContentBuilder, Ref, RefOr, Response, ResponseBuilder};
use utoipa_axum::router::{OpenApiRouter, UtoipaMethodRouter};

use crate::auth::layer::authenticate_request;
use crate::auth::permission::require_permission;
use crate::state::AppState;

/// Nilai `x-permission` untuk rute yang hanya butuh Session sah (tanpa izin tertentu).
pub const AUTHENTICATED: &str = "authenticated";

/// Syarat akses sebuah rute admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Session sah saja: `GET /admin/me`, `POST /admin/me/password`, `POST /admin/auth/logout`.
    Authenticated,
    /// Session sah dan peran yang memiliki izin ini.
    Permission(Permission),
}

impl Access {
    /// Nilai `x-permission` di `OpenAPI`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Authenticated => AUTHENTICATED,
            Self::Permission(permission) => permission.name(),
        }
    }
}

fn api_error_response(description: &str) -> RefOr<Response> {
    RefOr::T(
        ResponseBuilder::new()
            .description(description)
            .content(
                "application/json",
                ContentBuilder::new()
                    .schema(Some(Ref::from_schema_name("ApiError")))
                    .build(),
            )
            .build(),
    )
}

fn annotate(operation: &mut Operation, access: Access) {
    operation
        .extensions
        .get_or_insert_with(Extensions::default)
        .insert("x-permission".to_owned(), json!(access.name()));
    for (status, description) in [
        ("401", "Belum masuk atau sesi berakhir (AUTH_REQUIRED)."),
        (
            "403",
            "Tanpa izin (FORBIDDEN), token CSRF atau Origin salah (CSRF_INVALID), atau wajib \
             mengganti kata sandi (PASSWORD_CHANGE_REQUIRED).",
        ),
    ] {
        operation
            .responses
            .responses
            .entry(status.to_owned())
            .or_insert_with(|| api_error_response(description));
    }
}

fn annotate_item(item: &mut PathItem, access: Access) {
    for operation in [
        &mut item.get,
        &mut item.put,
        &mut item.post,
        &mut item.delete,
        &mut item.options,
        &mut item.head,
        &mut item.patch,
        &mut item.trace,
    ]
    .into_iter()
    .flatten()
    {
        annotate(operation, access);
    }
}

/// Mendaftarkan `route` di `router` dengan autentikasi dan izin `access`, dan menulis
/// `x-permission`, respons 401, dan respons 403 di `OpenAPI`.
pub fn admin_route(
    router: OpenApiRouter<AppState>,
    access: Access,
    route: UtoipaMethodRouter<AppState>,
) -> OpenApiRouter<AppState> {
    let (schemas, mut paths, method_router) = route;
    for item in paths.paths.values_mut() {
        annotate_item(item, access);
    }
    // `route_layer` yang dipasang terakhir berjalan paling dulu: autentikasi, lalu izin.
    let guarded = match access {
        Access::Authenticated => method_router,
        Access::Permission(permission) => {
            method_router.route_layer(from_fn_with_state(permission, require_permission))
        }
    }
    .route_layer(from_fn(authenticate_request));
    router.routes((schemas, paths, guarded))
}
