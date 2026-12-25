//! `Cache_Refresher`: mengosongkan cache toko di Next.js saat katalog atau stok berubah
//! (SPEC-013 C8, Requirement 10.2 sampai 10.4).
//!
//! Hanya menelepon `POST /internal/revalidate` di loopback dengan rahasia bersama; tidak pernah
//! mengirim isi Event. Idempoten: mengosongkan cache dua kali tidak berbahaya.

use std::error::Error as _;
use std::fmt;
use std::io::ErrorKind;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::Empty;
use hyper::{Method, Request, StatusCode, Uri};
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use outbox::{ConsumerError, Event, EventConsumer, HandleFuture, Subscription};

/// Nama Consumer di `delivered_to`.
pub const NAME: &str = "cache_refresher";
/// Panjang minimum rahasia bersama.
pub const SECRET_MIN_LEN: usize = 32;
/// Alamat Next.js bawaan.
pub const DEFAULT_WEB_URL: &str = "http://127.0.0.1:3000";
/// Batas waktu satu pemanggilan (Requirement 10.4).
pub const TIMEOUT: Duration = Duration::from_secs(3);

/// Event katalog dan stok yang mengubah tampilan toko (nama dan versi sama dengan konteks
/// pemiliknya: `ProdukDiubah`, `KategoriDiubah`, `StokDiubah`, `StokMenipis`).
const SUBSCRIPTIONS: &[Subscription] = &[
    Subscription {
        event_type: "ProdukDiubah",
        max_version: 1,
    },
    Subscription {
        event_type: "KategoriDiubah",
        max_version: 1,
    },
    Subscription {
        event_type: "StokDiubah",
        max_version: 1,
    },
    Subscription {
        event_type: "StokMenipis",
        max_version: 1,
    },
];

/// Konfigurasi tidak sah; pesannya menyebut nama variabel, tidak pernah nilainya.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum CacheConfigError {
    /// `REVALIDATE_SECRET` tidak ada.
    #[error("REVALIDATE_SECRET belum diatur")]
    SecretMissing,
    /// `REVALIDATE_SECRET` kurang dari 32 karakter.
    #[error("REVALIDATE_SECRET minimal 32 karakter")]
    SecretTooShort,
    /// `WEB_INTERNAL_URL` bukan alamat `http://host[:port]` yang sah.
    #[error("WEB_INTERNAL_URL harus berbentuk http://host[:port] tanpa jalur")]
    UrlInvalid,
    /// `WEB_INTERNAL_URL` bukan loopback.
    #[error("WEB_INTERNAL_URL harus alamat loopback (127.0.0.1, [::1], atau localhost)")]
    UrlNotLoopback,
}

/// Konfigurasi `Cache_Refresher`.
#[derive(Clone, PartialEq, Eq)]
pub struct CacheRefresherConfig {
    endpoint: Uri,
    secret: String,
}

impl fmt::Debug for CacheRefresherConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CacheRefresherConfig")
            .field("endpoint", &self.endpoint)
            .field("secret", &"<disembunyikan>")
            .finish()
    }
}

impl CacheRefresherConfig {
    /// Membentuk konfigurasi dari nilai mentah (`WEB_INTERNAL_URL` kosong berarti bawaan).
    ///
    /// # Errors
    ///
    /// [`CacheConfigError`] bila rahasia kosong atau pendek, atau alamat tidak sah atau bukan
    /// loopback.
    pub fn parse(secret: Option<&str>, url: Option<&str>) -> Result<Self, CacheConfigError> {
        let secret = secret.map(str::trim).filter(|s| !s.is_empty());
        let secret = secret.ok_or(CacheConfigError::SecretMissing)?;
        if secret.chars().count() < SECRET_MIN_LEN {
            return Err(CacheConfigError::SecretTooShort);
        }
        let raw = url
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .unwrap_or(DEFAULT_WEB_URL);
        let uri: Uri = raw.parse().map_err(|_| CacheConfigError::UrlInvalid)?;
        let path_ok = matches!(uri.path(), "" | "/") && uri.query().is_none();
        let authority = uri.authority().filter(|_| path_ok);
        let (Some("http"), Some(authority)) = (uri.scheme_str(), authority) else {
            return Err(CacheConfigError::UrlInvalid);
        };
        if authority.as_str().contains('@') {
            return Err(CacheConfigError::UrlInvalid);
        }
        if !matches!(
            authority.host(),
            "127.0.0.1" | "[::1]" | "::1" | "localhost"
        ) {
            return Err(CacheConfigError::UrlNotLoopback);
        }
        let endpoint = format!("http://{authority}/internal/revalidate")
            .parse()
            .map_err(|_| CacheConfigError::UrlInvalid)?;
        Ok(Self {
            endpoint,
            secret: secret.to_owned(),
        })
    }

