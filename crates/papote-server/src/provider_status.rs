//! `provider.status` as the sidecar answers it: the provider admin's last detection of OpenAI,
//! Mistral or Mammouth, worded for the plugin of the same id (the host has checked that the id is the
//! caller's own). The models and tiers are made from the detection as the provider factory makes
//! the engine's provider ([`KeyedApi::offered`]), so the answer is the same whether or not the
//! engine offers the provider now. No key is read here: the detection holds where it was found,
//! never the key. The host asks it for a wasm plugin's runner
//! ([`papote_plugin_host::ProviderSource`]), and for `provider.detect` too: a `refresh` and a
//! `provider.detect` both check the plugin's own provider alone, merged and spaced by one
//! [`ProviderRefresh`].

use crate::claude_status::{STATUS_BUDGET, ServerClaudeStatus};
use crate::provider_admin::ProviderAdmin;
use crate::provider_keyed::KeyedApi;
use crate::provider_refresh::{ProviderRefresh, Refreshed};
use async_trait::async_trait;
use papote_core::choice::{ProviderKind, ProviderOption};
use papote_core::plugin::provider_detect::ProviderDetected;
use papote_core::plugin::provider_status::{
    ProviderPluginStatus, ProviderStatusSource, ProviderStatusUnavailable, StatusParts,
    provider_status,
};
use papote_core::provider_pick::Picked;
use papote_core::store::Store;
use papote_plugin_host::{ClaudeSource, ProviderSource, Sandbox};
use std::sync::Arc;
use tokio::time::Instant;

/// Points a runner's `claude.status` (the admin's detection, `store`'s plan reports) and its
/// own `provider.status` at the server.
pub(crate) fn link(sandbox: &mut Sandbox, store: Arc<dyn Store>, providers: &Arc<ProviderAdmin>) {
    sandbox.claude = ClaudeSource(Arc::new(ServerClaudeStatus::new(store, providers.clone())));
    sandbox.providers = ProviderSource(Arc::new(ServerProviderStatus::new(providers.clone())));
}

/// Reads `provider.status` from the provider admin, and answers `provider.detect`.
pub struct ServerProviderStatus {
    providers: Arc<ProviderAdmin>,
    /// The key-based providers, for their key's names, built-in models, prices and tiers.
    apis: Vec<KeyedApi>,
    /// The checks plugins ask for, a `refresh` of `provider.status` and `provider.detect` alike.
    refresh: ProviderRefresh,
}

impl ServerProviderStatus {
    /// Over `providers`' detection, for OpenAI, Mistral and Mammouth.
    pub fn new(providers: Arc<ProviderAdmin>) -> Self {
        Self {
            refresh: ProviderRefresh::new(providers.clone()),
            providers,
            apis: vec![
                KeyedApi::openai(papote_provider_openai::DEFAULT_BASE_URL),
                KeyedApi::mistral(papote_provider_mistral::DEFAULT_BASE_URL),
                KeyedApi::mammouth(papote_provider_mammouth::DEFAULT_BASE_URL),
            ],
        }
    }

    /// Checks `provider` again, alone ([`ProviderRefresh`]): a plugin could otherwise have the
    /// server send its key to its API in a loop, or send the other providers' keys at all.
    async fn refresh(&self, provider: Picked) -> Result<Refreshed, ProviderStatusUnavailable> {
        let deadline = Instant::now() + STATUS_BUDGET;
        let refreshed = self.refresh.refresh(provider, deadline).await;
        refreshed.map_err(ProviderStatusUnavailable)
    }
}

#[async_trait]
impl ProviderStatusSource for ServerProviderStatus {
    async fn status(
        &self,
        provider: &str,
        refresh: bool,
    ) -> Result<ProviderPluginStatus, ProviderStatusUnavailable> {
        let api = self
            .apis
            .iter()
            .find(|a| a.picked.id() == provider)
            .ok_or_else(|| {
                ProviderStatusUnavailable(format!(
                    "{provider:?} is no key-based provider: provider.status answers the OpenAI, Mistral and Mammouth plugins"
                ))
            })?;
        if refresh {
            self.refresh(api.picked).await?;
        }
        let state = self.providers.keyed(api.picked).await.ok_or_else(|| {
            ProviderStatusUnavailable(format!("no detection of {provider:?} is held"))
        })?;
        let models = api.offered(&state.check);
        let option = ProviderOption {
            id: state.row.id.clone(),
            label: state.row.label.clone(),
            kind: ProviderKind::Api,
            reason: None,
            default_model: api.default_model_of(&models),
            tier_defaults: (api.tier_defaults)(&models),
            models,
        };
        Ok(provider_status(&StatusParts {
            row: &state.row,
            check: &state.check,
            option: &option,
            saved: &state.saved,
            prices: &(api.prices)(),
            variable: api.variable,
            secret: api.secret,
            detected_at: state.detected_at,
        }))
    }

    async fn detect(
        &self,
        provider: Picked,
    ) -> Result<ProviderDetected, ProviderStatusUnavailable> {
        let refreshed = self.refresh(provider).await?;
        Ok(ProviderDetected {
            provider: provider.id().to_owned(),
            pending: refreshed == Refreshed::Pending,
        })
    }
}

#[cfg(test)]
#[path = "provider_status_tests.rs"]
mod tests;
