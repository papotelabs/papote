//! The origin rules of an agent's page (wiki: Browser plugin › Where a page may go). Pure: the
//! host and the engine read them, the `papote-browser` crate applies them to the page's own
//! requests.
//!
//! - **Local** (`localhost`, `127.0.0.1`, `[::1]`) and the hosts of the plugin's `allowedHosts`
//!   setting, plus the hosts the person allowed once for the conversation, are opened without
//!   asking. A host **Always allow** added to the setting is marked so ([`CARD_MARK`]): like a
//!   host allowed once, it is still refused when it is private or resolves to a private
//!   address; only a host the person typed may lead to their network.
//! - **A private address** (a private, link-local, shared or reserved IP range, any other
//!   loopback address, an IPv6 form carrying one of those, a name of one label or under a local
//!   suffix such as `.internal`) and a `file:` address are refused unless `allowedHosts` names
//!   them (`file:` for files).
//! - **Any other host** is asked: Papote holds the agent's call on the gate's card (Allow once,
//!   Always allow, Decline).
//! - **The page's own requests** (sub-resources, redirects, navigations it starts itself) reach
//!   **any public host** (decided 2026-11-27): an agent's page exists only once its `open` was
//!   approved (local, listed, or allowed by the person), and a page needs its CDN, fonts and
//!   APIs. A private address, a local name and `file:` stay refused unless `allowedHosts` names
//!   them.
//! - Only `http` and `https` are opened, and `about:blank`; any other scheme is refused.
//!
//! **A name is judged by its form** in [`OriginRules::check_open`] and
//! [`OriginRules::check_request`]. A public name can still lead to the person's network
//! (`10.0.0.1.nip.io`, or a name an attacker points at `169.254.169.254`), so a caller that can
//! resolve names (the browser's guard) asks [`OriginRules::name_to_resolve`], resolves that
//! name, and judges what it got with [`OriginRules::check_open_resolved`] or
//! [`OriginRules::check_request_resolved`]: an address of the machine or of the local network
//! ([`is_local_address`]) is refused unless `allowedHosts` lists the name or that address.
//! Resolving is optional: given no address, those checks are the checks of the form alone.
//!
//! The person's own pages are not limited ([`PageAccess::Unrestricted`]).
//!
//! Hosts compare whole and lower-cased, ports ignored: an entry
//! `example.com` does not allow `docs.example.com`. URLs are parsed with the WHATWG rules the
//! browser uses (`url`), so `http://0x7f.1/` is `127.0.0.1` here as it is there.

#[path = "origin_entry.rs"]
mod entry;
pub use entry::{CARD_MARK, HostEntry, allowed_entries, carded_entry, host_entry};

use crate::plugin::network::is_internal;
use std::collections::BTreeSet;
use std::net::IpAddr;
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
    /// An agent acting on a person's tab that was shared with it: the tab is the person's, so
    /// its own requests are not limited, but what the agent reads from it is marked untrusted.
    Lent {
        /// Whether the navigations the agent's actions cause carry the transparency header (the
        /// setting `tellSites`).
        tell_sites: bool,
        /// The site the share covers ([`super::site_of`] of the tab's address, as the host
        /// checked it for this call). What the tab logged is answered for this site only: the
        /// lines and failed requests of the sites the tab showed before are not the agent's.
        site: String,
    },
}

impl PageAccess {
    /// A tab lent to an agent for `site` (the share's, as the host checked it); `tell_sites` is
    /// the setting `tellSites` as the host read it.
    pub fn lent(site: impl Into<String>, tell_sites: bool) -> Self {
        Self::Lent {
            tell_sites,
            site: site.into(),
        }
    }

    /// The site a lent tab is shared for; `None` for the person's page and an agent's own,
    /// which see everything their page logged.
    pub fn shared_site(&self) -> Option<&str> {
        match self {
            Self::Lent { site, .. } => Some(site),
            Self::Unrestricted | Self::Limited(_) => None,
        }
    }

    /// Whether an agent's page loads of this page may carry the transparency header: never for
    /// the person's page, the rules' say for an agent's page, the setting's for a lent tab (and
    /// then only for the navigations the agent's own actions cause: the engine decides which).
    pub fn tells_sites(&self) -> bool {
        match self {
            Self::Unrestricted => false,
            Self::Limited(rules) => rules.tells_sites(),
            Self::Lent { tell_sites, .. } => *tell_sites,
        }
    }

    /// Whether a request of the page to `url` may go: always for the person; by
    /// [`OriginRules::check_request`] for an agent.
    pub fn check_request(&self, url: &str) -> Result<(), String> {
        self.check_request_resolved(url, &[])
    }