    /// Membaca `REVALIDATE_SECRET` dan `WEB_INTERNAL_URL` dari lingkungan.
    ///
    /// # Errors
    ///
    /// Sama dengan [`CacheRefresherConfig::parse`].
    pub fn from_env() -> Result<Self, CacheConfigError> {
        Self::parse(
            std::env::var("REVALIDATE_SECRET").ok().as_deref(),
            std::env::var("WEB_INTERNAL_URL").ok().as_deref(),
        )
    }
}

/// Consumer yang mengosongkan cache toko.
#[derive(Debug, Clone)]
pub struct CacheRefresher {
    config: CacheRefresherConfig,
    timeout: Duration,
}

impl CacheRefresher {
    /// Merakit dengan batas waktu bawaan 3 detik.
    #[must_use]
    pub fn new(config: CacheRefresherConfig) -> Self {
        Self {
            config,
            timeout: TIMEOUT,
        }
    }

    /// Mengganti batas waktu (dipakai uji).
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    async fn call(&self) -> Result<(), ConsumerError> {
        let client: Client<_, Empty<Bytes>> = Client::builder(TokioExecutor::new()).build_http();
        let request = Request::builder()
            .method(Method::POST)
            .uri(self.config.endpoint.clone())
            .header("authorization", format!("Bearer {}", self.config.secret))
            .body(Empty::<Bytes>::new())
            .map_err(|_| ConsumerError::Permanent {
                code: "CACHE_REQUEST_INVALID",
            })?;
        let sent = tokio::time::timeout(self.timeout, client.request(request)).await;
        match sent {
            Err(_) => Err(ConsumerError::Retryable {
                code: "CACHE_TIMEOUT",
            }),
            // Next.js mati: cache memorinya ikut hilang, jadi tidak ada yang perlu dikosongkan.
            Ok(Err(error)) if is_connection_refused(&error) => Ok(()),
            Ok(Err(_)) => Err(ConsumerError::Retryable {
                code: "CACHE_UNREACHABLE",
            }),
            Ok(Ok(response)) => match response.status() {
                StatusCode::NO_CONTENT => Ok(()),
                StatusCode::UNAUTHORIZED => Err(ConsumerError::Retryable {
                    code: "CACHE_UNAUTHORIZED",
                }),
                _ => Err(ConsumerError::Retryable {
                    code: "CACHE_REFRESH_FAILED",
                }),
            },
        }
    }
}

fn is_connection_refused(error: &hyper_util::client::legacy::Error) -> bool {
    if !error.is_connect() {
        return false;
    }
    let mut source = error.source();
    while let Some(cause) = source {
        if let Some(io) = cause.downcast_ref::<std::io::Error>()
            && io.kind() == ErrorKind::ConnectionRefused
        {
            return true;
        }
        source = cause.source();
    }
    false
}

