//! The one handler the views call (the protocol and MCP's handshake are `papote-plugin-sdk`'s).
//! The plugin lends no tool and reads no setting: its one setting is the secret `apiKey`, which
//! the provider reads from Papote's secret store, never this backend.
//! - `status.read { refresh? }`: the core's `provider.status` for the `mammouth` provider
//!   (`refresh: true` runs the providers' Detect first, at most one per 10 s), answering
//!   `{ status }`. The answer never holds the key: only where it was found.
//!
//! The handler and the check are the ones every keyed provider's plugin has
//! (`papote-keyed-provider-plugin`, plugins/shared/keyed-provider), given this plugin's provider.

pub use papote_keyed_provider_plugin::Host;
use papote_plugin_sdk::{Outbox, RpcError};
use serde_json::Value;

/// The provider this plugin shows, which is also its own id (the core answers no other).
pub const PROVIDER: &str = "mammouth";

pub struct Mammouth {
    host: Box<dyn Host>,
}

impl Mammouth {
    pub fn new(host: Box<dyn Host>) -> Self {
        Mammouth { host }
    }
}

/// The parts of the core's answer the views cannot do without; the rest they check themselves.
pub fn check(status: &Value) -> Result<(), String> {
    papote_keyed_provider_plugin::check(status, PROVIDER)
}

impl papote_plugin_sdk::Plugin for Mammouth {
    const NAME: &'static str = "mammouth";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn handle(
        &mut self,
        method: &str,
        params: &Value,
        _out: &mut Outbox,
    ) -> Result<Value, RpcError> {
        papote_keyed_provider_plugin::handle(self.host.as_mut(), PROVIDER, method, params)
    }
}