    /// The name to resolve before [`PageAccess::check_request_resolved`]: none for the person's
    /// page, else [`OriginRules::name_to_resolve`].
    pub fn name_to_resolve(&self, url: &str) -> Option<String> {
        match self {
            Self::Unrestricted | Self::Lent { .. } => None,
            Self::Limited(rules) => rules.name_to_resolve(url),
        }
    }

    /// As [`PageAccess::check_request`], with the addresses `url`'s host resolved to:
    /// [`OriginRules::check_request_resolved`] for an agent.
    pub fn check_request_resolved(&self, url: &str, resolved: &[IpAddr]) -> Result<(), String> {
        match self {
            Self::Unrestricted | Self::Lent { .. } => Ok(()),
            Self::Limited(rules) => rules.check_request_resolved(url, resolved),
        }
    }

    /// Whether what the page shows is marked untrusted when read: an agent's page, or a tab
    /// lent to an agent.
    pub fn marks_content(&self) -> bool {
        matches!(self, Self::Limited(_) | Self::Lent { .. })
    }
}

/// The hosts an agent's page may reach in one workspace and conversation: local, the setting's,
/// and those lent by an **Allow once**.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OriginRules {
    /// The hosts `allowedHosts` lists: the person named them, so they may be private.
    listed: BTreeSet<String>,
    /// The hosts a card allowed: once for the conversation, or always (`allowedHosts` entries
    /// marked [`CARD_MARK`]). Allowed by the look of their name, so one that is private or
    /// resolves to a local address is still refused.
    lent: BTreeSet<String>,
    files: bool,
    /// Whether the agent's page tells sites it is an agent's (the setting `tellSites`). Off by
    /// default here: only the host, reading the setting, turns it on, so a page made for
    /// anything else (the Dashboard's URL check) never tells.
    tell_sites: bool,
}

impl OriginRules {
    /// These rules, with the agent's page telling sites it is an agent's when `on`.
    #[must_use]
    pub fn with_tell_sites(mut self, on: bool) -> Self {
        self.tell_sites = on;
        self
    }

    /// Whether the agent's page tells sites it is an agent's ([`OriginRules::with_tell_sites`]).
    pub fn tells_sites(&self) -> bool {
        self.tell_sites
    }

