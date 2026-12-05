//! The origin rules of an agent's page (wiki: Browser plugin, decision 3; build piece 4). Pure:
//! the host and the engine read them, the `papote-browser` crate applies them to the page's own
//! requests.
//!
//! - **Local** (`localhost`, `127.0.0.1`, `[::1]`) and the hosts of the plugin's `allowedHosts`
//!   setting, plus the hosts the person allowed once for the conversation, are opened without
//!   asking.
//! - **A private address** (a private, link-local, shared or reserved IP range, any other
//!   loopback address, a name of one label or under a local suffix such as `.internal`) and a
//!   `file:` address are refused unless `allowedHosts` names them (`file:` for files).
//! - **Any other host** is asked: Papote holds the agent's call on the gate's card (Allow once,
//!   Always allow, Decline).
//! - **The page's own requests** (sub-resources, redirects, navigations it starts itself) reach
//!   **any public host** (decided 2026-11-27): an agent's page exists only once its `open` was
//!   approved (local, listed, or allowed by the person), and a page needs its CDN, fonts and
//!   APIs. A private address, a local name and `file:` stay refused unless `allowedHosts` names
//!   them.
//! - Only `http` and `https` are opened, and `about:blank`; any other scheme is refused.
//!
//! The person's own pages are not limited ([`PageAccess::Unrestricted`]).
//!
//! Hosts compare whole and lower-cased, ports ignored: an entry
//! `example.com` does not allow `docs.example.com`. URLs are parsed with the WHATWG rules the
//! browser uses (`url`), so `http://0x7f.1/` is `127.0.0.1` here as it is there.

use std::collections::BTreeSet;
use std::net::{Ipv4Addr, Ipv6Addr};
use url::{Host, Url};

/// The names an agent's page opens without asking, whatever the setting.
pub const LOCAL_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];

/// The `allowedHosts` entry that lets an agent's page open `file:` addresses.
pub const FILE_ENTRY: &str = "file:";

/// The setting of the Browser plugin naming the other hosts agents may open.
pub const ALLOWED_HOSTS: &str = "allowedHosts";

/// Name suffixes of private networks: refused unless named, like a private IP range. `.local`
/// is mDNS, `.home.arpa` RFC 8375; the others are in wide use on home and company networks.
const PRIVATE_SUFFIXES: [&str; 9] = [
    ".local",
    ".localhost",
    ".internal",
    ".intranet",
    ".lan",
    ".home",
    ".home.arpa",
    ".corp",
    ".private",
];

/// What the rules say of an address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// Opened without asking.
    Allowed,
    /// Refused; why, in words for the agent.
    Refused(String),
    /// The person is asked first, for this host (lower-case, as the URL's host).
    Ask(String),
}

/// What an owner's page may reach: everything for the person, the rules for an agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageAccess {
    /// The person's page: not limited (the person is browsing).
    Unrestricted,
    /// An agent's page: limited by these rules.
    Limited(OriginRules),
}

impl PageAccess {
    /// Whether a request of the page to `url` may go: always for the person; by
    /// [`OriginRules::check_request`] for an agent.
    pub fn check_request(&self, url: &str) -> Result<(), String> {
        match self {
            Self::Unrestricted => Ok(()),
            Self::Limited(rules) => rules.check_request(url),
        }
    }

    /// Whether what the page shows is marked untrusted when read: an agent's page only.
    pub fn marks_content(&self) -> bool {
        matches!(self, Self::Limited(_))
    }
}

/// The hosts an agent's page may reach in one workspace and conversation: local, the setting's,
/// and those lent by an **Allow once**.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OriginRules {
    hosts: BTreeSet<String>,
    files: bool,
}

impl OriginRules {
    /// The rules of a workspace whose `allowedHosts` holds `allowed` (entries that are not a
    /// host are left out: [`host_entry`]).
    pub fn new<'a>(allowed: impl IntoIterator<Item = &'a str>) -> Self {
        let mut rules = Self::default();
        for entry in allowed {
            match host_entry(entry) {
                Some(HostEntry::Files) => rules.files = true,
                Some(HostEntry::Host(host)) => {
                    rules.hosts.insert(host);
                }
                None => {}
            }
        }
        rules
    }

    /// The rules read from the plugin's settings values (`settings.get`'s object): its
    /// `allowedHosts`, a list of strings or one comma-separated string.
    pub fn from_settings(values: &serde_json::Value) -> Self {
        let entries = allowed_entries(values.get(ALLOWED_HOSTS));
        Self::new(entries.iter().map(String::as_str))
    }

    /// Adds `host`, allowed once for the conversation.
    pub fn lend(&mut self, host: &str) {
        if let Some(HostEntry::Host(host)) = host_entry(host) {
            self.hosts.insert(host);
        }
    }

    /// What an agent's `open` of `url` gets.
    pub fn check_open(&self, url: &str) -> Verdict {
        let Ok(parsed) = Url::parse(url) else {
            return Verdict::Refused(format!("{url:?} is not an address the browser can open"));
        };
        match parsed.scheme() {
            "http" | "https" => {}
            "about" if parsed.path() == "blank" => return Verdict::Allowed,
            "file" if self.files => return Verdict::Allowed,
            "file" => {
                return Verdict::Refused(format!(
                    "file: addresses are refused: an agent's page opens a file only when the \
                     Browser plugin's setting {ALLOWED_HOSTS} lists \"{FILE_ENTRY}\". Serve it \
                     (a dev server, the Runner) and open its http address instead"
                ));
            }
            other => {
                return Verdict::Refused(format!(
                    "{other}: addresses are refused: an agent's page opens http and https \
                     addresses only"
                ));
            }
        }
        let Some(host) = parsed.host() else {
            return Verdict::Refused(format!("{url:?} names no host"));
        };
        let name = host_name(&host);
        if LOCAL_HOSTS.contains(&name.as_str()) || self.hosts.contains(&name) {
            return Verdict::Allowed;
        }
        if is_private(&host) {
            return Verdict::Refused(format!(
                "{name} is a private network address: an agent's page opens one only when the \
                 Browser plugin's setting {ALLOWED_HOSTS} (Other hosts agents may open) lists it"
            ));
        }
        Verdict::Ask(name)
    }

    /// Whether a request the page makes by itself (a sub-resource, a redirect, a navigation of
    /// its own) to `url` may go. As [`OriginRules::check_open`], save that a public host it
    /// would ask for goes: an agent's page exists only once its `open` was approved, and an
    /// approved page may load from any public host. Private addresses, local names and `file:`
    /// stay refused unless listed. Addresses that never reach the network (`data:`, `blob:`,
    /// `about:`) are not requests and always go.
    pub fn check_request(&self, url: &str) -> Result<(), String> {
        if let Ok(parsed) = Url::parse(url) {
            if matches!(parsed.scheme(), "data" | "blob" | "about") {
                return Ok(());
            }
        }
        match self.check_open(url) {
            Verdict::Allowed | Verdict::Ask(_) => Ok(()),
            Verdict::Refused(why) => Err(why),
        }
    }
}

