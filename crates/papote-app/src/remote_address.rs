//! What the app accepts as a remote backend: its address (`https://host[:port]`) and its access
//! key (32 to 128 lowercase hex characters). Both are checked here and nowhere else; a refusal
//! is a sentence that never repeats what was typed, so a key pasted in the wrong box, or a
//! password in the address, cannot reach a log through an error.

use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};

/// The longest address text read.
const MAX_ADDRESS: usize = 300;

/// A checked `https://host[:port]`: a lowercase host name, an IPv4 address or a bracketed IPv6
/// one, and the port when one was given (1 to 65535). No user, path, query or fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    host: String,
    port: Option<u16>,
}

impl Address {
    /// The address as stored and shown: `https://host[:port]`.
    pub fn https(&self) -> String {
        format!("https://{}", self.authority())
    }

    /// The WebSocket address the shell connects to: `wss://host[:port]`.
    pub fn wss(&self) -> String {
        format!("wss://{}", self.authority())
    }

    fn authority(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        }
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.https())
    }
}

/// Checks `text` as a remote backend's address. Only `https://` is accepted (the key crosses the
/// network), the host must be ASCII (an internationalised name is written in its `xn--` form),
/// and nothing may follow the port but one `/`.
pub fn parse_address(text: &str) -> Result<Address, String> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_ADDRESS {
        return Err("The address is empty or too long.".into());
    }
    if !text.is_ascii() || text.bytes().any(|b| b.is_ascii_control() || b == b' ') {
        return Err(
            "The address has spaces or characters outside ASCII (write an international name in its xn-- form)."
                .into(),
        );
    }
    let Some(rest) = strip_https(text) else {
        return Err("The address must start with https:// (the access key must not cross the network in clear).".into());
    };
    if rest.contains('@') {
        return Err("The address must not carry a user or password.".into());
    }
    // One closing slash is only how an address is often copied.
    let rest = rest.strip_suffix('/').unwrap_or(rest);
    if rest.contains(['/', '?', '#', '\\', '%']) {
        return Err("The address must be a host and an optional port only, with no path, query or fragment.".into());
    }
    let (host, port) = split_host_port(rest)?;
    Ok(Address {
        host: check_host(host)?,
        port,
    })
}

/// `text` after a case-insensitive `https://`.
fn strip_https(text: &str) -> Option<&str> {
    let head = text.get(..8)?;
    head.eq_ignore_ascii_case("https://")
        .then(|| &text[8..])
        .filter(|rest| !rest.is_empty())
}

/// The host text and the port of `authority`.
fn split_host_port(authority: &str) -> Result<(&str, Option<u16>), String> {
    let (host, port) = if authority.starts_with('[') {
        let end = authority
            .find(']')
            .ok_or("The address has an unclosed [ for an IPv6 host.")?;
        let after = &authority[end + 1..];
        match after.strip_prefix(':') {
            Some(port) => (&authority[..=end], Some(port)),
            None if after.is_empty() => (&authority[..=end], None),
            None => return Err("The address has text after its IPv6 host.".into()),
        }
    } else {
        match authority.split_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (authority, None),
        }
    };
    let port = port.map(parse_port).transpose()?;
    Ok((host, port))
}

fn parse_port(text: &str) -> Result<u16, String> {
    const BAD: &str = "The port must be a number from 1 to 65535.";
    if text.is_empty() || text.len() > 5 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(BAD.into());
    }
    match text.parse::<u16>() {
        Ok(port) if port >= 1 => Ok(port),
        _ => Err(BAD.into()),
    }
}

/// The normalised host: lowercase name, dotted-quad IPv4 or `[IPv6]`.
fn check_host(host: &str) -> Result<String, String> {
    const BAD: &str = "The address has no valid host name.";
    if let Some(inner) = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')) {
        return match inner.parse::<Ipv6Addr>() {
            Ok(ip) if !ip.is_unspecified() => Ok(format!("[{ip}]")),
            _ => Err(BAD.into()),
        };
    }
    if host.is_empty() || host.len() > 253 {
        return Err(BAD.into());
    }
    if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return check_ipv4(host).ok_or_else(|| BAD.into());
    }
    let host = host.to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let label_ok = |l: &&str| {
        (1..=63).contains(&l.len())
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    // A last label of digits only would be read as a number (`1.2.3.4`, `0x7f.1`), not a name.
    let numeric_tld = labels
        .last()
        .is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit()) || l.starts_with("0x"));
    if labels.iter().all(label_ok) && !numeric_tld {
        Ok(host)
    } else {
        Err(BAD.into())
    }
}

/// Four plain decimal parts (no leading zero: some parsers read it as octal), not `0.0.0.0`.
fn check_ipv4(host: &str) -> Option<String> {
    let parts: Vec<&str> = host.split('.').collect();
    let plain = |p: &&str| (1..=3).contains(&p.len()) && (*p == "0" || !p.starts_with('0'));
    if parts.len() != 4 || !parts.iter().all(plain) {
        return None;
    }
    let ip: Ipv4Addr = host.parse().ok()?;
    (!ip.is_unspecified()).then(|| ip.to_string())
}

/// A checked access key: 32 to 128 lowercase hex characters. `Debug` hides it and there is no
/// `Display`; [`AccessKey::expose`] is for the keychain and the launch answer only.
#[derive(Clone, PartialEq, Eq)]
pub struct AccessKey(String);

impl AccessKey {
    /// Checks `text` as an access key (as `openssl rand -hex 32` makes). The refusal never
    /// holds the text.
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.trim();
        let hex = text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if (32..=128).contains(&text.len()) && hex {
            Ok(Self(text.to_owned()))
        } else {
            Err(
                "The access key must be 32 to 128 lowercase hexadecimal characters (0-9, a-f)."
                    .into(),
            )
        }
    }

    /// The key text.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for AccessKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AccessKey([hidden])")
    }
}
