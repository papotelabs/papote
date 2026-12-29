//! Which `host:port` a plugin may reach, from its granted `permissions.network` (wiki: Plugin
//! runtime › Network; Plugin sandbox › `wasi:http`, `wasi:sockets`, The proxy and its
//! credential). Pure: the runner and the core proxy resolve names and connect; they ask here
//! whether a target is granted and whether an address a granted name resolved to may be used.
//!
//! The table of the spec:
//!
//! | Grant | Allows |
//! |---|---|
//! | `https://host` | `host:443`: a `wasi:http` request over TLS, and through the proxy a plain request or `CONNECT host:443` |
//! | `http://host` | `host:80`: a `wasi:http` request in clear, and through the proxy likewise |
//! | `tcp://host:port` | `wasi:sockets` for plugin code, SOCKS5 through the proxy for programs |
//!
//! A port written in an `https://` or `http://` grant replaces the default one. A host written
//! `*.<domain>` covers every host one or more labels under the domain, never the domain itself
//! ([`super::host_pattern`]), save the hosts its [`NetworkEntry::except`] names.

use super::host_pattern::host_matches;
use super::permissions::is_loopback_name;
use super::sandbox::{ANY_PORT, NetworkEntry, NetworkScheme};
use crate::permission_items::host_glob_covers;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// How the plugin reaches a target: the same `host:port` is granted by different entries
/// depending on the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    /// A `wasi:http` request with this scheme: only an entry of the same scheme grants it.
    Request(NetworkScheme),
    /// Through the core proxy's HTTP side (`CONNECT` or a plain request): an `https://` or
    /// `http://` entry grants it, by `host:port`.
    HttpProxy,
    /// A plain TCP connection: `wasi:sockets`, or SOCKS5 through the proxy. Only `tcp://`.
    Socket,
}

/// The entry of `entries` that grants `host:port` reached by `reach`, if any. The host is
/// compared without letter case and without a trailing dot (`Example.org.` is
/// `example.org`); an address written as text (`127.0.0.1`) matches only a grant that names it.
/// A `*.<domain>` entry grants the hosts under the domain that none of its `except` globs name,
/// on its own scheme and port only, as an exact entry does.
pub fn granting<'a>(
    entries: &'a [NetworkEntry],
    reach: Reach,
    host: &str,
    port: u16,
) -> Option<&'a NetworkEntry> {
    let host = normalize(host);
    entries.iter().find(|e| {
        let scheme_ok = match reach {
            Reach::Request(scheme) => e.scheme == scheme,
            Reach::HttpProxy => matches!(e.scheme, NetworkScheme::Https | NetworkScheme::Http),
            Reach::Socket => e.scheme == NetworkScheme::Tcp,
        };
        let host_of_entry = normalize(&e.host);
        // Every port only for an entry of the core's grant naming the local machine.
        let port_ok = e.port == port
            || (e.port == ANY_PORT && (is_loopback_name(&host_of_entry) || host_of_entry == "::1"));
        let host_ok = host_matches(&host_of_entry, &host)
            && !e
                .except
                .iter()
                .any(|blocked| host_glob_covers(&normalize(blocked), &host));
        scheme_ok && port_ok && host_ok
    })
}

/// Whether a connection may go to `address`, which the granted name `granted` resolved to
/// (wiki: a granted name that resolves to a loopback, link-local or private address is
/// refused, unless the grant names that address or `localhost`).
///
/// - A public address is always allowed.
/// - A grant that names the address itself (`tcp://10.0.0.5:5432`) allows that address.
/// - A grant of `localhost` allows a loopback address (and only that).
/// - Anything else internal ([`is_internal`]) is refused, so a name an attacker controls
///   cannot be pointed at the person's router or a local service.
pub fn address_allowed(granted: &str, address: IpAddr) -> bool {
    let address = canonical(address);
    if !is_internal(address) {
        return true;
    }
    let granted = normalize(granted);
    if let Ok(named) = granted.parse::<IpAddr>() {
        return canonical(named) == address;
    }
    granted == "localhost" && address.is_loopback()
}

/// An address no granted name may lead to unless the grant names it: loopback, private
/// (RFC 1918, unique local `fc00::/7`, site-local `fec0::/10`), link-local, shared (`100.64.0.0/10`), unspecified,
/// broadcast, multicast, documentation, protocol-assignment (`192.0.0.0/24`), benchmarking
/// (`198.18.0.0/15`) and reserved (`240.0.0.0/4`) ranges.
pub fn is_internal(address: IpAddr) -> bool {
    match canonical(address) {
        IpAddr::V4(v4) => internal_v4(v4),
        IpAddr::V6(v6) => internal_v6(v6),
    }
}

