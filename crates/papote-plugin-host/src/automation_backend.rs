//! The host as the core's way to the backend of a plugin that lists automations
//! ([`AutomationBackend`], from [`Host::automation_backend`]; wiki: Automated notes › The host
//! capability and the server's methods, "To the plugin"):
//! - the request [`AUTOMATION_FINISHED`], sent when a run ended, the backend started when it
//!   is idle, under the handler timeout: the plugin writes the run's output and answers;
//! - the notification [`AUTOMATION_CHANGED`], sent to the running backend only: one that does
//!   not run asks the states when it starts, as for `slot.changed`;
//! - the request [`AUTOMATION_CURRENT`], sent right before a run is launched, the backend
//!   started when idle: what its file holds now for one key, so an edit not yet synced never
//!   runs the old prompt;
//! - a wake at the server's start, which starts an idle backend so it lists its automations
//!   for the scheduler without a view having opened.
//!
//! Neither checks the `automation` grant: a run that ended while the grant was taken back
//! still has its end told, and a plugin that never synced is never sent either.

use crate::host::{Host, Inner, running};
use crate::lifecycle::InUse;
use async_trait::async_trait;
use papote_core::automation::{
    AUTOMATION_CHANGED, AUTOMATION_CURRENT, AUTOMATION_FINISHED, AutomationBackend,
};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::names::PluginId;
use serde_json::Value;
use std::sync::{Arc, Weak};

/// The host, held weakly: the core's automations are bound to the host
/// ([`Host::set_automations`]) and reach plugins through it, and the two must not keep each
/// other alive.
struct Backend(Weak<Inner>);

impl Host {
    /// The way to the plugins' backends for the core's automations. Once the host is gone,
    /// nothing is sent.
    pub fn automation_backend(&self) -> Arc<dyn AutomationBackend> {
        Arc::new(Backend(Arc::downgrade(&self.inner)))
    }
}

#[async_trait]
impl AutomationBackend for Backend {
    async fn finished(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        params: Value,
    ) -> Result<Value, String> {
        let inner = self.0.upgrade().ok_or("the core is stopping")?;
        let slot = inner.slot(ws, plugin.as_str()).map_err(|e| e.to_string())?;
        let _in_use = InUse::of(&slot);
        let client = inner
            .ensure_running(&slot)
            .await
            .map_err(|e| e.to_string())?;
        client
            .call(AUTOMATION_FINISHED, params, inner.timeouts.handler)
            .await
            .map_err(|e| e.to_string())
    }

    /// Asks the backend, started when idle, under the handler timeout, what its file holds
    /// now for `key`: its whole answer, `{ automation: <entry> | null }`, which the core reads
    /// as untrusted.
    async fn current(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        key: &str,
    ) -> Result<Value, String> {
        let inner = self.0.upgrade().ok_or("the core is stopping")?;
        let slot = inner.slot(ws, plugin.as_str()).map_err(|e| e.to_string())?;
        let _in_use = InUse::of(&slot);
        let client = inner
            .ensure_running(&slot)
            .await
            .map_err(|e| e.to_string())?;
        let params = serde_json::json!({ "key": key });
        client
            .call(AUTOMATION_CURRENT, params, inner.timeouts.handler)
            .await
            .map_err(|e| e.to_string())
    }

    /// Starts the backend when it is idle; one already running is left alone. It lists its
    /// automations itself once started, if its grant lets it.
    async fn wake(&self, ws: &WorkspaceSlug, plugin: &PluginId) -> Result<(), String> {
        let inner = self.0.upgrade().ok_or("the core is stopping")?;
        let slot = inner.slot(ws, plugin.as_str()).map_err(|e| e.to_string())?;
        let _in_use = InUse::of(&slot);
        let started = inner.ensure_running(&slot).await;
        started.map(|_| ()).map_err(|e| e.to_string())
    }

    fn changed(&self, ws: &WorkspaceSlug, plugin: &PluginId, params: Value) {
        let slot = self
            .0
            .upgrade()
            .and_then(|inner| inner.existing(ws, plugin.as_str()));
        if let Some(client) = slot.and_then(|slot| running(&slot)) {
            client.notify(AUTOMATION_CHANGED, params);
        }
    }
}
