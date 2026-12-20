//! Pool PostgreSQL milik API (SPEC-005 C1, Requirement 1.3 dan 1.5). Terpisah dari pool worker.

use std::str::FromStr;
use std::time::Duration;

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{Connection, PgPool};

use crate::config::Secret;

/// Jumlah koneksi maksimum API.
pub const MAX_CONNECTIONS: u32 = 10;
/// Batas waktu mengambil koneksi dari pool.
pub const ACQUIRE_TIMEOUT: Duration = Duration::from_secs(3);
/// `statement_timeout` PostgreSQL, dalam milidetik.
const STATEMENT_TIMEOUT_MS: &str = "5000";

/// Kegagalan menyiapkan koneksi database saat startup. Pesannya tidak pernah memuat kata sandi.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartupError {
    /// URL tidak bisa dibaca sebagai URL PostgreSQL.
    #[error("DATABASE_URL tidak valid (bukan URL PostgreSQL)")]
    InvalidUrl,
    /// Database tidak dapat dihubungi; hanya alamat tujuan yang disebut.
    #[error("database tidak dapat dihubungi di {target}")]
    Unreachable {
        /// `host:port/nama_database`, tanpa pengguna dan kata sandi.
        target: String,
    },
}

/// Membuat pool API (maks 10 koneksi, ambil 3 detik, `statement_timeout` 5 detik) lalu menguji
/// satu koneksi dengan `SELECT 1`.
///
/// # Errors
///
/// - [`StartupError::InvalidUrl`] bila URL bukan URL PostgreSQL;
/// - [`StartupError::Unreachable`] bila koneksi atau pengujian gagal.
pub async fn connect(url: &Secret) -> Result<PgPool, StartupError> {
    let options = PgConnectOptions::from_str(url.expose())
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
    sqlx::query("SELECT 1")
        .execute(&mut *conn)
        .await
        .map_err(|_| unreachable())?;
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
        let error = connect(&Secret::new("bukan-url-RAHASIA"))
            .await
            .unwrap_err();
        assert_eq!(error, StartupError::InvalidUrl);
        assert!(!error.to_string().contains("RAHASIA"));
    }

    #[tokio::test]
    async fn unreachable_database_names_target_but_not_credentials() {
        let url = Secret::new("postgres://pengguna:KataSandiRahasia@127.0.0.1:1/toko");
        let message = connect(&url).await.unwrap_err().to_string();
        assert_eq!(
            message,
            "database tidak dapat dihubungi di 127.0.0.1:1/toko"
        );
    }

    #[tokio::test]
    async fn pool_has_documented_limits_and_statement_timeout() {
        let url = Secret::new(std::env::var("DATABASE_URL").unwrap());
        let pool = connect(&url).await.unwrap();
        assert_eq!(pool.options().get_max_connections(), MAX_CONNECTIONS);
        assert_eq!(pool.options().get_acquire_timeout(), ACQUIRE_TIMEOUT);
        let shown: String = sqlx::query_scalar("SELECT current_setting('statement_timeout')")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(shown, "5s");
    }
}
