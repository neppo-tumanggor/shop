//! Pool PostgreSQL milik worker (SPEC-004 C7, Requirement 9.1 dan 9.2).

use std::str::FromStr;
use std::time::Duration;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Connection, PgPool};

/// Nama variabel lingkungan yang berisi URL database.
pub const DATABASE_URL_VAR: &str = "DATABASE_URL";

/// Jumlah koneksi maksimum worker (terpisah dari pool API).
pub const MAX_CONNECTIONS: u32 = 5;
/// Batas waktu mengambil koneksi dari pool.
pub const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(5);
/// `statement_timeout` PostgreSQL, dalam milidetik.
const STATEMENT_TIMEOUT_MS: &str = "15000";

/// Kegagalan menyiapkan koneksi database saat startup. Pesannya tidak pernah memuat kata sandi
/// atau URL lengkap.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartupError {
    /// Variabel `DATABASE_URL` tidak ada (atau bukan teks Unicode).
    #[error("variabel lingkungan DATABASE_URL belum diatur")]
    MissingUrl,
    /// `DATABASE_URL` tidak bisa dibaca sebagai URL PostgreSQL.
    #[error("DATABASE_URL tidak valid (bukan URL PostgreSQL)")]
    InvalidUrl,
    /// Database tidak dapat dihubungi; hanya alamat tujuan yang disebut.
    #[error("database tidak dapat dihubungi di {target}")]
    Unreachable {
        /// `host:port/nama_database`, tanpa pengguna dan kata sandi.
        target: String,
    },
}

/// Membaca `DATABASE_URL` dari lingkungan lalu menyambung.
///
/// # Errors
///
/// [`StartupError`]; lihat [`connect`].
pub async fn connect_from_env() -> Result<PgPool, StartupError> {
    let url = std::env::var(DATABASE_URL_VAR).map_err(|_| StartupError::MissingUrl)?;
    connect(&url).await
}

/// Membuat pool worker: maksimum 5 koneksi, batas ambil 5 detik, `statement_timeout` 15 detik,
/// lalu menguji satu koneksi (ping).
///
/// # Errors
///
/// - [`StartupError::InvalidUrl`] bila `url` bukan URL PostgreSQL;
/// - [`StartupError::Unreachable`] bila koneksi atau ping gagal.
pub async fn connect(url: &str) -> Result<PgPool, StartupError> {
    let options = PgConnectOptions::from_str(url)
        .map_err(|_| StartupError::InvalidUrl)?
        .options([("statement_timeout", STATEMENT_TIMEOUT_MS)]);
    let target = format!(
        "{}:{}/{}",
        options.get_host(),
        options.get_port(),
        options.get_database().unwrap_or("-")
    );
    let unreachable = || StartupError::Unreachable {
        target: target.clone(),
    };
    let pool = PgPoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .acquire_timeout(ACQUIRE_TIMEOUT)
        .connect_with(options)
        .await
        .map_err(|_| unreachable())?;
    let mut conn = pool.acquire().await.map_err(|_| unreachable())?;
    conn.ping().await.map_err(|_| unreachable())?;
    drop(conn);
    Ok(pool)
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn invalid_url_is_rejected_without_echoing_it() {
        let error = connect("bukan-url-sama-sekali-RAHASIA").await.unwrap_err();
        assert_eq!(error, StartupError::InvalidUrl);
        assert!(!error.to_string().contains("RAHASIA"));
    }

    #[tokio::test]
    async fn unreachable_database_names_the_target_but_never_the_credentials() {
        let error = connect("postgres://pengguna:KataSandiRahasia@127.0.0.1:1/toko")
            .await
            .unwrap_err();
        let message = error.to_string();
        assert_eq!(
            message,
            "database tidak dapat dihubungi di 127.0.0.1:1/toko"
        );
        assert!(!message.contains("KataSandiRahasia") && !message.contains("pengguna"));
    }

    #[tokio::test]
    async fn connect_applies_pool_limits_and_statement_timeout() {
        let url = std::env::var(DATABASE_URL_VAR).unwrap();
        let worker = connect(&url).await.unwrap();
        assert_eq!(worker.options().get_max_connections(), MAX_CONNECTIONS);
        assert_eq!(worker.options().get_acquire_timeout(), ACQUIRE_TIMEOUT);
        let shown = sqlx::query_scalar!(r#"SELECT current_setting('statement_timeout') AS "t!""#)
            .fetch_one(&worker)
            .await
            .unwrap();
        assert_eq!(shown, "15s");
    }
}
