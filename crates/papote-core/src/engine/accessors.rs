//! The engine's small public setters and handles: flag source, dev loop, gateway, providers,
//! and the refusal and grant desks.

use super::{Engine, EngineError};
use crate::conversation::Workspace;
use crate::ids::WorkspaceSlug;
use crate::plugin::{gateway::PluginGateway, refused_desk::RefusalDesk};
use crate::providers::ProviderSet;
use std::sync::Arc;

impl Engine {
    /// Where the experimental flags are read; by default the defaults (experimental plugins
    /// and MCP servers off, so [`Engine::with_links`] alone lends nothing). The server gives
    /// its live holder, so Settings › Experimental counts from the next step.
    pub fn with_flag_source(mut self, source: Arc<dyn crate::experimental::FlagSource>) -> Self {
        self.flag_source = source;
        self
    }

    /// Whether Papote runs in its dev loop (the server's `--dev-loop`): `papote.request_restart`
    /// is then offered to every agent its file allows, and served. Off by default.
    pub fn with_dev_loop(mut self, on: bool) -> Self {
        self.dev_loop = on;
        self
    }

    /// The plugin gateway over the engine's store and host, for the server's `plugin.*`
    /// methods. Clones share the per-workspace hold.
    pub fn plugin_gateway(&self) -> PluginGateway {
        self.gateway.clone()
    }

    /// The engine's providers, for Detect and `providers.setDefault` to replace: a new set
    /// applies to new conversations and the next turns, never to a turn already running.
    pub fn provider_set(&self) -> ProviderSet {
        self.ports.providers.clone()
    }

    /// The desk the plugin host's activities must reach for refusals to raise cards: hand it
    /// to [`crate::plugin::activity_log::ActivitySink::with_refusals`].
    pub fn refusal_desk(&self) -> Arc<RefusalDesk> {
        self.refusals.clone()
    }

    /// Uses `desk` for what a plugin's code reaches beyond its permissions during a tool call:
    /// the plugin host (`papote_plugin_host::Host::set_grant_desk`) asks it, this engine's turns
    /// answer ([`grant_hold`](super::grant_hold)). Without it nothing is asked.
    pub fn with_grant_desk(mut self, desk: Arc<crate::plugin::grant_desk::GrantDesk>) -> Self {
        self.grants = desk;
        self
    }

    /// The desk of [`Engine::with_grant_desk`].
    pub fn grant_desk(&self) -> Arc<crate::plugin::grant_desk::GrantDesk> {
        self.grants.clone()
    }

    /// Every workspace.
    pub async fn workspaces(&self) -> Result<Vec<Workspace>, EngineError> {
        Ok(self.ports.store.workspaces().await?)
    }

    /// `Ok` when the workspace exists; [`EngineError::NotFound`] (`unknown-workspace`) when not.
    /// For the readers that keep nothing of the workspace themselves, such as Activity.
    pub async fn check_workspace(&self, slug: &WorkspaceSlug) -> Result<(), EngineError> {
        self.workspace(slug).await.map(|_| ())
    }
}
