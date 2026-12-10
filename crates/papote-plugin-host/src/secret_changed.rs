//! `secret.changed` (wiki: Secrets; Plugin runtime › Protocol): when the person sets or clears
//! a plugin's secret through `secrets.set` / `secrets.clear`, each running process of that
//! plugin whose grant in its workspace declares the secret is sent the notification
//! `secret.changed { id, set }`, never the value, so a native backend that read it drops or
//! reads it again. A wasm plugin's runner hands it to the component like every core message
//! but `grant.update`. Nothing starts: a process not running reads the secret at its next call.
//!
//! As built (2026-12-10): sent after the store took the change, so a `secret.read` that follows
//! finds it; the manifest's declaration was checked by the secret service, the grant's here.

use crate::host::{Inner, Slot, lock, running};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::secrets::{SECRET_CHANGED, SecretChangedParams};
use std::sync::Arc;

impl Inner {
    /// Tells `plugin`'s running processes, in every workspace whose grant declares `id`, that
    /// the secret was set (`set`) or cleared.
    pub(crate) fn secret_changed(&self, plugin: &PluginId, id: &str, set: bool) {
        let params = SecretChangedParams {
            id: id.to_owned(),
            set,
        };
        let params = match serde_json::to_value(&params) {
            Ok(params) => params,
            Err(e) => {
                eprintln!("papote-server: {SECRET_CHANGED} not sent: {e}");
                return;
            }
        };
        // Collected first: `added` is never locked while `slots` is held by this path.
        let slots: Vec<Arc<Slot>> = lock(&self.slots)
            .iter()
            .filter(|((_, key), _)| key == plugin.as_str())
            .map(|(_, slot)| slot.clone())
            .collect();
        for slot in slots {
            if !self
                .granted_secrets(&slot.ws, plugin.as_str())
                .iter()
                .any(|d| d == id)
            {
                continue;
            }
            if let Some(client) = running(&slot) {
                client.notify(SECRET_CHANGED, params.clone());
            }
        }
    }
}
