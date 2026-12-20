//! Konfigurasi API dari variabel lingkungan (SPEC-005 C1, Requirement 1).

use std::fmt;
use std::net::SocketAddr;

/// Nama variabel lingkungan yang berisi URL database.
pub const DATABASE_URL_VAR: &str = "DATABASE_URL";
/// Nama variabel lingkungan alamat bind.
pub const BIND_VAR: &str = "API_BIND";
/// Nama variabel lingkungan yang mengizinkan bind non-loopback.
pub const ALLOW_PUBLIC_BIND_VAR: &str = "API_ALLOW_PUBLIC_BIND";
/// Alamat bind bawaan (loopback, ADR-012).
pub const DEFAULT_BIND: &str = "127.0.0.1:8080";

/// Nilai rahasia: `Debug` dan `Display` menyamarkan isinya.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Membungkus nilai rahasia.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Membuka nilai asli; panggil hanya saat benar-benar dipakai (mis. menyambung database).
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

impl fmt::Display for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

/// Konfigurasi proses API.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiConfig {
    /// URL database (rahasia).
    pub database_url: Secret,
    /// Alamat yang didengarkan server.
    pub bind: SocketAddr,
}

/// Kesalahan konfigurasi. Pesannya tidak pernah memuat nilai `DATABASE_URL`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    /// `DATABASE_URL` tidak ada atau kosong.
    #[error("variabel lingkungan DATABASE_URL belum diatur")]
    MissingDatabaseUrl,
    /// `API_BIND` bukan alamat `host:port` yang sah.
    #[error("API_BIND bukan alamat soket yang sah (contoh: 127.0.0.1:8080)")]
    InvalidBind,
    /// Bind non-loopback tanpa izin eksplisit.
    #[error(
        "API_BIND bukan alamat loopback; API hanya boleh dipanggil lewat localhost (ADR-012). \
         Setel API_ALLOW_PUBLIC_BIND=1 bila memang disengaja"
    )]
    PublicBindRefused,
}

impl ApiConfig {
    /// Membaca konfigurasi dari fungsi pencari nilai (murni, agar bisa diuji tanpa lingkungan nyata).
    ///
    /// # Errors
    ///
    /// - [`ConfigError::MissingDatabaseUrl`] bila `DATABASE_URL` tidak ada atau kosong;
    /// - [`ConfigError::InvalidBind`] bila `API_BIND` bukan alamat soket;
    /// - [`ConfigError::PublicBindRefused`] bila alamat bukan loopback dan
    ///   `API_ALLOW_PUBLIC_BIND` bukan `1`.
    pub fn parse(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let database_url = get(DATABASE_URL_VAR)
            .filter(|value| !value.trim().is_empty())
            .ok_or(ConfigError::MissingDatabaseUrl)?;
        let bind_text = get(BIND_VAR).unwrap_or_else(|| DEFAULT_BIND.to_owned());
        let bind: SocketAddr = bind_text.parse().map_err(|_| ConfigError::InvalidBind)?;
        let allow_public = get(ALLOW_PUBLIC_BIND_VAR).is_some_and(|value| value == "1");
        if !bind.ip().is_loopback() && !allow_public {
            return Err(ConfigError::PublicBindRefused);
        }
        Ok(Self {
            database_url: Secret::new(database_url),
            bind,
        })
    }

    /// Membaca konfigurasi dari lingkungan proses.
    ///
    /// # Errors
    ///
    /// Lihat [`ApiConfig::parse`].
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::parse(|key| std::env::var(key).ok())
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::collections::HashMap;

    fn parse_map(map: &HashMap<String, String>) -> Result<ApiConfig, ConfigError> {
        ApiConfig::parse(|key| map.get(key).cloned())
    }

    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn defaults_to_loopback() {
        let config = parse_map(&env(&[("DATABASE_URL", "postgres://x")])).unwrap();
        assert_eq!(config.bind.to_string(), DEFAULT_BIND);
    }

    #[test]
    fn missing_or_blank_database_url_is_rejected() {
        assert_eq!(parse_map(&env(&[])), Err(ConfigError::MissingDatabaseUrl));
        assert_eq!(
            parse_map(&env(&[("DATABASE_URL", "  ")])),
            Err(ConfigError::MissingDatabaseUrl)
        );
    }

    #[test]
    fn public_bind_needs_explicit_permission() {
        let base = [
            ("DATABASE_URL", "postgres://x"),
            ("API_BIND", "0.0.0.0:8080"),
        ];
        assert_eq!(parse_map(&env(&base)), Err(ConfigError::PublicBindRefused));
        let mut allowed = env(&base);
        allowed.insert("API_ALLOW_PUBLIC_BIND".into(), "1".into());
        assert!(parse_map(&allowed).is_ok());
        allowed.insert("API_ALLOW_PUBLIC_BIND".into(), "true".into());
        assert_eq!(parse_map(&allowed), Err(ConfigError::PublicBindRefused));
    }

    #[test]
    fn ipv6_loopback_is_accepted_and_garbage_is_not() {
        let ok = env(&[("DATABASE_URL", "postgres://x"), ("API_BIND", "[::1]:9000")]);
        assert!(parse_map(&ok).is_ok());
        let bad = env(&[("DATABASE_URL", "postgres://x"), ("API_BIND", "localhost")]);
        assert_eq!(parse_map(&bad), Err(ConfigError::InvalidBind));
    }

    #[test]
    fn secret_never_prints_its_value() {
        let secret = Secret::new("kata-sandi");
        assert!(!format!("{secret:?}{secret}").contains("kata-sandi"));
        let config = parse_map(&env(&[("DATABASE_URL", "postgres://u:kata-sandi@h/db")])).unwrap();
        assert!(!format!("{config:?}").contains("kata-sandi"));
    }

    proptest! {
        /// P11: tidak pernah panic; bila berhasil bind loopback atau diizinkan; pesan tanpa URL.
        #[test]
        fn p11_random_environments(
            url in proptest::option::of("[ -~]{0,40}"),
            bind in proptest::option::of("[ -~]{0,30}"),
            allow in proptest::option::of("[01a-z]{0,3}"),
        ) {
            let mut map = HashMap::new();
            if let Some(url) = &url { map.insert("DATABASE_URL".to_owned(), url.clone()); }
            if let Some(bind) = bind { map.insert("API_BIND".to_owned(), bind); }
            if let Some(allow) = &allow { map.insert("API_ALLOW_PUBLIC_BIND".to_owned(), allow.clone()); }
            match parse_map(&map) {
                Ok(config) => {
                    prop_assert!(config.bind.ip().is_loopback() || allow.as_deref() == Some("1"));
                }
                Err(error) => {
                    if let Some(url) = url.filter(|u| u.trim().len() > 3) {
                        prop_assert!(!error.to_string().contains(url.trim()));
                    }
                }
            }
        }
    }
}