/// One entry of `allowedHosts`, as the rules read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEntry {
    /// A host, lower-case, an IPv6 address in brackets, no port.
    Host(String),
    /// `file:`: `file:` addresses are allowed.
    Files,
}

/// Reads one `allowedHosts` entry: a host name or address, with or without a port (ports are
/// not part of the match), or [`FILE_ENTRY`]. An entry with a scheme, a path, a user or a `*`
/// is not a host: `None`, and the rules leave it out.
pub fn host_entry(entry: &str) -> Option<HostEntry> {
    let entry = entry.trim();
    if entry.eq_ignore_ascii_case(FILE_ENTRY) || entry.eq_ignore_ascii_case("file://") {
        return Some(HostEntry::Files);
    }
    let bad = |c: char| matches!(c, '/' | '*' | '@' | '?' | '#' | '\\') || c.is_whitespace();
    if entry.is_empty() || entry.chars().any(bad) {
        return None;
    }
    // A bare IPv6 address has several colons and no brackets.
    let written = if entry.matches(':').count() > 1 && !entry.starts_with('[') {
        format!("[{entry}]")
    } else {
        entry.to_owned()
    };
    let parsed = Url::parse(&format!("http://{written}/")).ok()?;
    let host = parsed.host()?;
    Some(HostEntry::Host(host_name(&host)))
}

/// The entries of an `allowedHosts` value: a list of strings, or one comma-separated string.
pub fn allowed_entries(value: Option<&serde_json::Value>) -> Vec<String> {
    match value {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(serde_json::Value::as_str)
            .map(str::to_owned)
            .collect(),
        Some(serde_json::Value::String(text)) => text
            .split(',')
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// A host as the rules compare it: a domain as the URL writes it (lower-case, punycode), an
/// IPv4 address dotted, an IPv6 address in brackets.
fn host_name(host: &Host<&str>) -> String {
    match host {
        Host::Domain(d) => d.trim_end_matches('.').to_ascii_lowercase(),
        Host::Ipv4(ip) => ip.to_string(),
        Host::Ipv6(ip) => format!("[{ip}]"),
    }
}

/// Whether `host` is of a private network: by its address for an IP, by its form for a name.
fn is_private(host: &Host<&str>) -> bool {
    match host {
        Host::Ipv4(ip) => !is_global_v4(*ip),
        Host::Ipv6(ip) => !is_global_v6(*ip),
        Host::Domain(d) => {
            let name = d.trim_end_matches('.').to_ascii_lowercase();
            !name.contains('.') || PRIVATE_SUFFIXES.iter().any(|s| name.ends_with(s))
        }
    }
}

/// Whether `ip` is reachable on the internet: not private, loopback, link-local, shared
/// (100.64/10), benchmarking, documentation, reserved, multicast, broadcast or `0.0.0.0/8`.
fn is_global_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || a == 0
        || (a == 100 && (64..128).contains(&b))
        || (a == 192 && b == 0 && c == 0)
        || (a == 198 && (b == 18 || b == 19))
        || a >= 240)
}

/// Whether `ip` is reachable on the internet: not loopback, unspecified, unique local
/// (fc00::/7), link-local (fe80::/10), site-local (fec0::/10), multicast or documentation
/// (2001:db8::/32); an IPv4-mapped or -compatible address is judged as its IPv4 address.
fn is_global_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return is_global_v4(v4);
    }
    let s = ip.segments();
    if s[..6] == [0, 0, 0, 0, 0, 0] && !ip.is_loopback() && !ip.is_unspecified() {
        // ::a.b.c.d, the deprecated IPv4-compatible form.
        let [a, b] = s[6].to_be_bytes();
        let [c, d] = s[7].to_be_bytes();
        return is_global_v4(Ipv4Addr::new(a, b, c, d));
    }
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00
        || (s[0] & 0xffc0) == 0xfe80
        || (s[0] & 0xffc0) == 0xfec0
        || (s[0] == 0x2001 && s[1] == 0x0db8))
}

#[cfg(test)]
#[path = "origin_tests.rs"]
mod tests;
