//! `provider.status` from a wasm plugin's runner ([`PROVIDER_STATUS`]): the key-based provider
//! whose id is the plugin's own, read from [`crate::Sandbox::providers`]. Ungated, as
//! `claude.status` is (the answer holds no key), but a plugin naming another provider's id is
//! refused before the source is asked: the id checked is the runner's plugin, fixed when the
//! runner starts, never one the plugin says.

use papote_core::plugin::names::PluginId;
use papote_core::plugin::provider_status::{own_provider, params};
use serde_json::Value;

use crate::requests::Answer;
use crate::rpc_codes::{INVALID_PARAMS, REFUSED};
use crate::sandbox::ProviderSource;

/// The answer to `plugin`'s `provider.status` with `params`.
pub(crate) async fn answer(source: ProviderSource, plugin: PluginId, params_: Value) -> Answer {
    let (asked, refresh) = params(&params_).map_err(|e| (INVALID_PARAMS, e))?;
    let provider = own_provider(plugin.as_str(), asked.as_deref()).map_err(|e| (REFUSED, e))?;
    let status = source
        .0
        .status(&provider, refresh)
        .await
        .map_err(|e| (REFUSED, e.0))?;
    serde_json::to_value(status).map_err(|e| (REFUSED, e.to_string()))
}

#[cfg(test)]
#[path = "requests_provider_tests.rs"]
mod tests;