    /// The rules of a workspace whose `allowedHosts` holds `allowed` (entries that are not a
    /// host are left out: [`host_entry`]).
    pub fn new<'a>(allowed: impl IntoIterator<Item = &'a str>) -> Self {
        let mut rules = Self::default();
        for entry in allowed {
            match host_entry(entry) {
                Some(HostEntry::Files) => rules.files = true,
                Some(HostEntry::Host(host)) => {
                    rules.listed.insert(host);
                }
                Some(HostEntry::Carded(host)) => {
                    rules.lent.insert(host);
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
        if let Some(host) = host_entry(host).as_ref().and_then(HostEntry::host) {
            self.lent.insert(host.to_owned());
        }
    }

    /// What an agent's `open` of `url` gets, judged by the URL's text.
    pub fn check_open(&self, url: &str) -> Verdict {
        self.check_open_resolved(url, &[])
    }

    /// As [`OriginRules::check_open`], then by `resolved`, the addresses the host of `url`
    /// resolved to (empty: not resolved, the text alone decides). A name the text allows or
    /// would ask about is refused when one of its addresses is local ([`is_local_address`]),
    /// unless `allowedHosts` lists the name or that address. A caller that resolved the name
    /// and got no address refuses the URL itself: nothing would be reached.
    pub fn check_open_resolved(&self, url: &str, resolved: &[IpAddr]) -> Verdict {
        let Ok(parsed) = Url::parse(url) else {
            return Verdict::Refused(format!("{url:?} is not an address the browser can open"));
        };
        let verdict = self.check_text(url, &parsed);
        if matches!(verdict, Verdict::Refused(_)) {
            return verdict;
        }
        match self.local_resolution(&parsed, resolved) {
            Some(why) => Verdict::Refused(why),
            None => verdict,
        }
    }

    /// Whether a request the page makes by itself (a sub-resource, a redirect, a navigation of
    /// its own) to `url` may go, judged by the URL's text. As [`OriginRules::check_open`], save
    /// that a public host it would ask for goes: an agent's page exists only once its `open`
    /// was approved, and an approved page may load from any public host. Private addresses,
    /// local names and `file:` stay refused unless listed. Addresses that never reach the
    /// network (`data:`, `blob:`, `about:`) are not requests and always go.
    pub fn check_request(&self, url: &str) -> Result<(), String> {
        self.check_request_resolved(url, &[])
    }

    /// As [`OriginRules::check_request`], then by `resolved`, the addresses the host of `url`
    /// resolved to, as [`OriginRules::check_open_resolved`] judges them.
    pub fn check_request_resolved(&self, url: &str, resolved: &[IpAddr]) -> Result<(), String> {
        if let Ok(parsed) = Url::parse(url)
            && matches!(parsed.scheme(), "data" | "blob" | "about")
        {
            return Ok(());
        }
        match self.check_open_resolved(url, resolved) {
            Verdict::Allowed | Verdict::Ask(_) => Ok(()),
            Verdict::Refused(why) => Err(why),
        }
    }

    /// The name a caller that can resolve names resolves before the `_resolved` checks: the
    /// host of an `http` or `https` `url` when it is a name the text lets through (allowed,
    /// lent, or asked about), lower-case. `None` for an address written as an IP, a local
    /// host, a host `allowedHosts` lists (the person named it), and a URL the text refuses.
    pub fn name_to_resolve(&self, url: &str) -> Option<String> {
        let parsed = Url::parse(url).ok()?;
        let name = self.unnamed_domain(&parsed)?;
        let refused = matches!(self.check_text(url, &parsed), Verdict::Refused(_));
        (!refused).then_some(name)
    }

    /// The host of an `http` or `https` `parsed` when it is a name that is neither local nor
    /// listed: one whose addresses the rules judge.
    fn unnamed_domain(&self, parsed: &Url) -> Option<String> {
        if !matches!(parsed.scheme(), "http" | "https") {
            return None;
        }
        let host = parsed.host()?;
        let Host::Domain(_) = host else {
            return None;
        };
        let name = host_name(&host);
        let named = LOCAL_HOSTS.contains(&name.as_str()) || self.listed.contains(&name);
        (!named).then_some(name)
    }

    /// The verdict of `url`'s text.
    fn check_text(&self, url: &str, parsed: &Url) -> Verdict {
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
        if LOCAL_HOSTS.contains(&name.as_str()) || self.listed.contains(&name) {
            return Verdict::Allowed;
        }
        // Before the hosts a card allowed: a card allows a public host only.
        if is_private(&host) {
            return Verdict::Refused(format!(
                "{name} is a private network address: an agent's page opens one only when the \
                 Browser plugin's setting {ALLOWED_HOSTS} (Other hosts agents may open) lists it"
            ));
        }
        if self.lent.contains(&name) {
            return Verdict::Allowed;
        }
        Verdict::Ask(name)
    }

    /// Why `parsed`, which the text does not refuse and whose name resolved to `resolved`, is
    /// refused for an address of the machine or the local network; `None` when it is not, or
    /// there is no name to judge.
    fn local_resolution(&self, parsed: &Url, resolved: &[IpAddr]) -> Option<String> {
        let name = self.unnamed_domain(parsed)?;
        let local = resolved
            .iter()
            .find(|ip| is_local_address(**ip) && !self.listed.contains(&address_name(**ip)))?;
        let address = address_name(*local);
        Some(format!(
            "{name} resolves to {address}, a private network address: an agent's page reaches \
             it only when the Browser plugin's setting {ALLOWED_HOSTS} (Other hosts agents may \
             open) lists {name} or {address}"
        ))
    }
}

/// Whether `ip` is of the machine or of its local network, which an agent's page reaches only
/// when `allowedHosts` names it: loopback (`127.0.0.0/8`, `::1`), private (`10/8`,
/// `172.16/12`, `192.168/16`, `fc00::/7`), link-local (`169.254/16`, a cloud's metadata
/// address `169.254.169.254`, `fe80::/10`), and the other ranges no public host uses (shared,
/// reserved, documentation, multicast…). An IPv6 address carrying an IPv4 one (mapped, NAT64,
/// IPv4-compatible, 6to4, Teredo) is judged by that IPv4 address. The plugins' network rule
/// ([`crate::plugin::network::is_internal`]), shared so the two never disagree.
pub fn is_local_address(ip: IpAddr) -> bool {
    is_internal(ip)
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

/// The host of `url` as the rules compare it ([`host_name`]: lower-case, the trailing dot of a
/// fully qualified name trimmed, an IPv6 address in brackets); `None` when it has none. The
/// engine judges the machine's own names with it too, so `localhost.` is `localhost` to both.
pub fn url_host(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    parsed.host().map(|host| host_name(&host))
}

/// An address as [`host_name`] writes it, to compare with the listed hosts.
fn address_name(ip: IpAddr) -> String {
    match ip {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => format!("[{v6}]"),
    }
}

/// Whether `host` is of a private network: by its address for an IP, by its form for a name.
fn is_private(host: &Host<&str>) -> bool {
    match host {
        Host::Ipv4(ip) => is_local_address(IpAddr::V4(*ip)),
        Host::Ipv6(ip) => is_local_address(IpAddr::V6(*ip)),
        Host::Domain(d) => {
            let name = d.trim_end_matches('.').to_ascii_lowercase();
            !name.contains('.') || PRIVATE_SUFFIXES.iter().any(|s| name.ends_with(s))
        }
    }
}

#[cfg(test)]
#[path = "origin_tests.rs"]
mod tests;
