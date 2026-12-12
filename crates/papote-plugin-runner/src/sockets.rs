//! `wasi:sockets` for `tcp://host:port` grants (wiki: Plugin sandbox › `wasi:sockets`).
//!
//! TCP is always linked; every address goes through [`check`], over the live grant, so a
//! `tcp://` entry allowed while the plugin runs (`grant.update`) applies at once. wasmtime-wasi
//! asks about each address a socket would use, already resolved: the component resolved the
//! name itself (`ip-name-lookup`, on only while the plugin has a `tcp://` grant,
//! [`crate::lookups`]). So the check works from the grant: an outgoing TCP connection to
//! `ip:port` is allowed when a `tcp://` entry with that port names that address, or names a
//! host that resolves to it now; the private-address rule applies as for `wasi:http`. An
//! address no entry covers is asked of the core (`grant.ask`, item `network:tcp://ip:port`),
//! as `wasi:http` asks about a host. Binding (listening) and UDP are never granted. Each
//! decision is reported (`activity`).
//!
//! What this cannot see: the name the component resolved. A grant's name that resolves to the
//! same address as another name is indistinguishable here, and the component's name lookups
//! themselves (DNS queries) are not checked; both are noted in the report of this build.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome};
use papote_core::plugin::grant_desk::GrantAskAnswer;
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

/// Whether the plugin has any `tcp://` grant now: without one, name lookups are off.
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

/// A check that refuses every address, for the tests of what is built around it.
#[cfg(test)]
pub fn refuse_all() -> Check {
    Box::new(|_, _| Box::pin(async { false }))
}

/// What the grant says of an address.
enum Covered {
    /// A `tcp://` entry allows it: its `host:port (address)`, for the report.
    Allowed(String),
    /// An entry names a host that resolves to it, but it is an inside address that entry does
    /// not name.
    Inside,
    /// No entry covers it.
    No,
}

async fn covered(broker: &Broker, address: SocketAddr) -> Covered {
    let mut inside = false;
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
            return Covered::Allowed(format!("{}:{} ({address})", entry.host, entry.port));
        }
        inside = true;
    }
    if inside { Covered::Inside } else { Covered::No }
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
    let mut now = covered(broker, address).await;
    if matches!(now, Covered::No) {
        // Not listed: the connection waits while the agent's approval level and the person
        // answer (wiki: Plugin sandbox › Refusals and the card).
        match broker.ask_grant(&format!("network:tcp://{target}")).await {
            GrantAskAnswer::Granted => now = covered(broker, address).await,
            GrantAskAnswer::Refused { message } => {
                // The answer was given: no card of the sandbox's own follows.
                broker.report(
                    ActivityInterface::Sockets,
                    target,
                    ActivityOutcome::Refused,
                    0,
                    Some(message),
                );
                return false;
            }
            GrantAskAnswer::Unavailable => {}
        }
    }
    match now {
        Covered::Allowed(what) => {
            broker.report(
                ActivityInterface::Sockets,
                what,
                ActivityOutcome::Allowed,
                0,
                None,
            );
            true
        }
        Covered::Inside => {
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
            false
        }
        Covered::No => {
            let why = format!("{target} is not an address of the plugin's tcp:// grants");
            broker.report_not_granted(ActivityInterface::Sockets, target, why);
            false
        }
    }
}

#[cfg(test)]
#[path = "sockets_tests.rs"]
mod tests;
