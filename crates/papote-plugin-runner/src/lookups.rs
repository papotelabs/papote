//! `wasi:sockets/ip-name-lookup`, on only while the plugin has a `tcp://` grant (wiki: Plugin
//! sandbox › `wasi:sockets`), read at each lookup from the live grant, so a `tcp://` entry the
//! person allows while the plugin runs (`grant.update`) lets it resolve the name at once.
//!
//! wasmtime-wasi decides from a flag of the `network` resource, copied from the context when
//! the component first takes its network; a component (wasi-libc) takes it once and keeps it.
//! So [`Lookup`] sets that flag from the grant before each lookup and hands the call, unchanged,
//! to wasmtime-wasi's own host. [`add_to_linker`] puts it in place of the stock interface.

use wasmtime::component::{HasData, Linker, Resource};
use wasmtime_wasi::WasiCtxView;
use wasmtime_wasi::p2::bindings::sockets::ip_name_lookup::{
    self, HostResolveAddressStream, ResolveAddressStream,
};
use wasmtime_wasi::p2::bindings::sockets::network::{self, ErrorCode, IpAddress};
use wasmtime_wasi::p2::{DynPollable, Network, SocketError};

use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome};

use crate::broker::Broker;
use crate::sockets::{any_granted, name_granted};
use crate::state::State;

/// The name-lookup host the component sees: wasmtime-wasi's, gated by the live grant.
pub struct Lookup<'a> {
    /// wasmtime-wasi's host, which does every call.
    pub view: WasiCtxView<'a>,
    /// The grant, and the way to report.
    pub broker: &'a Broker,
}

/// The [`HasData`] of [`Lookup`], for the linker.
pub struct HasLookup;

impl HasData for HasLookup {
    type Data<'a> = Lookup<'a>;
}

/// Links the gated `wasi:sockets/ip-name-lookup` in place of the stock one.
pub fn add_to_linker(linker: &mut Linker<State>) -> anyhow::Result<()> {
    // Redefining an interface replaces it whole.
    linker.allow_shadowing(true);
    let linked = ip_name_lookup::add_to_linker::<State, HasLookup>(linker, State::lookup);
    linker.allow_shadowing(false);
    linked
}

impl ip_name_lookup::Host for Lookup<'_> {
    fn resolve_addresses(
        &mut self,
        network: Resource<Network>,
        name: String,
    ) -> Result<Resource<ResolveAddressStream>, SocketError> {
        let on = any_granted(self.broker);
        self.view.table.get_mut(&network)?.allow_ip_name_lookup = on;
        if !on {
            self.broker.report(
                ActivityInterface::Sockets,
                name.clone(),
                ActivityOutcome::Refused,
                0,
                Some("name lookups are on only while the plugin has a tcp:// grant".into()),
            );
            return Err(ErrorCode::PermanentResolverFailure.into());
        }
        if !name_granted(self.broker, &name) {
            self.view.table.get_mut(&network)?.allow_ip_name_lookup = false;
            self.broker.report(
                ActivityInterface::Sockets,
                name.clone(),
                ActivityOutcome::Refused,
                0,
                Some("only the hosts of the plugin's tcp:// grants are resolved".into()),
            );
            return Err(ErrorCode::PermanentResolverFailure.into());
        }
        self.view.resolve_addresses(network, name)
    }
}

/// The error conversions the lookup's errors go through, wasmtime-wasi's own.
impl network::Host for Lookup<'_> {
    fn convert_error_code(&mut self, error: SocketError) -> anyhow::Result<ErrorCode> {
        network::Host::convert_error_code(&mut self.view, error)
    }

    fn network_error_code(
        &mut self,
        err: Resource<network::Error>,
    ) -> anyhow::Result<Option<ErrorCode>> {
        network::Host::network_error_code(&mut self.view, err)
    }
}

impl network::HostNetwork for Lookup<'_> {
    fn drop(&mut self, this: Resource<Network>) -> anyhow::Result<()> {
        network::HostNetwork::drop(&mut self.view, this)
    }
}

impl HostResolveAddressStream for Lookup<'_> {
    fn resolve_next_address(
        &mut self,
        stream: Resource<ResolveAddressStream>,
    ) -> Result<Option<IpAddress>, SocketError> {
        self.view.resolve_next_address(stream)
    }

    fn subscribe(
        &mut self,
        stream: Resource<ResolveAddressStream>,
    ) -> anyhow::Result<Resource<DynPollable>> {
        HostResolveAddressStream::subscribe(&mut self.view, stream)
    }

    fn drop(&mut self, stream: Resource<ResolveAddressStream>) -> anyhow::Result<()> {
        HostResolveAddressStream::drop(&mut self.view, stream)
    }
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::broker::tests::broker;
    use ip_name_lookup::Host as _;
    use papote_core::plugin::sandbox::{NetworkEntry, NetworkScheme};
    use wasmtime::component::ResourceTable;
    use wasmtime_wasi::WasiCtx;
    use wasmtime_wasi::sockets::SocketAddrCheck;

    /// A lookup of `name` on a network taken while lookups were off, as a component keeps it.
    fn resolve(broker: &Broker, name: &str) -> bool {
        let mut ctx = WasiCtx::builder().build();
        let mut table = ResourceTable::new();
        let network = table
            .push(Network {
                socket_addr_check: SocketAddrCheck::new(|_, _| Box::pin(async { false })),
                allow_ip_name_lookup: false,
            })
            .unwrap();
        let mut lookup = Lookup {
            view: WasiCtxView {
                ctx: &mut ctx,
                table: &mut table,
            },
            broker,
        };
        lookup.resolve_addresses(network, name.into()).is_ok()
    }

    #[tokio::test]
    async fn lookups_follow_the_tcp_grants_of_the_live_grant() {
        let (b, captured) = broker(vec![]);
        assert!(!resolve(&b, "localhost"), "no tcp:// grant: no lookup");
        assert!(
            captured.lines().iter().any(|l| l.contains("name lookups")),
            "{:?}",
            captured.lines()
        );
        // Allowed while the plugin runs: the network it took before now resolves.
        b.set_network(vec![NetworkEntry {
            scheme: NetworkScheme::Tcp,
            host: "localhost".into(),
            port: 5432,
            except: Vec::new(),
        }]);
        assert!(resolve(&b, "localhost"));
        b.set_network(vec![]);
        assert!(!resolve(&b, "localhost"), "taken back at once");
    }

    /// With a tcp:// grant, only the names it holds are resolved; the others are refused and
    /// reported, and not recorded as looked up.
    #[tokio::test]
    async fn only_the_names_of_a_tcp_grant_are_resolved() {
        let (b, captured) = broker(vec![]);
        b.set_network(vec![NetworkEntry {
            scheme: NetworkScheme::Tcp,
            host: "localhost".into(),
            port: 5432,
            except: Vec::new(),
        }]);
        assert!(!resolve(&b, "other.example"), "no grant names it");
        assert!(
            captured
                .lines()
                .iter()
                .any(|l| l.contains("only the hosts")),
            "{:?}",
            captured.lines()
        );
        assert!(!b.looked_up.has("other.example"));
        assert!(resolve(&b, "LocalHost."), "a granted name, any case");
        assert!(resolve(&b, "127.0.0.1"), "a literal needs no query");
    }
}
