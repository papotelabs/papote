//! The rules a link's fields must keep before it is saved (wiki: External MCP servers › What a
//! link is, Authentication, Network rules 1, 3 and 4). Only the shape is judged here: a name an
//! address resolves to is judged by the client at every connection, against the same
//! confirmation ([`super::record::Link::local_address`]).

use super::field::LinkField;
use super::record::{Link, LinkAuth, MAX_CALL_TIMEOUT_SECONDS, MIN_CALL_TIMEOUT_SECONDS};
use crate::plugin::names::is_bidi_control;
use crate::plugin::network::{canonical, is_internal};
use std::net::IpAddr;
use url::{Host, Url};

/// Longest name, in characters.
pub const MAX_LINK_NAME: usize = 60;
/// Longest address, in characters.
pub const MAX_LINK_URL: usize = 2_000;
/// Longest header name.
pub const MAX_HEADER_NAME: usize = 64;

/// The sentence an address with credentials, a query or a fragment is refused with: a key there
/// would sit in plain settings.
const NO_KEY_IN_URL: &str = "use a bearer token or a header to pass a key";

/// Headers Papote sets itself, which a custom header may not replace, compared without regard
/// to case. `Authorization` is the `bearer` kind's. The modern era's `Mcp-Method`, `Mcp-Name`
/// and every `Mcp-Param-*` are Papote's too.
const OWN_HEADERS: [&str; 12] = [
    "host",
    "content-type",
    "content-length",
    "accept",
    "origin",
    "cookie",
    "mcp-session-id",
    "mcp-protocol-version",
    "transfer-encoding",
    "authorization",
    "mcp-method",
    "mcp-name",
];

/// Every rule of the record: its name, address (with its confirmed local address), header
/// name (required for, and only for, [`LinkAuth::Header`]) and call limit.
pub fn check_link(link: &Link) -> Result<(), String> {
    check_link_field(link).map_err(|(_, words)| words)
}

/// [`check_link`], naming the form field the first refused rule belongs to.
pub fn check_link_field(link: &Link) -> Result<(), (LinkField, String)> {
    check_name(&link.name).map_err(|w| (LinkField::Name, w))?;
    check_url(&link.url, link.local_address).map_err(|w| (LinkField::Url, w))?;
    let header = |w: String| (LinkField::HeaderName, w);
    match (link.auth, &link.header_name) {
        (LinkAuth::Header, Some(name)) => check_header_name(name).map_err(header)?,
        (LinkAuth::Header, None) => return Err(header("a custom header needs its name".into())),
        (_, Some(_)) => return Err(header("a header name is only for a custom header".into())),
        (_, None) => {}
    }
    let client = |w: String| (LinkField::ClientId, w);
    match (link.auth, &link.client_id) {
        (LinkAuth::OAuth, Some(id)) => check_client_id(id).map_err(client)?,
        (_, Some(_)) => return Err(client("a client id is only for OAuth".into())),
        (_, None) => {}
    }
    let limits = MIN_CALL_TIMEOUT_SECONDS..=MAX_CALL_TIMEOUT_SECONDS;
    if !limits.contains(&link.call_timeout_seconds) {
        return Err((
            LinkField::CallTimeoutSeconds,
            format!(
                "the call timeout must be {MIN_CALL_TIMEOUT_SECONDS} to \
                 {MAX_CALL_TIMEOUT_SECONDS} seconds"
            ),
        ));
    }
    Ok(())
}

/// A name the person reads: 1 to [`MAX_LINK_NAME`] characters, one line, no control or bidi
/// character, not blank.
pub fn check_name(name: &str) -> Result<(), String> {
    let count = name.chars().count();
    if name.trim().is_empty() || count > MAX_LINK_NAME {
        return Err(format!("the name must be 1 to {MAX_LINK_NAME} characters"));
    }
    if name.chars().any(|c| c.is_control() || is_bidi_control(c)) {
        return Err("the name must be one line of plain text".into());
    }
    Ok(())
}

