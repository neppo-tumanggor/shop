//! Konfigurasi API dari variabel lingkungan (SPEC-005 C1, Requirement 1).

use std::fmt;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Nama variabel lingkungan yang berisi URL database.
pub const DATABASE_URL_VAR: &str = "DATABASE_URL";
/// Nama variabel lingkungan alamat bind.
pub const BIND_VAR: &str = "API_BIND";
/// Nama variabel lingkungan yang mengizinkan bind non-loopback.
pub const ALLOW_PUBLIC_BIND_VAR: &str = "API_ALLOW_PUBLIC_BIND";
/// Nama variabel lingkungan kunci enkripsi rahasia (32 byte, base64; SPEC-006 Requirement 4.10).
pub const SECRET_KEY_VAR: &str = "APP_SECRET_KEY";
/// Nama variabel lingkungan asal publik toko, mis. `https://toko.example` (SPEC-006 Requirement 6.4).
pub const PUBLIC_ORIGIN_VAR: &str = "PUBLIC_ORIGIN";
/// Nama variabel lingkungan folder berkas unggahan (SPEC-011, ADR-017).
pub const FILE_STORE_ROOT_VAR: &str = "FILE_STORE_ROOT";
/// Folder berkas bawaan.
pub const DEFAULT_FILE_STORE_ROOT: &str = "/var/lib/shop/files";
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
    /// Kunci enkripsi rahasia (rahasia; sudah divalidasi 32 byte base64).
    pub secret_key: Secret,
    /// Asal publik toko dalam bentuk baku (`skema://host[:port]`, huruf kecil, tanpa garis miring).
    pub public_origin: String,
    /// Folder penyimpanan berkas (gambar produk; SPEC-011).
    pub file_store_root: PathBuf,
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
    /// `APP_SECRET_KEY` tidak ada atau kosong.
    #[error("variabel lingkungan APP_SECRET_KEY belum diatur")]
    MissingSecretKey,
    /// `APP_SECRET_KEY` bukan 32 byte yang disandikan base64.
    #[error(
        "APP_SECRET_KEY harus 32 byte yang disandikan base64 (contoh: openssl rand -base64 32)"
    )]
    InvalidSecretKey,
    /// `PUBLIC_ORIGIN` tidak ada atau kosong.
    #[error("variabel lingkungan PUBLIC_ORIGIN belum diatur")]
    MissingPublicOrigin,
    /// `PUBLIC_ORIGIN` bukan asal yang sah.
    #[error(
        "PUBLIC_ORIGIN harus berbentuk skema://host[:port] tanpa jalur (contoh: https://toko.example)"
    )]
    InvalidPublicOrigin,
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
    ///   `API_ALLOW_PUBLIC_BIND` bukan `1`;
    /// - [`ConfigError::MissingSecretKey`] atau [`ConfigError::InvalidSecretKey`] untuk
    ///   `APP_SECRET_KEY`;
    /// - [`ConfigError::MissingPublicOrigin`] atau [`ConfigError::InvalidPublicOrigin`] untuk
    ///   `PUBLIC_ORIGIN`. Pesan tidak pernah memuat nilai kunci.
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
        let secret_key = get(SECRET_KEY_VAR)
            .filter(|value| !value.trim().is_empty())
            .ok_or(ConfigError::MissingSecretKey)?;
        secret_box::SecretBox::from_env_value(&secret_key)
            .map_err(|_| ConfigError::InvalidSecretKey)?;
        let origin = get(PUBLIC_ORIGIN_VAR)
            .filter(|value| !value.trim().is_empty())
            .ok_or(ConfigError::MissingPublicOrigin)?;
        let file_store_root = get(FILE_STORE_ROOT_VAR)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_FILE_STORE_ROOT.to_owned());
        Ok(Self {
            database_url: Secret::new(database_url),
            file_store_root: PathBuf::from(file_store_root),
            bind,
            secret_key: Secret::new(secret_key),
            public_origin: normalize_origin(&origin).ok_or(ConfigError::InvalidPublicOrigin)?,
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

/// Membakukan asal `skema://host[:port]`: skema `http` atau `https`, host tidak kosong, tanpa
/// jalur, kueri, fragmen, atau info pengguna; huruf kecil. `None` bila bentuknya salah.
#[must_use]
pub fn normalize_origin(raw: &str) -> Option<String> {
    let raw = raw.trim().to_ascii_lowercase();
    let (scheme, rest) = raw.split_once("://")?;
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(']') || host.starts_with('[') => (host, Some(port)),
        _ => (authority, None),
    };
    let host_ok = !host.is_empty()
        && (host.starts_with('[') && host.ends_with(']')
            || host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-'))
        && !host.starts_with('.')
        && !host.ends_with('.');
    let port_ok =
        port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()));
    (host_ok && port_ok).then(|| format!("{scheme}://{authority}"))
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

    /// Kunci uji sah: 32 byte `0x07` dalam base64.
    const GOOD_KEY: &str = "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=";

    /// Lingkungan uji: `pairs` ditambah `APP_SECRET_KEY` dan `PUBLIC_ORIGIN` sah bila tidak diberikan.
    fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        let mut map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        map.entry("APP_SECRET_KEY".to_owned())
            .or_insert_with(|| GOOD_KEY.to_owned());
        map.entry("PUBLIC_ORIGIN".to_owned())
            .or_insert_with(|| "https://toko.example".to_owned());
        map
    }

    #[test]
    fn secret_key_and_public_origin_are_required_and_validated() {
        let base = [("DATABASE_URL", "postgres://x")];
        let mut no_key = env(&base);
        no_key.remove("APP_SECRET_KEY");
        assert_eq!(parse_map(&no_key), Err(ConfigError::MissingSecretKey));
        let mut no_origin = env(&base);
        no_origin.remove("PUBLIC_ORIGIN");
        assert_eq!(parse_map(&no_origin), Err(ConfigError::MissingPublicOrigin));
        for bad_key in [
            "  ",
            "bukan base64!!",
            "AAAA",
            "BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc=",
        ] {
            let mut map = env(&base);
            map.insert("APP_SECRET_KEY".into(), bad_key.into());
            let error = parse_map(&map).unwrap_err();
            assert!(
                matches!(
                    error,
                    ConfigError::InvalidSecretKey | ConfigError::MissingSecretKey
                ),
                "{bad_key}"
            );
            assert!(!error.to_string().contains(bad_key.trim()) || bad_key.trim().is_empty());
        }
        for bad_origin in [
            "toko.example",
            "ftp://toko.example",
            "https://",
            "https://toko.example/jalur",
            "https://u@toko.example",
            "https://toko.example:abc",
            "https://toko .example",
        ] {
            let mut map = env(&base);
            map.insert("PUBLIC_ORIGIN".into(), bad_origin.into());
            assert_eq!(
                parse_map(&map),
                Err(ConfigError::InvalidPublicOrigin),
                "{bad_origin}"
            );
        }
    }

    #[test]
    fn origins_are_normalized() {
        assert_eq!(
            normalize_origin("HTTPS://Toko.Example/"),
            Some("https://toko.example".into())
        );
        assert_eq!(
            normalize_origin("http://localhost:3000"),
            Some("http://localhost:3000".into())
        );
        assert_eq!(
            normalize_origin("http://[::1]:3000"),
            Some("http://[::1]:3000".into())
        );
        assert_eq!(
            normalize_origin("http://127.0.0.1"),
            Some("http://127.0.0.1".into())
        );
    }

    #[test]
    fn config_debug_hides_the_secret_key() {
        let config = parse_map(&env(&[("DATABASE_URL", "postgres://x")])).unwrap();
        assert!(!format!("{config:?}").contains(GOOD_KEY));
        assert_eq!(config.public_origin, "https://toko.example");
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
