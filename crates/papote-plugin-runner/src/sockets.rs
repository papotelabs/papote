//! `wasi:sockets` for `tcp://host:port` grants (wiki: Plugin sandbox › `wasi:sockets`).
//!
//! wasmtime-wasi asks the runner about each address a socket would use, already resolved: the
//! component resolved the name itself (`ip-name-lookup`, allowed only when the plugin has a
//! `tcp://` grant). So the check works from the grant: an outgoing TCP connection to `ip:port`
//! is allowed when a `tcp://` entry with that port names that address, or names a host that
//! resolves to it now; the private-address rule applies as for `wasi:http`. Binding (listening)
//! and UDP are never granted. Each decision is reported (`activity`).
//!
//! What this cannot see: the name the component resolved. A grant's name that resolves to the
//! same address as another name is indistinguishable here, and the component's name lookups
//! themselves (DNS queries) are not checked; both are noted in the report of this build.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome};
use papote_core::plugin::network::address_allowed;
use papote_core::plugin::sandbox::NetworkScheme;
use wasmtime_wasi::sockets::SocketAddrUse;

use crate::broker::Broker;

/// The check wasmtime-wasi calls for each socket address.
pub type Check = Box<
    dyn Fn(SocketAddr, SocketAddrUse) -> Pin<Box<dyn Future<Output = bool> + Send + Sync>>
        + Send
        + Sync,
>;

/// Whether the plugin has any `tcp://` grant: without one, sockets and name lookups stay off.
pub fn any_granted(broker: &Broker) -> bool {
    broker
        .network()
        .iter()
        .any(|e| e.scheme == NetworkScheme::Tcp)
}

/// The check over `broker`'s grant.
pub fn check(broker: Arc<Broker>) -> Check {
    Box::new(move |address, usage| {
        let broker = broker.clone();
        // In a task of its own: the future wasmtime takes must be `Sync`, a name lookup's is not.
        let task = tokio::spawn(async move { decide(&broker, address, usage).await });
        Box::pin(async move { task.await.unwrap_or(false) })
    })
}

async fn decide(broker: &Broker, address: SocketAddr, usage: SocketAddrUse) -> bool {
    let target = address.to_string();
    if !matches!(usage, SocketAddrUse::TcpConnect) {
        broker.report(
            ActivityInterface::Sockets,
            target,
            ActivityOutcome::Refused,
            0,
            Some(format!(
                "{usage:?} is never granted: only outgoing TCP connections are"
            )),
        );
        return false;
    }
    let mut internal = false;
    for entry in &broker.network() {
        if entry.scheme != NetworkScheme::Tcp || entry.port != address.port() {
            continue;
        }
        let resolved: Vec<SocketAddr> =
            match tokio::net::lookup_host((entry.host.as_str(), entry.port)).await {
                Ok(list) => list.collect(),
                Err(_) => continue,
            };
        if !resolved.iter().any(|r| r.ip() == address.ip()) {
            continue;
        }
        if address_allowed(&entry.host, address.ip()) {
            broker.report(
                ActivityInterface::Sockets,
                format!("{}:{} ({target})", entry.host, entry.port),
                ActivityOutcome::Allowed,
                0,
                None,
            );
            return true;
        }
        internal = true;
    }
    if internal {
        let why = format!(
            "{target} is a loopback, link-local or private address the grant does not name"
        );
        broker.report(
            ActivityInterface::Sockets,
            target,
            ActivityOutcome::Refused,
            0,
            Some(why),
        );
    } else {
        let why = format!("{target} is not an address of the plugin's tcp:// grants");
        broker.report_not_granted(ActivityInterface::Sockets, target, why);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::broker::tests::broker;
    use papote_core::plugin::sandbox::NetworkEntry;

    #[tokio::test]
    async fn only_a_granted_tcp_address_is_connected_to() {
        let (b, captured) = broker(vec![]);
        let b = Arc::into_inner(b).unwrap_or_else(|| unreachable!());
        b.set_network(vec![
            NetworkEntry {
                scheme: NetworkScheme::Tcp,
                host: "localhost".into(),
                port: 5432,
            },
            NetworkEntry {
                scheme: NetworkScheme::Https,
                host: "localhost".into(),
                port: 443,
            },
        ]);
        let b = Arc::new(b);
        assert!(any_granted(&b));
        let at = |port: u16| SocketAddr::from(([127, 0, 0, 1], port));
        assert!(decide(&b, at(5432), SocketAddrUse::TcpConnect).await);
        assert!(!decide(&b, at(5433), SocketAddrUse::TcpConnect).await);
        assert!(
            !decide(&b, at(443), SocketAddrUse::TcpConnect).await,
            "https is not tcp"
        );
        assert!(!decide(&b, at(5432), SocketAddrUse::TcpBind).await);
        assert!(
            !decide(
                &b,
                SocketAddr::from(([10, 0, 0, 1], 5432)),
                SocketAddrUse::TcpConnect
            )
            .await
        );
        let lines = captured.lines();
        assert_eq!(lines.len(), 5, "{lines:?}");
        assert!(lines[0].contains(r#""outcome":"allowed""#));
        assert!(
            lines[1..]
                .iter()
                .all(|l| l.contains(r#""outcome":"refused""#))
        );
    }
}
