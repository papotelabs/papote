//! [`PROVIDERS_STATUS`], from a wasm plugin's runner only, ungated: one provider's row of
//! Settings › Providers & models, read from [`crate::Sandbox::providers`]. Ungated as
//! `claude.status` is: the row holds no credential, only whether a key is set and where from.
//! `refresh` runs Detect only for the provider's own plugin (plugin `openai` asking `openai`);
//! any other plugin's `refresh` is ignored and answered the current row, so a plugin cannot
//! have the server run Detect for a provider that is not its own.
//! A native plugin is answered `-32601`, its requests never reaching this wrapper.

use papote_core::plugin::names::PluginId;
use papote_core::plugin::provider_status::{
    PROVIDERS_STATUS, ProvidersStatusAnswer, ProvidersStatusParams,
};
use serde_json::Value;
use std::sync::Arc;

use crate::requests::{Answer, Requests, plain};
use crate::rpc_codes::{INVALID_PARAMS, REFUSED};
use crate::sandbox::ProvidersSource;

/// `requests` that also answers [`PROVIDERS_STATUS`] from `source` for the runner of `plugin`.
pub(crate) fn with_providers(
    requests: Requests,
    source: ProvidersSource,
    plugin: PluginId,
) -> Requests {
    Arc::new(move |method, params| {
        if method != PROVIDERS_STATUS {
            return requests(method, params);
        }
        plain(answer(source.clone(), plugin.clone(), params))
    })
}

/// The row of the provider the params name, `null` when there is none of that id.
async fn answer(source: ProvidersSource, plugin: PluginId, params: Value) -> Answer {
    let asked = ProvidersStatusParams::parse(&params).map_err(|e| (INVALID_PARAMS, e))?;
    let refresh = asked.refresh && plugin.as_str() == asked.id;
    let view = source.0.list(refresh).await.map_err(|e| (REFUSED, e.0))?;
    let answer = ProvidersStatusAnswer::of(view, &asked.id);
    serde_json::to_value(answer).map_err(|e| (REFUSED, e.to_string()))
}

#[cfg(test)]
#[path = "requests_providers_tests.rs"]
mod tests;
