//! The pinned dial (wiki: External MCP servers › Network rules 2 to 5): an HTTP client that
//! resolves the server's name itself, judges each address with the address rule
//! ([`check_address`]: public, or the one address the person confirmed, never link-local) and
//! hands `reqwest` only the addresses judged, so the connection goes to an address judged and a
//! name cannot change between the check and the connection. It is asked at every new
//! connection. A literal address in the URL is not resolved; the caller judges it by the same
//! rule before every request ([`check_url`] for a link, [`crate::net`] for the flow).
//!
//! `reqwest` was chosen over a `hyper` client on `papote_proxy::dial` (the spec's open point)
//! because its resolver hook does the pinning: a test proves a name resolving to `127.0.0.1` is
//! refused unless that address was confirmed. No redirect is followed, no proxy of the system
//! is used, and only HTTP/1.1 is spoken.
//!
//! [`check_url`]: papote_core::link::check::check_url

use crate::OAuthError;
use papote_core::link::check::check_address;
use papote_core::link::local::LocalAddress;
use reqwest::Response;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::error::Error;
use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

/// The address rules refused every address a name resolved to, in words for the person, and
/// the address the person may confirm when it is one of this computer or their network.
#[derive(Debug)]
struct Refusal(String, Option<IpAddr>);

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for Refusal {}

/// Resolves a name and keeps the addresses the dial may reach.
#[derive(Debug)]
struct PinnedResolver {
    confirmed: Option<IpAddr>,
}

impl Resolve for PinnedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        let confirmed = self.confirmed;
        Box::pin(async move {
            let found: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await
                .map_err(|_| Refusal(format!("{host} does not resolve to an address"), None))?
                .collect();
            let addresses = judge(&host, found, confirmed)?;
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

/// The addresses of `found` the dial may reach, or the refusal naming the first refused.
fn judge(
    host: &str,
    found: Vec<SocketAddr>,
    confirmed: Option<IpAddr>,
) -> Result<Vec<SocketAddr>, Refusal> {
    let (allowed, refused): (Vec<_>, Vec<_>) = found
        .into_iter()
        .partition(|a| check_address(a.ip(), confirmed).is_ok());
    match (allowed.is_empty(), refused.first()) {
        (false, _) => Ok(allowed),
        (true, Some(address)) => Err(Refusal(
            format!(
                "{host} resolves to {}, a loopback, link-local or private address, which the \
                 link does not name",
                address.ip()
            ),
            LocalAddress::of(address.ip()).map(|l| l.address),
        )),
        (true, None) => Err(Refusal(
            format!("{host} does not resolve to an address"),
            None,
        )),
    }
}

/// The HTTP client of a dial whose confirmed local address is `confirmed`, connecting within
/// `connect` (resolving the name included).
pub fn http_client(
    confirmed: Option<IpAddr>,
    connect: Duration,
) -> Result<reqwest::Client, OAuthError> {
    reqwest::Client::builder()
        .dns_resolver(Arc::new(PinnedResolver { confirmed }))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .http1_only()
        .connect_timeout(connect)
        .user_agent(concat!("papote/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| OAuthError::Network(e.to_string()))
}

/// The error a failed `send` is: the address rules' refusal when they refused (an address the
/// person may confirm apart), else the network's deepest words.
pub fn send_fault(error: &reqwest::Error) -> OAuthError {
    let mut source: Option<&(dyn Error + 'static)> = Some(error);
    let mut deepest = error.to_string();
    while let Some(e) = source {
        if let Some(Refusal(words, local)) = e.downcast_ref::<Refusal>() {
            return match local {
                Some(address) => OAuthError::LocalAddress {
                    address: *address,
                    words: words.clone(),
                },
                None => OAuthError::Refused(words.clone()),
            };
        }
        deepest = e.to_string();
        source = e.source();
    }
    OAuthError::Network(deepest)
}

/// The body of `response`, failing past `max` bytes.
pub async fn read_capped(mut response: Response, max: usize) -> Result<Vec<u8>, OAuthError> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|e| send_fault(&e))? {
        if body.len() + chunk.len() > max {
            return Err(OAuthError::TooLarge(max));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> SocketAddr {
        SocketAddr::new(text.parse().unwrap(), 0)
    }

    #[test]
    fn only_judged_addresses_are_handed_on() {
        let both = vec![at("127.0.0.1"), at("93.184.216.34")];
        assert_eq!(judge("h", both, None).unwrap(), [at("93.184.216.34")]);
        let local = vec![at("10.0.0.5")];
        let e = judge("lab.example", local.clone(), None).unwrap_err();
        assert_eq!(
            e.0,
            "lab.example resolves to 10.0.0.5, a loopback, link-local or private address, \
             which the link does not name"
        );
        assert_eq!(
            e.1,
            Some("10.0.0.5".parse().unwrap()),
            "the person may confirm it"
        );
        let confirmed = Some("10.0.0.5".parse().unwrap());
        assert_eq!(judge("h", local, confirmed).unwrap(), [at("10.0.0.5")]);
        let metadata = vec![at("169.254.169.254")];
        let confirmed = Some("169.254.169.254".parse().unwrap());
        let e = judge("h", metadata, confirmed).unwrap_err();
        assert_eq!(e.1, None, "link-local is never offered for confirming");
        assert!(judge("h", Vec::new(), None).is_err());
    }
}
