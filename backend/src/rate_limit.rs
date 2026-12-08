//! A per-client request limit kept in memory: enough for one machine
//! (docs/decisiones/0009). Used on the goal endpoints that ask Trustless
//! Work for a transaction, so one client cannot spend the API's shared quota
//! (50 requests per minute) or fill the database with drafts.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::sync::{LazyLock, Mutex};

use axum::extract::{ConnectInfo, FromRequestParts};
use axum::http::request::Parts;

use crate::error::ApiError;

/// Header where Fly's proxy puts the address of the client that connected
/// to it (https://fly.io/docs/networking/request-headers/). Behind Fly it
/// cannot be forged: the proxy overwrites it. Anywhere else a client could
/// send any value, so it is only read on Fly (see [`FLY_ENV_VAR`]).
pub const CLIENT_IP_HEADER: &str = "fly-client-ip";

/// Variable Fly sets on every machine of an app
/// (https://fly.io/docs/machines/runtime-environment/): its presence says the
/// requests came through Fly's proxy.
pub const FLY_ENV_VAR: &str = "FLY_APP_NAME";

/// Whether this process runs on Fly, read once.
static BEHIND_FLY: LazyLock<bool> = LazyLock::new(|| std::env::var_os(FLY_ENV_VAR).is_some_and(|v| !v.is_empty()));

/// Most clients tracked at once. When the map is full even after dropping
/// finished windows, new clients share one bucket (`ClientIp(None)`), so a
/// flood of addresses cannot grow memory without bound.
const MAX_CLIENTS: usize = 10_000;

/// Who is making the request: on Fly, the address in [`CLIENT_IP_HEADER`];
/// else (or without the header) the socket's peer; else `None` (all such
/// requests share one bucket).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ClientIp(pub Option<IpAddr>);

impl ClientIp {
    /// The client of `parts`; `trust_fly_header` says whether
    /// [`CLIENT_IP_HEADER`] was set by Fly's proxy.
    pub fn of(parts: &Parts, trust_fly_header: bool) -> Self {
        let from_header = || {
            parts
                .headers
                .get(CLIENT_IP_HEADER)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse::<IpAddr>().ok())
        };
        let from_socket = || parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
        let header = if trust_fly_header { from_header() } else { None };
        Self(header.or_else(from_socket))
    }
}

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Ok(Self::of(parts, *BEHIND_FLY))
    }
}

/// At most `limit` requests per client in each fixed window of
/// `window_secs` seconds.
pub struct RateLimiter {
    limit: u32,
    window_secs: i64,
    max_clients: usize,
    /// Client -> (start of its current window, requests in it).
    windows: Mutex<HashMap<ClientIp, (i64, u32)>>,
}

impl RateLimiter {
    pub fn new(limit: u32, window_secs: i64) -> Self {
        Self::with_max_clients(limit, window_secs, MAX_CLIENTS)
    }

    fn with_max_clients(limit: u32, window_secs: i64, max_clients: usize) -> Self {
        Self {
            limit,
            window_secs: window_secs.max(1),
            max_clients: max_clients.max(1),
            windows: Mutex::new(HashMap::new()),
        }
    }

    /// Counts one request from `client` at `now` (unix seconds), or refuses
    /// it with `rate_limited` when the client is over the limit.
    pub fn check(&self, client: ClientIp, now: i64) -> Result<(), ApiError> {
        // A poisoned lock only means another request panicked mid-update;
        // the counts are still usable.
        let mut windows = self.windows.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut client = client;
        if !windows.contains_key(&client) && windows.len() >= self.max_clients {
            windows.retain(|_, (start, _)| now - *start < self.window_secs);
            if windows.len() >= self.max_clients {
                // Still full of live windows: count it in the shared bucket.
                // One entry over the cap at most, for that bucket.
                client = ClientIp(None);
            }
        }
        let entry = windows.entry(client).or_insert((now, 0));
        if now - entry.0 >= self.window_secs {
            *entry = (now, 0);
        }
        if entry.1 >= self.limit {
            let retry_after_secs = u64::try_from(entry.0 + self.window_secs - now).unwrap_or(1).max(1);
            return Err(ApiError::RateLimited { retry_after_secs });
        }
        entry.1 += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use axum::http::Request;

    use super::*;

    fn ip(s: &str) -> ClientIp {
        ClientIp(Some(s.parse().expect("ip")))
    }

    #[test]
    fn limits_each_client_per_window() {
        let limiter = RateLimiter::new(2, 60);
        assert!(limiter.check(ip("1.2.3.4"), 100).is_ok());
        assert!(limiter.check(ip("1.2.3.4"), 110).is_ok());
        let err = limiter.check(ip("1.2.3.4"), 120).expect_err("third");
        assert!(matches!(err, ApiError::RateLimited { retry_after_secs: 40 }), "{err:?}");
        // Other clients are counted apart.
        assert!(limiter.check(ip("5.6.7.8"), 120).is_ok());
        // A new window starts over.
        assert!(limiter.check(ip("1.2.3.4"), 160).is_ok());
    }

    #[test]
    fn a_flood_of_clients_shares_one_bucket_once_the_map_is_full() {
        let limiter = RateLimiter::with_max_clients(1, 60, 2);
        assert!(limiter.check(ip("1.1.1.1"), 100).is_ok());
        assert!(limiter.check(ip("2.2.2.2"), 100).is_ok());
        // Full of live windows: new clients go to the shared bucket.
        assert!(limiter.check(ip("3.3.3.3"), 100).is_ok());
        assert!(limiter.check(ip("4.4.4.4"), 100).is_err(), "shared bucket used up");
        assert!(limiter.windows.lock().expect("lock").len() <= 3, "never more than the cap plus the shared bucket");
        // Clients already tracked keep their own window.
        assert!(limiter.check(ip("1.1.1.1"), 100).is_err());
        // Finished windows make room again.
        assert!(limiter.check(ip("5.5.5.5"), 160).is_ok());
    }

    fn parts(header: Option<&str>, socket: bool) -> Parts {
        let mut builder = Request::builder();
        if let Some(value) = header {
            builder = builder.header(CLIENT_IP_HEADER, value);
        }
        let (mut parts, ()) = builder.body(()).expect("request").into_parts();
        if socket {
            parts.extensions.insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 1], 4000))));
        }
        parts
    }

    #[test]
    fn client_ip_reads_flys_header_only_behind_fly() {
        // Behind Fly: the header first, then the socket.
        assert_eq!(ClientIp::of(&parts(Some("203.0.113.7"), true), true), ip("203.0.113.7"));
        assert_eq!(ClientIp::of(&parts(Some("garbage"), true), true), ip("10.0.0.1"));
        // Elsewhere anyone can send the header: only the socket counts.
        assert_eq!(ClientIp::of(&parts(Some("203.0.113.7"), true), false), ip("10.0.0.1"));
        assert_eq!(ClientIp::of(&parts(Some("203.0.113.7"), false), false), ClientIp(None));
        assert_eq!(ClientIp::of(&parts(None, false), true), ClientIp(None));
    }
}