fn internal_v4(a: Ipv4Addr) -> bool {
    let [first, second, ..] = a.octets();
    a.is_loopback()
        || a.is_private()
        || a.is_link_local()
        || a.is_unspecified()
        || a.is_broadcast()
        || a.is_multicast()
        || a.is_documentation()
        // 100.64.0.0/10, carrier-grade NAT; 0.0.0.0/8, "this network".
        || (first == 100 && (64..128).contains(&second))
        || first == 0
        // 192.0.0.0/24, protocol assignments; 198.18.0.0/15, benchmarking; 240.0.0.0/4, reserved.
        || (first == 192 && second == 0 && a.octets()[2] == 0)
        || (first == 198 && (18..20).contains(&second))
        || first >= 240
}

fn internal_v6(a: Ipv6Addr) -> bool {
    let first = a.segments()[0];
    a.is_loopback()
        || a.is_unspecified()
        || a.is_multicast()
        // fc00::/7 unique local, fe80::/10 link-local, fec0::/10 site-local (deprecated, still
        // routed inside some networks), 2001:db8::/32 documentation.
        || (first & 0xfe00) == 0xfc00
        || (first & 0xffc0) == 0xfe80
        || (first & 0xffc0) == 0xfec0
        || (first == 0x2001 && a.segments()[1] == 0x0db8)
}

/// An IPv4 address carried in IPv6 is judged as IPv4: mapped (`::ffff:127.0.0.1`), behind
/// the NAT64 well-known prefix (`64:ff9b::/96`), which a DNS64 resolver hands out for any IPv4
/// address and the network's gateway translates back, IPv4-compatible (`::7f00:1`, deprecated),
/// wrapped by 6to4 (`2002:c0a8:101::/48` holds `192.168.1.1`) or a Teredo client's
/// (`2001:0::/32`).
pub(crate) fn canonical(address: IpAddr) -> IpAddr {
    match address {
        IpAddr::V6(v6) => v6
            .to_ipv4_mapped()
            .or_else(|| nat64(v6))
            .or_else(|| compatible(v6))
            .or_else(|| six_to_four(v6))
            .or_else(|| teredo(v6))
            .map(IpAddr::V4)
            .unwrap_or(IpAddr::V6(v6)),
        v4 => v4,
    }
}

/// The IPv4 address under the NAT64 well-known prefix `64:ff9b::/96`.
fn nat64(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = v6.segments();
    let prefix = [0x0064, 0xff9b, 0, 0, 0, 0];
    (s[..6] == prefix).then(|| {
        let [.., a, b, c, d] = v6.octets();
        Ipv4Addr::new(a, b, c, d)
    })
}

/// The IPv4 address of an IPv4-compatible one, `::a.b.c.d` (`::/96`), save `::` and `::1`,
/// which are IPv6's own unspecified and loopback addresses.
fn compatible(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = v6.segments();
    let own = v6.is_unspecified() || v6.is_loopback();
    (s[..6] == [0; 6] && !own).then(|| {
        let [.., a, b, c, d] = v6.octets();
        Ipv4Addr::new(a, b, c, d)
    })
}

/// The IPv4 address a 6to4 address (`2002:WWXX:YYZZ::/48`) wraps.
fn six_to_four(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let o = v6.octets();
    (v6.segments()[0] == 0x2002).then(|| Ipv4Addr::new(o[2], o[3], o[4], o[5]))
}

/// The client's IPv4 address in a Teredo address (`2001:0::/32`): its last 32 bits, inverted
/// (RFC 4380). Teredo peers reach that address directly, so it is what the address leads to.
fn teredo(v6: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = v6.segments();
    (s[0] == 0x2001 && s[1] == 0).then(|| {
        let [.., a, b, c, d] = v6.octets();
        Ipv4Addr::new(!a, !b, !c, !d)
    })
}

