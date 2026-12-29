//! Loopback hosts of the core's command tool (wiki: Core tools and cards › The command tool):
//! a program run by `papote.run_trimmed` starts test servers on random local ports, so its
//! refusals to the local machine fold, per scheme and host, into one `scheme://host:*` item
//! (every port), whatever the ports were. Any other host stays one item per origin.
//!
//! Pure: [`fold`] is what the engine raises its cards from, [`any_port`] what **Always allow**
//! writes into the level and **Allow once** lends.

use super::permissions::is_loopback_name;

/// `host[:port]` split, an IPv6 host keeping its brackets (`[::1]:80`, `[::1]`). `None` for an
/// unclosed bracket or text after `]` that is not `:port` (`[::1]junk`): callers fail closed.
pub(crate) fn split_host_port(rest: &str) -> Option<(&str, Option<&str>)> {
    if rest.starts_with('[') {
        let end = rest.find(']')?;
        let after = &rest[end + 1..];
        let port = if after.is_empty() {
            None
        } else {
            Some(after.strip_prefix(':').filter(|p| !p.is_empty())?)
        };
        return Some((&rest[..=end], port));
    }
    Some(match rest.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (rest, None),
    })
}

/// Whether `grant` is `https://[::1][:port]`, `http://[::1][:port]` or `tcp://[::1]:port`: the
/// IPv6 loopback, which only the core's grant may name (a plugin's manifest has no IPv6 host).
pub(crate) fn is_loopback_v6(grant: &str) -> bool {
    let Some((scheme, rest)) = grant.split_once("://") else {
        return false;
    };
    let Some((host, port)) = split_host_port(rest) else {
        return false;
    };
    let port_ok = match port {
        Some(p) => p.parse::<u16>().is_ok_and(|n| n > 0),
        None => scheme != "tcp",
    };
    matches!(scheme, "https" | "http" | "tcp") && host == "[::1]" && port_ok
}

/// `scheme://host:*` for `scheme://host[:port]` whose host is the local machine (`localhost`,
/// `127.0.0.1`, `[::1]`): the ports a program's own test servers take change at every run, so
/// the core's **Always allow** (an allow row in the level), **Allow once** and the card cover
/// them all. `None` for any other host.
pub fn any_port(target: &str) -> Option<String> {
    let (scheme, rest) = target.split_once("://")?;
    let (host, _) = split_host_port(rest)?;
    is_loopback_name(host).then(|| format!("{scheme}://{host}:*"))
}

/// `entries` (`https://host[:port]`, as the proxy writes a refused host) with each loopback one
/// replaced by its [`any_port`] form, each item once, in the order first met.
pub fn fold<'a>(entries: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for entry in entries {
        let item = any_port(entry).unwrap_or_else(|| entry.clone());
        if !out.contains(&item) {
            out.push(item);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folded(entries: &[&str]) -> Vec<String> {
        let owned: Vec<String> = entries.iter().map(|e| (*e).to_owned()).collect();
        fold(&owned)
    }

    #[test]
    fn every_port_of_a_loopback_host_is_one_item_per_scheme_and_host() {
        let got = folded(&[
            "http://127.0.0.1:5123",
            "http://127.0.0.1:5124",
            "https://127.0.0.1:5125",
            "http://localhost:80",
            "http://[::1]:7000",
            "http://[::1]:7001",
            "http://localhost",
        ]);
        assert_eq!(
            got,
            [
                "http://127.0.0.1:*",
                "https://127.0.0.1:*",
                "http://localhost:*",
                "http://[::1]:*",
            ]
        );
    }

    #[test]
    fn other_hosts_stay_one_item_per_origin() {
        let got = folded(&[
            "https://crates.io",
            "https://crates.io",
            "http://example.org:8080",
            "http://example.org:8081",
            "tcp://10.0.0.5:5432",
            "https://127.0.0.2:9",
        ]);
        assert_eq!(
            got,
            [
                "https://crates.io",
                "http://example.org:8080",
                "http://example.org:8081",
                "tcp://10.0.0.5:5432",
                "https://127.0.0.2:9",
            ]
        );
    }

    #[test]
    fn the_core_refusal_adds_the_port_glob_and_a_plugins_never_does() {
        use crate::plugin::names::GrantOwner;
        use crate::plugin::refused::{Addition, Refusal, RefusedResource};
        let refusal = |plugin: GrantOwner, target: &str| Refusal {
            plugin,
            resource: RefusedResource::Network,
            target: target.to_owned(),
            access: None,
        };
        for (target, want) in [
            ("http://127.0.0.1:5123", "http://127.0.0.1:*"),
            ("http://127.0.0.1:*", "http://127.0.0.1:*"),
            ("https://[::1]:7000", "https://[::1]:*"),
            ("http://localhost:80", "http://localhost:*"),
            ("https://crates.io", "https://crates.io"),
        ] {
            let got = refusal(GrantOwner::core(), target).addition();
            assert_eq!(got, Ok(Addition::Network(want.to_owned())), "{target}");
        }
        let item = refusal(GrantOwner::core(), "http://[::1]:*").item();
        assert!(item.is_some(), "Never writes `network:http://[::1]:*`");
        let plugin = GrantOwner::parse("docker").unwrap();
        assert!(
            refusal(plugin.clone(), "http://127.0.0.1:*")
                .addition()
                .is_err()
        );
        let one = refusal(plugin, "http://127.0.0.1:5123").addition();
        assert_eq!(one, Ok(Addition::Network("http://127.0.0.1:5123".into())));
    }

    #[test]
    fn a_folded_item_folds_to_itself_and_a_host_is_read_with_or_without_a_port() {
        assert_eq!(
            any_port("http://127.0.0.1:*").as_deref(),
            Some("http://127.0.0.1:*")
        );
        assert_eq!(any_port("tcp://[::1]").as_deref(), Some("tcp://[::1]:*"));
        assert_eq!(any_port("not an origin"), None);
        assert_eq!(split_host_port("[::1]:80"), Some(("[::1]", Some("80"))));
        assert_eq!(split_host_port("[::1]"), Some(("[::1]", None)));
        assert_eq!(split_host_port("x.org:9"), Some(("x.org", Some("9"))));
        assert_eq!(split_host_port("x.org"), Some(("x.org", None)));
    }

    #[test]
    fn text_after_a_closing_bracket_that_is_not_a_port_is_rejected() {
        for bad in ["[::1]junk", "[::1]:", "[::1", "[::1]x:80"] {
            assert_eq!(split_host_port(bad), None, "{bad}");
        }
        assert_eq!(any_port("https://[::1]junk"), None);
        assert!(!is_loopback_v6("https://[::1]junk"));
        assert!(crate::plugin::sandbox::network_entry("https://[::1]junk").is_err());
    }

    #[test]
    fn only_the_bracketed_ipv6_loopback_is_a_name() {
        use crate::plugin::permissions::check_core_network;
        assert!(check_core_network("http://[::1]:*").is_ok());
        assert!(check_core_network("http://::1:*").is_err());
        assert!(crate::plugin::sandbox::network_entry("http://[::1]:*").is_ok());
    }
}
