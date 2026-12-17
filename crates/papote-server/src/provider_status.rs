//! `providers.status` as the sidecar answers it: the provider admin's rows, the same
//! `providers.list` gives Settings, read for a wasm plugin's runner
//! ([`papote_plugin_host::ProvidersSource`]). The host picks the row the plugin named, and
//! passes `refresh` on only when the plugin is that provider's own (`openai` asking `openai`).
//!
//! No key ever reaches it: the admin keeps only whether a key is set and where it would come
//! from ([`papote_core::provider_list::KeyCheck`]), never its value.

use crate::claude_status::REFRESH_EVERY;
use crate::provider_admin::{AdminError, ProviderAdmin};
use async_trait::async_trait;
use papote_core::plugin::provider_status::{ProvidersStatusSource, ProvidersStatusUnavailable};
use papote_core::provider_list::ProvidersView;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Mutex;

/// The Detect a plugin's `refresh` runs, `claude.status`'s and `providers.status`'s alike. One
/// timer for both: a plugin holding each request cannot run Detect twice within
/// [`REFRESH_EVERY`] by alternating them. Settings' Detect does not go through it.
pub struct PluginDetect {
    providers: Arc<ProviderAdmin>,
    /// When a refresh last ran Detect. Held while it runs, so refreshes asked meanwhile wait
    /// for it and then answer what it found rather than run again.
    last: Mutex<Option<Instant>>,
}

impl PluginDetect {
    /// Over `providers`' detection.
    pub fn new(providers: Arc<ProviderAdmin>) -> Self {
        Self {
            providers,
            last: Mutex::default(),
        }
    }

    /// The admin it runs Detect on.
    pub fn providers(&self) -> &Arc<ProviderAdmin> {
        &self.providers
    }

    /// Runs Detect unless one ran less than [`REFRESH_EVERY`] ago (or while this one waited
    /// its turn). Answers when it started, if it ran.
    pub async fn run(&self) -> Result<Option<Instant>, AdminError> {
        let mut last = self.last.lock().await;
        if last.is_some_and(|t| t.elapsed() < REFRESH_EVERY) {
            return Ok(None);
        }
        let started = Instant::now();
        *last = Some(started);
        self.providers.detect().await?;
        Ok(Some(started))
    }
}

/// Reads `providers.status` from the provider admin.
pub struct ServerProvidersStatus {
    detect: Arc<PluginDetect>,
}

impl ServerProvidersStatus {
    /// Over `detect`'s admin, its refreshes sharing `detect`'s timer.
    pub fn new(detect: Arc<PluginDetect>) -> Self {
        Self { detect }
    }
}

#[async_trait]
impl ProvidersStatusSource for ServerProvidersStatus {
    async fn list(&self, refresh: bool) -> Result<ProvidersView, ProvidersStatusUnavailable> {
        if refresh {
            self.detect.run().await.map_err(|e| {
                ProvidersStatusUnavailable(format!("the detection could not be applied: {e}"))
            })?;
        }
        Ok(self.detect.providers().list().await)
    }
}

#[cfg(test)]
#[path = "provider_status_tests.rs"]
mod tests;