/// An address's shape. `https://`, no user, no password, no query, no fragment, at most
/// [`MAX_LINK_URL`] characters. A literal host on this computer or network passes only when it
/// is the `confirmed` address; a link-local one never. `http://` only to loopback
/// (`localhost`, `127.x`, `[::1]`), and only with a confirmed loopback address, since a token
/// would otherwise cross a network in clear.
pub fn check_url(text: &str, confirmed: Option<IpAddr>) -> Result<(), String> {
    if text.chars().count() > MAX_LINK_URL {
        return Err(format!("the address is over {MAX_LINK_URL} characters"));
    }
    let url = Url::parse(text).map_err(|e| format!("not an address: {e}"))?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(format!(
            "the address holds a user or a password: {NO_KEY_IN_URL}"
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(format!(
            "the address holds a query or a fragment: {NO_KEY_IN_URL}"
        ));
    }
    if let Some(address) = confirmed {
        check_local_address(address)?;
    }
    let literal = match url.host() {
        Some(Host::Ipv4(v4)) => Some(IpAddr::V4(v4)),
        Some(Host::Ipv6(v6)) => Some(IpAddr::V6(v6)),
        Some(Host::Domain(_)) => None,
        None => return Err("the address has no host".into()),
    };
    if let Some(address) = literal {
        check_address(address, confirmed)?;
    }
    match url.scheme() {
        "https" => Ok(()),
        "http" => {
            let loopback_host = match literal {
                Some(address) => canonical(address).is_loopback(),
                None => url.host_str() == Some("localhost"),
            };
            let confirmed_loopback = confirmed.is_some_and(|a| canonical(a).is_loopback());
            if loopback_host && confirmed_loopback {
                Ok(())
            } else {
                Err("http:// is allowed only to this computer, once confirmed: use https://".into())
            }
        }
        other => Err(format!(
            "the address must start with https://, not {other}://"
        )),
    }
}

/// An address a link may connect to: public, or the one the person `confirmed`; never
/// link-local. Judges a literal host here, and every address a name resolves to in the client,
/// at each connection, so the two cannot disagree.
pub fn check_address(address: IpAddr, confirmed: Option<IpAddr>) -> Result<(), String> {
    if is_link_local(address) {
        return Err(format!(
            "{address} is a link-local address, which a link never reaches"
        ));
    }
    if !is_internal(address) {
        return Ok(());
    }
    if confirmed.is_some_and(|c| canonical(c) == canonical(address)) {
        return Ok(());
    }
    Err(format!(
        "{address} is on this computer or your network: connect to it only once you confirm it"
    ))
}

/// The address the person confirmed: never link-local (`169.254.0.0/16`, `fe80::/10`), which
/// holds cloud metadata services, confirmation or not.
pub fn check_local_address(address: IpAddr) -> Result<(), String> {
    if is_link_local(address) {
        return Err(format!(
            "{address} is a link-local address, which a link never reaches"
        ));
    }
    Ok(())
}

/// Whether `address` is link-local, an IPv4 one carried in IPv6 included.
pub fn is_link_local(address: IpAddr) -> bool {
    match canonical(address) {
        IpAddr::V4(v4) => v4.is_link_local(),
        IpAddr::V6(v6) => (v6.segments()[0] & 0xffc0) == 0xfe80,
    }
}

/// A custom header's name: an HTTP token (`[A-Za-z0-9-]+`), at most [`MAX_HEADER_NAME`]
/// characters, not one Papote sets itself.
pub fn check_header_name(name: &str) -> Result<(), String> {
    let token = !name.is_empty()
        && name.len() <= MAX_HEADER_NAME
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !token {
        return Err(format!(
            "the header name must be 1 to {MAX_HEADER_NAME} letters, digits and '-'"
        ));
    }
    let lower = name.to_ascii_lowercase();
    if OWN_HEADERS.contains(&lower.as_str()) || lower.starts_with("mcp-param-") {
        return Err(format!("{name} is a header Papote sets itself"));
    }
    Ok(())
}

/// Longest OAuth client id typed.
pub const MAX_CLIENT_ID: usize = 200;

/// An OAuth client id the person typed: 1 to [`MAX_CLIENT_ID`] visible ASCII characters
/// (spaces inside allowed), none at the ends. It goes into the authorize address and the token
/// requests as it is.
pub fn check_client_id(id: &str) -> Result<(), String> {
    let fits = !id.is_empty()
        && id.len() <= MAX_CLIENT_ID
        && id.trim() == id
        && id.chars().all(|c| c.is_ascii_graphic() || c == ' ');
    if fits {
        Ok(())
    } else {
        Err(format!(
            "the client id must be 1 to {MAX_CLIENT_ID} visible ASCII characters, no space at \
             either end"
        ))
    }
}

/// A custom header's value: visible ASCII (and spaces inside), not empty.
pub fn check_header_value(value: &str) -> Result<(), String> {
    let visible =
        !value.trim().is_empty() && value.chars().all(|c| c.is_ascii_graphic() || c == ' ');
    if visible {
        Ok(())
    } else {
        Err("the header value must be visible ASCII characters".into())
    }
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
