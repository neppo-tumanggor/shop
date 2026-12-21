//! IP klien untuk Throttle dan Session (SPEC-006 Requirement 7.5).
//!
//! `X-Real-IP` hanya dipercaya bila peer langsung adalah loopback (Caddy di mesin yang sama,
//! ADR-012); selain itu header dari klien diabaikan sehingga tidak bisa dipalsukan untuk
//! menghindari batas IP.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use axum::extract::ConnectInfo;
use axum::extract::FromRequestParts;
use axum::http::HeaderMap;
use axum::http::request::Parts;
use domain_admin_access::ClientInfo;

/// IP klien dari `peer` dan header `X-Real-IP`.
#[must_use]
pub fn client_ip(peer: IpAddr, headers: &HeaderMap) -> IpAddr {
    if peer.is_loopback()
        && let Some(real) = headers
            .get("x-real-ip")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<IpAddr>().ok())
    {
        return real;
    }
    peer
}

/// Ekstraktor [`ClientInfo`]: IP (lihat [`client_ip`]) dan agen pengguna. Tidak pernah gagal;
/// tanpa informasi peer (mis. uji dengan `oneshot`) dipakai `0.0.0.0` sehingga semuanya jatuh ke
/// satu ember Throttle, bukan lolos tanpa batas.
#[derive(Debug, Clone)]
pub struct Client(pub ClientInfo);

impl<S: Send + Sync> FromRequestParts<S> for Client {
    type Rejection = std::convert::Infallible;

    #[allow(clippy::unused_async_trait_impl)] // Tanda tangan trait.
    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |info| info.0.ip());
        let user_agent = parts
            .headers
            .get(axum::http::header::USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        Ok(Self(ClientInfo {
            ip: client_ip(peer, &parts.headers),
            user_agent,
        }))
    }
}

#[allow(clippy::unwrap_used, clippy::expect_used)] // Kode uji (engineering-standards 2.1).
#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;
    use proptest::prelude::*;

    fn headers(real: &str) -> HeaderMap {
        let mut map = HeaderMap::new();
        map.insert("x-real-ip", HeaderValue::from_str(real).unwrap());
        map
    }

    #[test]
    fn loopback_peer_trusts_a_valid_real_ip() {
        let peer: IpAddr = "127.0.0.1".parse().unwrap();
        assert_eq!(
            client_ip(peer, &headers("203.0.113.5")),
            "203.0.113.5".parse::<IpAddr>().unwrap()
        );
        assert_eq!(
            client_ip(peer, &headers(" 2001:db8::1 ")),
            "2001:db8::1".parse::<IpAddr>().unwrap()
        );
        let v6: IpAddr = "::1".parse().unwrap();
        assert_eq!(
            client_ip(v6, &headers("203.0.113.5")),
            "203.0.113.5".parse::<IpAddr>().unwrap()
        );
    }

    #[test]
    fn loopback_peer_ignores_garbage_and_missing_headers() {
        let peer: IpAddr = "127.0.0.1".parse().unwrap();
        assert_eq!(client_ip(peer, &headers("bukan-ip")), peer);
        assert_eq!(client_ip(peer, &headers("203.0.113.5, 10.0.0.1")), peer);
        assert_eq!(client_ip(peer, &HeaderMap::new()), peer);
    }

    #[test]
    fn a_remote_peer_cannot_spoof_the_header() {
        let peer: IpAddr = "198.51.100.7".parse().unwrap();
        assert_eq!(client_ip(peer, &headers("203.0.113.5")), peer);
    }

    proptest! {
        #[test]
        fn non_loopback_peers_always_win(a in 1_u8..=255, b: u8, c: u8, d: u8, real in "[ -~]{0,20}") {
            prop_assume!(a != 127);
            let peer = IpAddr::V4(Ipv4Addr::new(a, b, c, d));
            let mut map = HeaderMap::new();
            if let Ok(value) = HeaderValue::from_str(&real) {
                map.insert("x-real-ip", value);
            }
            prop_assert_eq!(client_ip(peer, &map), peer);
        }
    }
}
