//! The entries of the Browser plugin's `allowedHosts` setting, as the origin rules read them
//! ([`super`]): a host the person typed, a host **Always allow** added from a card, or `file:`.
//!
//! A host typed by hand may be private: the setting promises it opens. A host a card added was
//! public when the person allowed it, and stays judged by its addresses, so a name that later
//! leads to the person's network is refused. Entries saved before cards marked theirs have no
//! known origin and count as typed, so no saved setting changes meaning.

use super::{FILE_ENTRY, host_name};
use url::Url;

/// One entry of `allowedHosts`, as the rules read it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostEntry {
    /// A host the person typed (or whose origin is unknown: every entry saved before cards
    /// marked theirs), lower-case, an IPv6 address in brackets, no port. It may be private.
    Host(String),
    /// A host **Always allow** added from a card ([`CARD_MARK`]), as [`HostEntry::Host`] writes
    /// it. The card allowed a public host: it opens without asking, but is still refused when it
    /// is private or resolves to a private address, as a host allowed once is.
    Carded(String),
    /// `file:`: `file:` addresses are allowed.
    Files,
}

impl HostEntry {
    /// The host the entry names; `None` for [`HostEntry::Files`].
    pub fn host(&self) -> Option<&str> {
        match self {
            Self::Host(host) | Self::Carded(host) => Some(host),
            Self::Files => None,
        }
    }
}

/// What **Always allow** writes after the host it adds to `allowedHosts`, so the person sees
/// which rows a card added and the rules keep judging those by their addresses. Removing it
/// by hand makes the row the person's own. An older Papote reads a marked row as no host (it
/// holds a space) and asks for the host again: never more open than it was.
pub const CARD_MARK: &str = "(from a card)";

/// The `allowedHosts` entry **Always allow** writes for `host`: the host and [`CARD_MARK`].
pub fn carded_entry(host: &str) -> String {
    format!("{host} {CARD_MARK}")
}

/// Reads one `allowedHosts` entry: a host name or address, with or without a port (ports are
/// not part of the match), or [`FILE_ENTRY`]; a host followed by [`CARD_MARK`] (any case) is
/// [`HostEntry::Carded`]. An entry with a scheme, a path, a user or a `*` is not a host:
/// `None`, and the rules leave it out.
pub fn host_entry(entry: &str) -> Option<HostEntry> {
    let entry = entry.trim();
    let cut = entry.len().checked_sub(CARD_MARK.len());
    if let Some(cut) = cut
        && entry.is_char_boundary(cut)
        && entry[cut..].eq_ignore_ascii_case(CARD_MARK)
    {
        return match typed_entry(&entry[..cut])? {
            HostEntry::Host(host) => Some(HostEntry::Carded(host)),
            HostEntry::Carded(_) | HostEntry::Files => None,
        };
    }
    typed_entry(entry)
}

/// [`host_entry`] of an entry without [`CARD_MARK`].
fn typed_entry(entry: &str) -> Option<HostEntry> {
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
