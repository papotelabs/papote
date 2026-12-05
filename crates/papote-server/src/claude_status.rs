//! `claude.status` as the sidecar answers it (wiki: Claude plugin › The core request): the
//! provider admin's last check of `claude` and the latest plan report among the store's
//! conversations. The host asks it for a wasm plugin's runner ([`papote_plugin_host::ClaudeSource`]).

use crate::provider_admin::{AdminError, ProviderAdmin};
use async_trait::async_trait;
use papote_core::plugin::claude_status::{
    ClaudeCli, ClaudeStatus, ClaudeStatusSource, ClaudeStatusUnavailable, latest_plan,
};
use papote_core::store::Store;
use std::sync::Arc;

/// Reads `claude.status` from the store and the provider admin.
pub struct ServerClaudeStatus {
    store: Arc<dyn Store>,
    providers: Arc<ProviderAdmin>,
}

impl ServerClaudeStatus {
    /// Over `store`'s conversations and `providers`' detection.
    pub fn new(store: Arc<dyn Store>, providers: Arc<ProviderAdmin>) -> Self {
        Self { store, providers }
    }
}

#[async_trait]
impl ClaudeStatusSource for ServerClaudeStatus {
    async fn status(&self, refresh: bool) -> Result<ClaudeStatus, ClaudeStatusUnavailable> {
        if refresh {
            self.providers.detect().await.map_err(detect_failed)?;
        }
        let (check, detected_at) = self.providers.claude().await;
        // Headers only, never messages; those pending deletion are left out by the store.
        let conversations = self.store.all_conversations().await.map_err(|e| {
            ClaudeStatusUnavailable(format!("the conversations could not be read: {e}"))
        })?;
        Ok(ClaudeStatus {
            cli: ClaudeCli::from_check(&check, detected_at),
            plan: latest_plan(&conversations),
        })
    }
}

fn detect_failed(e: AdminError) -> ClaudeStatusUnavailable {
    ClaudeStatusUnavailable(format!("the detection could not be applied: {e}"))
}

#[cfg(test)]
#[path = "claude_status_tests.rs"]
mod tests;
