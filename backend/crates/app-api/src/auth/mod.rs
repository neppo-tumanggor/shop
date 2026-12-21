//! Autentikasi dan otorisasi rute admin (SPEC-006 C6): cookie sesi, CSRF, `Origin`, dan izin.
//!
//! Rute admin hanya dibuat lewat [`crate::routes::admin_route::admin_route`], yang memasang
//! [`layer::authenticate_request`] lalu [`permission::require_permission`] pada rute itu.

pub mod client_ip;
pub mod cookie;
pub mod layer;
pub mod permission;

use domain_admin_access::AdminAccess;

/// Bagian akses admin yang dibutuhkan lapisan HTTP: use case dan asal publik toko.
///
/// Disisipkan ke setiap permintaan sebagai `Extension<Arc<AdminRuntime>>` oleh tumpukan
/// middleware, sehingga lapisan rute (yang dibuat sebelum `AppState` ada) dapat memakainya.
pub struct AdminRuntime {
    /// Use case akses admin.
    pub access: AdminAccess,
    public_origin: String,
}

impl AdminRuntime {
    /// Merakit dari use case dan asal publik toko yang sudah dibakukan (`config::normalize_origin`).
    #[must_use]
    pub fn new(access: AdminAccess, public_origin: impl Into<String>) -> Self {
        Self {
            access,
            public_origin: public_origin.into(),
        }
    }

    /// Apakah header `Origin` sama dengan asal toko (tanpa membedakan huruf besar/kecil).
    #[must_use]
    pub fn origin_matches(&self, origin: &str) -> bool {
        origin.trim().eq_ignore_ascii_case(&self.public_origin)
    }

    /// Asal publik toko.
    #[must_use]
    pub fn public_origin(&self) -> &str {
        &self.public_origin
    }
}

impl std::fmt::Debug for AdminRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdminRuntime")
            .field("public_origin", &self.public_origin)
            .finish_non_exhaustive()
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use domain_admin_access::{AccessSettings, Argon2Hasher};
    use secret_box::SecretBox;
    use shared_kernel::SystemClock;

    use super::*;

    #[tokio::test]
    async fn origin_matching_ignores_case_and_debug_hides_the_use_case() {
        let pool = sqlx::postgres::PgPoolOptions::new()
            .connect_lazy("postgres://x:y@127.0.0.1:1/none")
            .unwrap();
        let access = AdminAccess::new(
            pool,
            Arc::new(SystemClock),
            Argon2Hasher::with_params(8, 1, 1).unwrap(),
            SecretBox::from_key(&[1; 32]),
            AccessSettings::default(),
        );
        let runtime = AdminRuntime::new(access, "https://toko.test");
        assert_eq!(runtime.public_origin(), "https://toko.test");
        assert!(runtime.origin_matches(" HTTPS://Toko.Test "));
        assert!(!runtime.origin_matches("https://jahat.test"));
        let text = format!("{runtime:?}");
        assert!(
            text.contains("https://toko.test") && text.contains(".."),
            "{text}"
        );
    }
}
