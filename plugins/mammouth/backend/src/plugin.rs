//! The one handler the views call (the protocol and MCP's handshake are `papote-plugin-sdk`'s).
//! The plugin lends no tool and reads no setting: its one setting is the secret `apiKey`, which
//! the provider reads from Papote's secret store, never this backend.
//! - `status.read { refresh? }`: the core's `provider.status` for the `mammouth` provider
//!   (`refresh: true` runs the providers' Detect first, at most one per 10 s), answering
//!   `{ status }`. The answer never holds the key: only where it was found.

use papote_plugin_sdk::{Args, Outbox, RpcError};
use serde_json::{Value, json};

/// The provider this plugin shows, which is also its own id (the core answers no other).
pub const PROVIDER: &str = "mammouth";

/// What the plugin asks of Papote: the component's import, or a test's stand-in.
pub trait Host {
    /// `papote:plugin/provider`.`status`: the core's answer as JSON text, or why not, as text.
    fn provider_status(&mut self, params: &str) -> Result<String, String>;
}

pub struct Mammouth {
    host: Box<dyn Host>,
}

impl Mammouth {
    pub fn new(host: Box<dyn Host>) -> Self {
        Mammouth { host }
    }

    fn status(&mut self, params: &Value) -> Result<Value, RpcError> {
        let args = Args::new(params);
        args.only(&["refresh"]).map_err(RpcError::invalid_params)?;
        let refresh = args.flag("refresh").map_err(RpcError::invalid_params)?;
        let asked = if refresh {
            json!({ "refresh": true })
        } else {
            json!({})
        };
        let answer = self.host.provider_status(&asked.to_string())?;
        let status: Value =
            serde_json::from_str(&answer).map_err(|e| format!("Papote answered no JSON ({e})"))?;
        check(&status)?;
        Ok(json!({ "status": status }))
    }
}

/// The parts of the core's answer the views cannot do without; the rest they check themselves.
pub fn check(status: &Value) -> Result<(), String> {
    if !status.is_object() {
        return Err("Papote's answer is not an object".into());
    }
    if status["provider"] != PROVIDER {
        return Err(format!(
            "Papote answered for another provider ({})",
            status["provider"]
        ));
    }
    if !status["key"].is_object() {
        return Err("Papote's answer says nothing of the API key".into());
    }
    if !status["models"].is_array() || !status["tiers"].is_array() {
        return Err("Papote's answer has no models or no tiers".into());
    }
    Ok(())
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
        match method {
            "status.read" => self.status(params),
            _ => Err(RpcError::no_method(method)),
        }
    }
}
