//! The https transport of a remote source: `tough`'s [`Transport`] over the workspace's
//! `reqwest` (wiki: Updates and distribution › Checks and states),
//! rather than `tough`'s own `http` feature, which would bring a second HTTP and TLS stack.
//!
//! **Rules:** https only; at most [`MAX_REDIRECTS`] redirects, each to https; [`TIMEOUT`] to
//! connect and to get the headers; a body may stall [`deadline::IDLE`] and takes at most a
//! deadline sized to its length ([`Limits::for_length`]), not one short limit for a big package;
//! a `Papote/<version>` user agent. A 403, 404 or 410 is "file not
//! found", which `tough` needs to tell the end of the root chain (`N+1.root.json` absent) from a
//! failure; every other failure is "other". The sizes are `tough`'s `Limits`: it stops reading a
//! body past them.
//!
//! Plain http is taken only from a loopback address, and only by a transport made with
//! [`HttpsTransport::allowing_loopback_http`] (the tests' local server): nothing on another
//! machine is ever read without TLS.

use super::deadline::{Limits, guarded};
use futures_util::TryStreamExt;
use std::time::Duration;
use tough::{Transport, TransportError, TransportErrorKind, TransportStream};
use url::Url;

/// How long a connection, and the wait for an answer's headers, may take.
pub const TIMEOUT: Duration = Duration::from_secs(15);
/// The most redirects one request follows.
pub const MAX_REDIRECTS: usize = 3;

/// Reads a remote source's files over https. Cheap to clone: the connection pool is shared.
#[derive(Debug, Clone)]
pub struct HttpsTransport {
    client: reqwest::Client,
    loopback_http: bool,
}

/// The transport could not be made (the TLS stack failed to start).
#[derive(Debug, thiserror::Error)]
#[error("the https client could not be made: {0}")]
pub struct TransportBuildError(#[from] reqwest::Error);

impl HttpsTransport {
    /// The transport, identifying itself as `user_agent` (`Papote/<version>`).
    pub fn new(user_agent: &str) -> Result<Self, TransportBuildError> {
        Self::build(user_agent, false)
    }

    /// As [`HttpsTransport::new`], also reading plain http from a loopback address
    /// (`127.0.0.1`, `::1`, `localhost`): for a test server on this machine, never for a
    /// source.
    pub fn allowing_loopback_http(user_agent: &str) -> Result<Self, TransportBuildError> {
        Self::build(user_agent, true)
    }

    fn build(user_agent: &str, loopback_http: bool) -> Result<Self, TransportBuildError> {
        let redirects = reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() > MAX_REDIRECTS {
                attempt.error(format!("more than {MAX_REDIRECTS} redirects"))
            } else if !allowed(attempt.url(), loopback_http) {
                attempt.error("a redirect left https")
            } else {
                attempt.follow()
            }
        });
        let client = reqwest::Client::builder()
            .user_agent(user_agent)
            .connect_timeout(TIMEOUT)
            .redirect(redirects)
            .https_only(!loopback_http)
            .build()?;
        Ok(Self {
            client,
            loopback_http,
        })
    }
}

/// Whether `url` may be read: https, or plain http to a loopback host when allowed.
fn allowed(url: &Url, loopback_http: bool) -> bool {
    match url.scheme() {
        "https" => true,
        "http" if loopback_http => is_loopback(url),
        _ => false,
    }
}

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(d)) => d == "localhost",
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => false,
    }
}

#[tough::async_trait]
impl Transport for HttpsTransport {
    async fn fetch(&self, url: Url) -> Result<TransportStream, TransportError> {
        if !allowed(&url, self.loopback_http) {
            return Err(TransportError::new(
                TransportErrorKind::UnsupportedUrlScheme,
                url,
            ));
        }
        let other =
            |e: reqwest::Error| TransportError::new_with_cause(kind_of(&e), url.as_str(), e);
        let sent = tokio::time::timeout(TIMEOUT, self.client.get(url.clone()).send())
            .await
            .map_err(|_| {
                let cause = std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "no answer within the timeout",
                );
                TransportError::new_with_cause(TransportErrorKind::Other, url.as_str(), cause)
            })?;
        let response = sent
            .and_then(reqwest::Response::error_for_status)
            .map_err(other)?;
        let limits = Limits::for_length(response.content_length());
        let at = url.to_string();
        let stream = response.bytes_stream().map_err({
            let at = at.clone();
            move |e| TransportError::new_with_cause(TransportErrorKind::Other, at.as_str(), e)
        });
        Ok(Box::pin(guarded(Box::pin(stream), limits, at)))
    }
}

/// `FileNotFound` for the statuses a static host gives a missing file, as `tough` reads them.
fn kind_of(e: &reqwest::Error) -> TransportErrorKind {
    match e.status().map(|s| s.as_u16()) {
        Some(403 | 404 | 410) => TransportErrorKind::FileNotFound,
        _ => TransportErrorKind::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn https_always_plain_http_only_to_loopback_when_allowed() {
        assert!(allowed(&url("https://plugins.example/x"), false));
        assert!(!allowed(&url("http://plugins.example/x"), false));
        assert!(!allowed(&url("http://127.0.0.1:8080/x"), false));
        assert!(allowed(&url("http://127.0.0.1:8080/x"), true));
        assert!(allowed(&url("http://[::1]:8080/x"), true));
        assert!(allowed(&url("http://localhost/x"), true));
        assert!(!allowed(&url("http://plugins.example/x"), true));
        assert!(!allowed(&url("http://10.0.0.1/x"), true));
        assert!(!allowed(&url("file:///c:/x"), true));
        assert!(!allowed(&url("ftp://127.0.0.1/x"), true));
    }
}
