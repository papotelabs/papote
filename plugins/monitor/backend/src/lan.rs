//! The LAN address, read from this computer alone: no packet leaves it.
//!
//! The rule (the wiki's "which LAN address wins"): the IPv4 address the system would send from
//! on its default route, which is the source address a UDP socket gets when "connected" to an
//! internet address (connecting a UDP socket only consults the routing table; nothing is sent).
//! When there is no default route, or its address is not one a LAN gives, the first IPv4
//! address that is neither loopback nor link-local of the interfaces sysinfo lists, by
//! interface name. sysinfo lists, on Windows, connected hardware interfaces only; elsewhere
//! every interface, but one that is down has no address to offer.
//!
//! `addresses`' `lan`: `{ "address": "192.168.1.20", "interface": "Wi-Fi" }`, `interface`
//! `null` when the default route's address is on an interface sysinfo does not list (a VPN's
//! virtual adapter on Windows); `null` as a whole when there is no such address.

use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr, UdpSocket};
use sysinfo::Networks;

/// Where the default route is looked up to: TEST-NET-1 (RFC 5737), any address off the LAN
/// would do. Nothing is sent to it.
const OFF_LAN: (Ipv4Addr, u16) = (Ipv4Addr::new(192, 0, 2, 1), 9);

/// An interface and its IPv4 addresses.
#[derive(Debug, Clone, PartialEq)]
pub struct Iface {
    pub name: String,
    pub addrs: Vec<Ipv4Addr>,
}

/// The LAN address chosen, and its interface when known.
#[derive(Debug, Clone, PartialEq)]
pub struct Lan {
    pub address: Ipv4Addr,
    pub interface: Option<String>,
}

/// Whether a LAN could have given `a`: not loopback, link-local (169.254/16, no DHCP answer),
/// unspecified, broadcast or multicast.
fn suitable(a: Ipv4Addr) -> bool {
    !(a.is_loopback()
        || a.is_link_local()
        || a.is_unspecified()
        || a.is_broadcast()
        || a.is_multicast())
}

/// The LAN address of `ifaces` when the default route sends from `route` (see the module).
pub fn choose(ifaces: &[Iface], route: Option<Ipv4Addr>) -> Option<Lan> {
    let named = |address: Ipv4Addr| {
        ifaces
            .iter()
            .find(|i| i.addrs.contains(&address))
            .map(|i| i.name.clone())
    };
    if let Some(address) = route.filter(|a| suitable(*a)) {
        return Some(Lan {
            address,
            interface: named(address),
        });
    }
    let mut sorted: Vec<&Iface> = ifaces.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    sorted.into_iter().find_map(|i| {
        i.addrs.iter().find(|a| suitable(**a)).map(|a| Lan {
            address: *a,
            interface: Some(i.name.clone()),
        })
    })
}

/// `addresses`' `lan`.
pub fn report(lan: Option<&Lan>) -> Value {
    match lan {
        Some(l) => json!({ "address": l.address.to_string(), "interface": l.interface }),
        None => Value::Null,
    }
}

/// The LAN address now.
pub fn read() -> Option<Lan> {
    choose(&interfaces(), default_route_source())
}

/// The interfaces sysinfo lists, with their IPv4 addresses.
fn interfaces() -> Vec<Iface> {
    Networks::new_with_refreshed_list()
        .list()
        .iter()
        .map(|(name, data)| Iface {
            name: name.clone(),
            addrs: data
                .ip_networks()
                .iter()
                .filter_map(|n| match n.addr {
                    IpAddr::V4(a) => Some(a),
                    IpAddr::V6(_) => None,
                })
                .collect(),
        })
        .collect()
}

/// The source address of the default route, if there is one.
fn default_route_source() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(OFF_LAN).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(a) => Some(a),
        IpAddr::V6(_) => None,
    }
}

#[cfg(test)]
#[path = "lan_tests.rs"]
mod tests;
