//! What the plugins of a provider that takes an API key (OpenAI, Mistral, Mammouth) share on top
//! of `papote-plugin-sdk`. Each shows one provider of Papote as the core detected it, and has one
//! handler for its views:
//!
//! - `status.read { refresh? }` ([`handle`], [`read_status`]): the core's `provider.status` for
//!   the plugin's provider (`refresh: true` runs the providers' Detect first, at most one per
//!   10 s), answering `{ status }`. The answer never holds the key: only where it was found.
//! - [`check`]: the parts of that answer the views cannot do without.
//! - `component` (WebAssembly only): the component's import as a [`Host`].
//! - `testing` (feature `testing`): the stand-in host and the checks the plugins' tests share.
//!
//! Plain Rust over the SDK: no file, no program, no network. Never print to stdout from here:
//! `eprintln!` is the component's log.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

use papote_plugin_sdk::{Args, RpcError};
use serde_json::{Value, json};

#[cfg(any(test, feature = "testing"))]
pub mod testing;

#[cfg(test)]
mod tests;

/// What the plugin asks of Papote: the component's import, or a test's stand-in.
pub trait Host {
    /// `papote:plugin/provider`.`status`: the core's answer as JSON text, or why not, as text.
    fn provider_status(&mut self, params: &str) -> Result<String, String>;
}

/// Answers a request of the views of `provider`'s plugin: `status.read`, and no other method.
pub fn handle(
    host: &mut dyn Host,
    provider: &str,
    method: &str,
    params: &Value,
) -> Result<Value, RpcError> {
    match method {
        "status.read" => read_status(host, provider, params),
        _ => Err(RpcError::no_method(method)),
    }
}

/// `status.read { refresh? }`: asks the core for its status, checks it is `provider`'s
/// ([`check`]) and answers `{ status }`. Params that are not `{ refresh?: bool }` ask nothing.
pub fn read_status(host: &mut dyn Host, provider: &str, params: &Value) -> Result<Value, RpcError> {
    let args = Args::new(params);
    args.only(&["refresh"]).map_err(RpcError::invalid_params)?;
    let refresh = args.flag("refresh").map_err(RpcError::invalid_params)?;
    let asked = if refresh {
        json!({ "refresh": true })
    } else {
        json!({})
    };
    let answer = host.provider_status(&asked.to_string())?;
    let status: Value =
        serde_json::from_str(&answer).map_err(|e| format!("Papote answered no JSON ({e})"))?;
    check(&status, provider)?;
    Ok(json!({ "status": status }))
}

/// The parts of the core's answer the views cannot do without; the rest they check themselves.
pub fn check(status: &Value, provider: &str) -> Result<(), String> {
    if !status.is_object() {
        return Err("Papote's answer is not an object".into());
    }
    if status["provider"] != provider {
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

/// The component's side, compiled for it only: each plugin's `lib.rs` exports its plugin over
/// [`component::Imports`].
#[cfg(target_arch = "wasm32")]
pub mod component {
    use papote_plugin_sdk::component::provider;

    /// Papote, through the component's `papote:plugin/provider` import.
    pub struct Imports;

    impl crate::Host for Imports {
        fn provider_status(&mut self, params: &str) -> Result<String, String> {
            provider::status(params)
        }
    }
}