impl EventConsumer for CacheRefresher {
    fn name(&self) -> &'static str {
        NAME
    }

    fn subscriptions(&self) -> &'static [Subscription] {
        SUBSCRIPTIONS
    }

    fn handle<'a>(&'a self, _event: &'a Event) -> HandleFuture<'a> {
        Box::pin(self.call())
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use outbox::Actor;
    use shared_kernel::{Clock, SystemClock};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    const SECRET: &str = "uji-uji-uji-uji-uji-uji-uji-uji-";

    fn event() -> Event {
        Event {
            id: shared_kernel::EventId::new(),
            event_type: "ProdukDiubah".to_owned(),
            version: 1,
            occurred_at: SystemClock.now(),
            actor: Actor::system(),
            payload: serde_json::json!({"product_id": "x"}),
        }
    }

    fn refresher(port: u16, timeout: Duration) -> CacheRefresher {
        let url = format!("http://127.0.0.1:{port}");
        let config = CacheRefresherConfig::parse(Some(SECRET), Some(&url)).unwrap();
        CacheRefresher::new(config).with_timeout(timeout)
    }

    /// Server tiruan: membaca satu permintaan, menjawab `reply` (atau diam bila `None`), dan
    /// mengembalikan teks permintaan.
    async fn fake_server(reply: Option<&'static str>) -> (u16, tokio::task::JoinSet<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut tasks = tokio::task::JoinSet::new();
        tasks.spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0_u8; 4096];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).into_owned();
            if let Some(reply) = reply {
                socket.write_all(reply.as_bytes()).await.unwrap();
                socket.shutdown().await.ok();
            } else {
                tokio::time::sleep(Duration::from_secs(5)).await;
            }
            request
        });
        (port, tasks)
    }

    const NO_CONTENT: &str =
        "HTTP/1.1 204 No Content\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";

    #[tokio::test]
    async fn tc173_204_is_success_and_the_request_carries_only_the_secret() {
        let (port, mut server) = fake_server(Some(NO_CONTENT)).await;
        refresher(port, TIMEOUT).handle(&event()).await.unwrap();
        let request = server.join_next().await.unwrap().unwrap().to_lowercase();
        assert!(
            request.starts_with("post /internal/revalidate http/1.1"),
            "{request}"
        );
        assert!(request.contains(&format!("authorization: bearer {SECRET}")));
        assert!(
            !request.contains("product_id"),
            "isi event tidak boleh dikirim"
        );
    }

    #[tokio::test]
    async fn tc173_refused_connection_counts_as_done() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        refresher(port, TIMEOUT).handle(&event()).await.unwrap();
    }

    #[tokio::test]
    async fn tc173_unauthorized_and_server_errors_are_retried() {
        for (reply, code) in [
            (
                "HTTP/1.1 401 Unauthorized\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                "CACHE_UNAUTHORIZED",
            ),
            (
                "HTTP/1.1 500 Internal Server Error\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                "CACHE_REFRESH_FAILED",
            ),
            (
                "HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                "CACHE_REFRESH_FAILED",
            ),
        ] {
            let (port, mut server) = fake_server(Some(reply)).await;
            let error = refresher(port, TIMEOUT).handle(&event()).await.unwrap_err();
            assert_eq!(error, ConsumerError::Retryable { code });
            server.join_next().await.unwrap().unwrap();
        }
    }

    #[tokio::test]
    async fn tc173_silence_past_the_limit_is_a_retryable_timeout() {
        let (port, mut server) = fake_server(None).await;
        let error = refresher(port, Duration::from_millis(150))
            .handle(&event())
            .await
            .unwrap_err();
        assert_eq!(
            error,
            ConsumerError::Retryable {
                code: "CACHE_TIMEOUT"
            }
        );
        server.abort_all();
    }

    #[test]
    fn config_validates_secret_and_loopback_url_without_echoing_values() {
        assert_eq!(
            CacheRefresherConfig::parse(None, None).unwrap_err(),
            CacheConfigError::SecretMissing
        );
        assert_eq!(
            CacheRefresherConfig::parse(Some("   "), None).unwrap_err(),
            CacheConfigError::SecretMissing
        );
        assert_eq!(
            CacheRefresherConfig::parse(Some("pendek"), None).unwrap_err(),
            CacheConfigError::SecretTooShort
        );
        for (url, want) in [
            ("https://127.0.0.1:3000", CacheConfigError::UrlInvalid),
            ("http://127.0.0.1:3000/jalur", CacheConfigError::UrlInvalid),
            ("http://127.0.0.1:3000/?a=1", CacheConfigError::UrlInvalid),
            (
                "http://pengguna@127.0.0.1:3000",
                CacheConfigError::UrlInvalid,
            ),
            ("bukan url", CacheConfigError::UrlInvalid),
            ("http://example.com", CacheConfigError::UrlNotLoopback),
            ("http://10.0.0.5:3000", CacheConfigError::UrlNotLoopback),
        ] {
            assert_eq!(
                CacheRefresherConfig::parse(Some(SECRET), Some(url)).unwrap_err(),
                want,
                "{url}"
            );
        }
        let ok = CacheRefresherConfig::parse(Some(SECRET), None).unwrap();
        assert_eq!(
            ok.endpoint.to_string(),
            "http://127.0.0.1:3000/internal/revalidate"
        );
        let ok = CacheRefresherConfig::parse(Some(SECRET), Some("http://localhost:4000/")).unwrap();
        assert_eq!(
            ok.endpoint.to_string(),
            "http://localhost:4000/internal/revalidate"
        );
        assert!(!format!("{ok:?}").contains(SECRET));
    }

    #[test]
    fn subscriptions_cover_the_four_catalog_and_stock_events() {
        let names: Vec<_> = SUBSCRIPTIONS.iter().map(|s| s.event_type).collect();
        assert_eq!(
            names,
            [
                "ProdukDiubah",
                "KategoriDiubah",
                "StokDiubah",
                "StokMenipis"
            ]
        );
    }
}
