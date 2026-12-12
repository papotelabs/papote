//! The address a link's URL names on this computer or the person's network (wiki: External MCP
//! servers › Network rules 3): what the settings page and the `link-mcp` card ask the person to
//! confirm before anything connects to it. Only the URL's literal host is read here (an IP, or
//! `localhost`); a name that resolves to such an address is found by the client when it
//! connects, as [`super::ports::LinkError::LocalAddress`].

use super::check::is_link_local;
use crate::plugin::network::{canonical, is_internal};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr};
use ts_rs::TS;
use url::{Host, Url};

/// An address on this computer or the person's network that a link would reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct LocalAddress {
    /// The address the person is asked to confirm.
    pub address: IpAddr,
    /// Whether it is this computer or another one of the network: the words differ.
    pub kind: LocalKind,
}

/// Where a local address is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum LocalKind {
    /// This computer (`127.x`, `::1`, `localhost`).
    Loopback,
    /// Another address of the person's network.
    Private,
}

impl LocalAddress {
    /// `address` as a local address; `None` when it is public, or link-local (never allowed,
    /// so never offered for confirmation).
    pub fn of(address: IpAddr) -> Option<Self> {
        if !is_internal(address) || is_link_local(address) {
            return None;
        }
        let kind = if canonical(address).is_loopback() {
            LocalKind::Loopback
        } else {
            LocalKind::Private
        };
        Some(Self { address, kind })
    }
}

/// The local address `url`'s literal host names (`localhost` reads as `127.0.0.1`), or `None`
/// for a public address, a name, or an address that is not a URL.
pub fn local_address_of(url: &str) -> Option<LocalAddress> {
    let url = Url::parse(url).ok()?;
    let address = match url.host()? {
        Host::Ipv4(v4) => IpAddr::V4(v4),
        Host::Ipv6(v6) => IpAddr::V6(v6),
        Host::Domain("localhost") => IpAddr::V4(Ipv4Addr::LOCALHOST),
        Host::Domain(_) => return None,
    };
    LocalAddress::of(address)
}

/// The local address `url` names that `confirmed` does not cover: what the person must
/// confirm before the link may connect. `None` when nothing is to confirm.
pub fn unconfirmed_address(url: &str, confirmed: Option<IpAddr>) -> Option<LocalAddress> {
    let local = local_address_of(url)?;
    let covered = confirmed.is_some_and(|c| canonical(c) == canonical(local.address));
    (!covered).then_some(local)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(text: &str) -> IpAddr {
        text.parse().unwrap()
    }

    #[test]
    fn a_literal_host_on_this_computer_or_network_needs_confirming() {
        let loopback = LocalAddress {
            address: ip("127.0.0.1"),
            kind: LocalKind::Loopback,
        };
        assert_eq!(
            local_address_of("http://localhost:8080/mcp"),
            Some(loopback)
        );
        assert_eq!(local_address_of("https://127.0.0.1/mcp"), Some(loopback));
        assert_eq!(
            local_address_of("https://10.0.0.5:8080/mcp"),
            Some(LocalAddress {
                address: ip("10.0.0.5"),
                kind: LocalKind::Private
            })
        );
        assert_eq!(
            local_address_of("https://[::1]/mcp").unwrap().address,
            ip("::1")
        );
        assert_eq!(local_address_of("https://mcp.acme.example/mcp"), None);
        assert_eq!(local_address_of("https://93.184.216.34/mcp"), None);
        assert_eq!(local_address_of("https://169.254.169.254/"), None, "never");
        assert_eq!(local_address_of("not a url"), None);
    }

    #[test]
    fn a_confirmed_address_needs_nothing_more() {
        let url = "https://10.0.0.5/mcp";
        assert!(unconfirmed_address(url, None).is_some());
        assert!(unconfirmed_address(url, Some(ip("10.0.0.6"))).is_some());
        assert_eq!(unconfirmed_address(url, Some(ip("10.0.0.5"))), None);
        assert_eq!(unconfirmed_address(url, Some(ip("::ffff:10.0.0.5"))), None);
    }
}
