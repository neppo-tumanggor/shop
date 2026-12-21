//! `Require_Permission`: memeriksa Principal terhadap izin rute (SPEC-006 C6, Requirement 8.5).

use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use domain_admin_access::{AccessError, AuthContext, Permission, authorize};

use crate::errors::ApiError;
use crate::middleware::request_id::RequestId;

/// Middleware rute dengan `Permission` sebagai state. Berjalan sesudah
/// [`super::layer::authenticate_request`]; tanpa `AuthContext` ditolak 401 (gagal tertutup).
pub async fn require_permission(
    State(permission): State<Permission>,
    request: Request,
    next: Next,
) -> Response {
    let Some(ctx) = request.extensions().get::<AuthContext>() else {
        return ApiError::from(AccessError::Unauthenticated).into_response();
    };
    if authorize(&ctx.principal, permission).is_err() {
        let request_id = request
            .extensions()
            .get::<RequestId>()
            .map_or("-", |id| id.0.as_str());
        tracing::warn!(
            request_id,
            admin_id = %ctx.principal.id,
            permission = permission.name(),
            "izin ditolak"
        );
        return ApiError::from(AccessError::Forbidden).into_response();
    }
    next.run(request).await
}
