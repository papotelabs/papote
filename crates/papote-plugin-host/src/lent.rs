//! A running runner learns what the person allowed (wiki: Plugin sandbox › Refusals and the
//! card: "Network, program and secret grants apply at once").
//!
//! Two things widen what a wasm plugin may reach while it runs: an **Always allow** changes its
//! recorded grant ([`PluginHost::set_added`]), and an **Allow once** lends a host, a program or
//! a secret for a turn ([`PluginHost::set_allowed_once`]). Either way the host sends the
//! running runner one [`GRANT_UPDATE`] with the grant widened by what is lent, and the
//! `secret.read` answers follow it. A start, until the turn ends, uses the widened grant too
//! ([`Inner::widened_grant`]). File roots are not sent: they apply at the next start.
//!
//! The programs a runner starts keep the proxy credential of its start, scoped to the network
//! granted then; a host allowed since reaches them at the plugin's next start.
//!
//! [`PluginHost::set_added`]: papote_core::plugin::PluginHost::set_added
//! [`PluginHost::set_allowed_once`]: papote_core::plugin::PluginHost::set_allowed_once

use crate::host::{Inner, Slot, lock};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::live_grant::{Allowances, GRANT_UPDATE, LiveGrant};
use papote_core::plugin::manifest::BackendKind;
use papote_core::plugin::names::PluginId;

impl Inner {
    /// Sets what is lent `plugin` in `ws` and tells its running runner.
    pub(crate) fn set_lent(&self, ws: &WorkspaceSlug, plugin: &PluginId, lent: Allowances) {
        {
            let mut map = lock(&self.lent);
            let key = (ws.clone(), plugin.to_string());
            if lent.is_empty() {
                map.remove(&key);
            } else {
                map.insert(key, lent);
            }
        }
        self.push_live(ws, plugin.as_str());
    }

    /// The grant of `plugin` in `ws` widened by what is lent there, `None` when not added: what
    /// a runner starts with, and what a running one is sent.
    pub(crate) fn widened_grant(&self, ws: &WorkspaceSlug, plugin: &str) -> Option<PluginGrant> {
        let grant = {
            let added = lock(&self.added);
            self.grant_in(&added, ws, plugin).cloned()?
        };
        let lent = lock(&self.lent)
            .get(&(ws.clone(), plugin.to_owned()))
            .cloned()
            .unwrap_or_default();
        Some(grant.widened(&lent))
    }

    /// Sends `plugin`'s running runner in `ws` what it may reach now, and answers its secret
    /// reads from it. Nothing for a plugin not running, or not a wasm one.
    pub(crate) fn push_live(&self, ws: &WorkspaceSlug, plugin: &str) {
        let Some(slot) = self.existing(ws, plugin) else {
            return;
        };
        let wasm = slot.manifest.backend.as_ref().map(|b| b.kind()) == Some(BackendKind::Wasm);
        let Some(grant) = self.widened_grant(ws, plugin).filter(|_| wasm) else {
            return;
        };
        let live = match LiveGrant::of(&grant) {
            Ok(live) => live,
            Err(e) => {
                eprintln!("papote-server: plugin {plugin} in {ws}: grant update not sent: {e}");
                return;
            }
        };
        set_declared(&slot, &live);
        let client = lock(&slot.state).client.clone();
        let Some(client) = client else { return };
        match serde_json::to_value(&live) {
            Ok(params) => client.notify(GRANT_UPDATE, params),
            Err(e) => eprintln!("papote-server: plugin {plugin} in {ws}: {e}"),
        }
    }
}

/// The secrets `slot`'s runner is answered for, from `live`.
pub(crate) fn set_declared(slot: &Slot, live: &LiveGrant) {
    *lock(&slot.declared) = live.secrets.clone();
}
