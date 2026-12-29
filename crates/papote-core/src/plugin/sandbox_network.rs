//! A grant's `permissions.network` read as entries (wiki: Plugin sandbox › `wasi:http`, The
//! proxy and its credential): what a runner checks, and what the proxy credential of its
//! programs, or of a native plugin, is scoped to.

use super::{ANY_PORT, GrantError, NetworkEntry, NetworkScheme};
use crate::permission_items::{Item, network_exceptions};
use crate::plugin::added::PluginGrant;
use crate::plugin::host_pattern::wildcard_domain;
use crate::plugin::permissions::{check_core_network, check_network};

/// The `permissions.network` entries of `grant`, read, each once. A `*.` entry carries the
/// Blocked items that win over it ([`NetworkEntry::except`]): the runner and the proxy read the
/// entries only, never the lists, and must refuse what the person blocked inside the wildcard.
pub fn network_entries(grant: &PluginGrant) -> Result<Vec<NetworkEntry>, GrantError> {
    let mut network: Vec<NetworkEntry> = Vec::new();
    for text in &grant.permissions.network {
        // A plugin's entry never has the every-port form of the core's grant.
        check_network(text).map_err(GrantError::Network)?;
        let entry = guarded_entry(text, grant.blocked_items())?;
        if !network.contains(&entry) {
            network.push(entry);
        }
    }
    Ok(network)
}

/// Reads one entry as [`network_entry`] does; a `*.` entry carries the `blocked` items that
/// win over it ([`NetworkEntry::except`]). The core's command grant goes through here too, with
/// its own Blocked list: the proxy reads only the entries, so a host blocked under a wildcard
/// it grants would otherwise be reached.
pub fn guarded_entry(text: &str, blocked: &[Item]) -> Result<NetworkEntry, GrantError> {
    let mut entry = network_entry(text)?;
    if wildcard_domain(&entry.host).is_some() {
        entry.except = Item::parse(&format!("network:{text}"))
            .ok()
            .and_then(|granted| network_exceptions(&granted, blocked))
            .ok_or_else(|| GrantError::Network(text.to_owned()))?;
    }
    Ok(entry)
}

/// Reads one entry of the core's own command grant: a `permissions.network` entry, or
/// `scheme://localhost:*` / `scheme://127.0.0.1:*`, read with port [`ANY_PORT`].
pub fn network_entry(text: &str) -> Result<NetworkEntry, GrantError> {
    check_core_network(text).map_err(GrantError::Network)?;
    let (scheme, rest, default_port) = if let Some(rest) = text.strip_prefix("https://") {
        (NetworkScheme::Https, rest, Some(443))
    } else if let Some(rest) = text.strip_prefix("http://") {
        (NetworkScheme::Http, rest, Some(80))
    } else if let Some(rest) = text.strip_prefix("tcp://") {
        (NetworkScheme::Tcp, rest, None)
    } else {
        return Err(GrantError::Network(text.to_owned()));
    };
    let Some(split) = crate::plugin::loopback::split_host_port(rest) else {
        return Err(GrantError::Network(text.to_owned()));
    };
    let (host, port) = match split {
        (host, Some("*")) => (host, Some(ANY_PORT)),
        (host, Some(port)) => (host, port.parse::<u16>().ok()),
        (host, None) => (host, default_port),
    };
    let port = port.ok_or_else(|| GrantError::Network(text.to_owned()))?;
    Ok(NetworkEntry {
        scheme,
        host: host.to_owned(),
        port,
        except: Vec::new(),
    })
}