/// Lowercase, without a trailing dot, without the brackets of an IPv6 literal.
fn normalize(host: &str) -> String {
    let host = host.trim_end_matches('.');
    let host = host
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(host);
    host.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(scheme: NetworkScheme, host: &str, port: u16) -> NetworkEntry {
        NetworkEntry {
            scheme,
            host: host.into(),
            port,
            except: Vec::new(),
        }
    }

    #[test]
    fn a_wildcard_grant_covers_hosts_one_label_or_more_under_its_domain_on_its_port() {
        let g = vec![
            entry(NetworkScheme::Https, "*.githubusercontent.com", 443),
            entry(NetworkScheme::Http, "*.example.org", 8080),
        ];
        let https = Reach::Request(NetworkScheme::Https);
        for host in [
            "a.githubusercontent.com",
            "x.actions.githubusercontent.com",
            "Pipelines.Actions.GitHubUserContent.com.",
        ] {
            assert!(granting(&g, https, host, 443).is_some(), "{host}");
            assert!(
                granting(&g, Reach::HttpProxy, host, 443).is_some(),
                "{host}"
            );
        }
        for host in [
            "githubusercontent.com",
            "evilgithubusercontent.com",
            "githubusercontent.com.evil.net",
            "a.githubusercontent.com.evil.net",
        ] {
            assert!(granting(&g, https, host, 443).is_none(), "{host}");
            assert!(
                granting(&g, Reach::HttpProxy, host, 443).is_none(),
                "{host}"
            );
        }
        // Scheme and port as for an exact entry.
        assert!(granting(&g, https, "a.githubusercontent.com", 8443).is_none());
        let http = Reach::Request(NetworkScheme::Http);
        assert!(granting(&g, http, "a.githubusercontent.com", 443).is_none());
        assert!(granting(&g, Reach::Socket, "a.githubusercontent.com", 443).is_none());
        assert!(granting(&g, http, "api.example.org", 8080).is_some());
        assert!(granting(&g, http, "api.example.org", 80).is_none());
        assert!(granting(&g, https, "api.example.org", 8080).is_none());
    }

    #[test]
    fn a_wildcard_grant_leaves_out_what_its_exceptions_name() {
        let mut wide = entry(NetworkScheme::Https, "*.githubusercontent.com", 443);
        wide.except = vec![
            "evil.githubusercontent.com".into(),
            "*.raw.githubusercontent.com".into(),
        ];
        let g = vec![wide];
        let https = Reach::Request(NetworkScheme::Https);
        assert!(granting(&g, https, "a.githubusercontent.com", 443).is_some());
        assert!(granting(&g, https, "evil.githubusercontent.com", 443).is_none());
        assert!(granting(&g, https, "x.raw.githubusercontent.com", 443).is_none());
        assert!(granting(&g, https, "x.evil.githubusercontent.com", 443).is_some());
    }

    fn grants() -> Vec<NetworkEntry> {
        vec![
            entry(NetworkScheme::Https, "registry.npmjs.org", 443),
            entry(NetworkScheme::Http, "example.org", 80),
            entry(NetworkScheme::Tcp, "db.example.org", 5432),
        ]
    }

    #[test]
    fn an_https_grant_covers_requests_connect_and_plain_proxy_requests_on_443() {
        let g = grants();
        let https = Reach::Request(NetworkScheme::Https);
        assert!(granting(&g, https, "registry.npmjs.org", 443).is_some());
        assert!(granting(&g, https, "Registry.NPMJS.org.", 443).is_some());
        assert!(granting(&g, Reach::HttpProxy, "registry.npmjs.org", 443).is_some());
        // Another port, another scheme, another way, a subdomain: refused.
        assert!(granting(&g, https, "registry.npmjs.org", 8443).is_none());
        let http = Reach::Request(NetworkScheme::Http);
        assert!(granting(&g, http, "registry.npmjs.org", 443).is_none());
        assert!(granting(&g, Reach::Socket, "registry.npmjs.org", 443).is_none());
        assert!(granting(&g, https, "evil.registry.npmjs.org", 443).is_none());
        assert!(granting(&g, https, "npmjs.org", 443).is_none());
    }

    #[test]
    fn an_http_grant_covers_port_80_only() {
        let g = grants();
        let http = Reach::Request(NetworkScheme::Http);
        assert!(granting(&g, http, "example.org", 80).is_some());
        assert!(granting(&g, Reach::HttpProxy, "example.org", 80).is_some());
        assert!(granting(&g, Reach::HttpProxy, "example.org", 443).is_none());
        let https = Reach::Request(NetworkScheme::Https);
        assert!(granting(&g, https, "example.org", 80).is_none());
    }

    #[test]
    fn a_tcp_grant_covers_sockets_and_socks_only() {
        let g = grants();
        assert!(granting(&g, Reach::Socket, "db.example.org", 5432).is_some());
        assert!(granting(&g, Reach::Socket, "db.example.org", 5433).is_none());
        assert!(granting(&g, Reach::HttpProxy, "db.example.org", 5432).is_none());
        assert!(granting(&[], Reach::Socket, "db.example.org", 5432).is_none());
    }

    #[test]
    fn a_loopback_entry_with_any_port_covers_every_port_of_that_host_only() {
        let g = vec![
            entry(NetworkScheme::Https, "127.0.0.1", ANY_PORT),
            entry(NetworkScheme::Tcp, "localhost", ANY_PORT),
            // Never meaningful for another host, whatever wrote it.
            entry(NetworkScheme::Https, "example.org", ANY_PORT),
        ];
        for port in [9, 443, 61997, 65535] {
            assert!(granting(&g, Reach::HttpProxy, "127.0.0.1", port).is_some());
            assert!(granting(&g, Reach::Socket, "localhost", port).is_some());
        }
        assert!(
            granting(&g, Reach::Socket, "127.0.0.1", 9).is_none(),
            "scheme"
        );
        assert!(
            granting(&g, Reach::HttpProxy, "localhost", 9).is_none(),
            "host"
        );
        assert!(granting(&g, Reach::HttpProxy, "10.0.0.1", 9).is_none());
        assert!(granting(&g, Reach::HttpProxy, "example.org", 9).is_none());
    }

    #[test]
    fn the_bracketed_ipv6_loopback_is_a_loopback_entry_too() {
        use crate::plugin::sandbox::network_entry;
        for text in ["http://[::1]:*", "https://[::1]:*", "tcp://[::1]:*"] {
            assert!(
                network_entry(text).is_ok_and(|e| e.port == ANY_PORT),
                "{text}"
            );
        }
        let g = vec![network_entry("http://[::1]:*").unwrap()];
        for port in [80, 5123, 65535] {
            assert!(granting(&g, Reach::HttpProxy, "[::1]", port).is_some());
            assert!(granting(&g, Reach::HttpProxy, "::1", port).is_some());
        }
        assert!(granting(&g, Reach::Socket, "[::1]", 80).is_none());
        let exact = network_entry("http://[::1]:7000").unwrap();
        assert_eq!((exact.host.as_str(), exact.port), ("[::1]", 7000));
        assert!(network_entry("http://[::2]:*").is_err());
    }

    #[test]
    fn internal_addresses_need_a_grant_that_names_them() {
        let ip = |s: &str| {
            s.parse::<IpAddr>()
                .unwrap_or(IpAddr::V4(Ipv4Addr::BROADCAST))
        };
        for internal in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "::ffff:192.168.0.1",
            "192.0.0.8",
            "198.18.0.1",
            "198.19.255.254",
            "240.0.0.1",
            "64:ff9b::10.0.0.1",
            // Deprecated forms that still carry internal addresses.
            "fec0::1",
            "::7f00:1",
            "::10.0.0.1",
            "2002:c0a8:101::1",
            "2002:7f00:1::",
            // Teredo, whose client is 10.0.0.1 (inverted in the last 32 bits).
            "2001:0:4136:e378:8000:63bf:f5ff:fffe",
        ] {
            assert!(is_internal(ip(internal)), "{internal}");
            assert!(!address_allowed("example.org", ip(internal)), "{internal}");
        }
        assert!(address_allowed("example.org", ip("93.184.216.34")));
        assert!(address_allowed("example.org", ip("2606:2800:220:1::1")));
        // 6to4 or IPv4-compatible around a public address is public.
        assert!(address_allowed("example.org", ip("2002:5db8:d822::1")));
        assert!(address_allowed("example.org", ip("::93.184.216.34")));
        // Teredo whose client is 93.184.216.34.
        assert!(address_allowed(
            "example.org",
            ip("2001:0:4136:e378:8000:63bf:a247:27dd")
        ));
        // The grant names the address, or localhost for a loopback one.
        assert!(address_allowed("10.1.2.3", ip("10.1.2.3")));
        assert!(!address_allowed("10.1.2.3", ip("10.1.2.4")));
        assert!(address_allowed("localhost", ip("127.0.0.1")));
        assert!(address_allowed("localhost", ip("::1")));
        assert!(!address_allowed("localhost", ip("192.168.1.1")));
    }
}
