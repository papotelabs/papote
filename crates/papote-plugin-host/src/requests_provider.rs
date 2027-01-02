//! The provider requests of a plugin, read from [`crate::Sandbox::providers`]:
//! - `provider.status` from a wasm plugin's runner ([`PROVIDER_STATUS`]): the key-based provider
//!   whose id is the plugin's own. Ungated, as `claude.status` is (the answer holds no key), but
//!   a plugin naming another provider's id is refused before the source is asked: the id checked
//!   is the runner's plugin, fixed when the runner starts, never one the plugin says.
//! - `provider.detect` ([`PROVIDER_DETECT`]) from a runner or a native backend: the provider whose
//!   id is the plugin's own checked again ([`papote_core::plugin::provider_detect`]). Only for a
//!   plugin whose grant, read at each request, holds `permissions.host: ["provider.detect"]`;
//!   the grant is checked first, then the params, then that the plugin's id is a provider's, and
//!   only then is the source asked.

use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::host::HostCapability;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::provider_detect::{PROVIDER_DETECT, provider_of};
use papote_core::plugin::provider_status::{own_provider, params};
use serde_json::Value;
use std::sync::Arc;

use crate::host::Inner;
use crate::requests::{Answer, Requests};
use crate::requests_browser::Granted;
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

/// What answers one process's `provider.detect`: its plugin fixed when made, so it only ever has
/// its own provider checked.
#[derive(Clone)]
pub(crate) struct DetectAccess {
    /// Where the check is asked.
    pub source: ProviderSource,
    /// Whether its grant holds `provider.detect` now, read at each request.
    pub granted: Granted,
    /// Its plugin.
    pub plugin: PluginId,
}

impl Inner {
    /// What answers the `provider.detect` of a process of `plugin` in `ws`: the sandbox's
    /// provider source (none without the runner: every check refused) and the recorded grant,
    /// widened by what is lent.
    pub(crate) fn detect_access(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> DetectAccess {
        DetectAccess {
            source: self
                .sandbox
                .as_ref()
                .map(|s| s.providers.clone())
                .unwrap_or_default(),
            granted: crate::requests_browser::holds(
                self.me.clone(),
                ws.clone(),
                plugin.clone(),
                HostCapability::ProviderDetect,
            ),
            plugin: plugin.clone(),
        }
    }
}

/// `requests` that also answers `provider.detect` from `access`.
pub(crate) fn with_detect(requests: Requests, access: DetectAccess) -> Requests {
    Arc::new(move |method, params| {
        if method != PROVIDER_DETECT {
            return requests(method, params);
        }
        crate::requests::plain(detect(access.clone(), params))
    })
}

/// The answer to a `provider.detect` with `params`.
async fn detect(access: DetectAccess, params: Value) -> Answer {
    let plugin = access.plugin.as_str();
    if !(access.granted)() {
        return Err((
            REFUSED,
            format!(
                "{PROVIDER_DETECT}: plugin {plugin} is not granted it (permissions.host: \
                 [\"provider.detect\"])"
            ),
        ));
    }
    let asked =
        papote_core::plugin::provider_detect::params(&params).map_err(|e| (INVALID_PARAMS, e))?;
    let provider = provider_of(plugin, asked.as_deref()).map_err(|e| (REFUSED, e))?;
    let done = access
        .source
        .0
        .detect(provider)
        .await
        .map_err(|e| (REFUSED, e.0))?;
    serde_json::to_value(done).map_err(|e| (REFUSED, e.to_string()))
}

#[cfg(test)]
#[path = "requests_provider_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "requests_provider_detect_tests.rs"]
mod detect_tests;

#[cfg(test)]
#[path = "requests_provider_native_tests.rs"]
mod native_tests;
