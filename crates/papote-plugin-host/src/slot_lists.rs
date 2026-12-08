//! The host's side of `slot.list` and `slot.changed` (wiki: Dashboard plugin, How the
//! dashboard learns the list). The rules are the core's ([`papote_core::plugin::slot_list`]):
//! the host gathers what they read (the plugins added to the workspace, in the order added,
//! their settings, which `when.workspaceHas` paths exist, which have failed) and tells the
//! owners of view slots when their list may have changed.
//!
//! **When `slot.changed` is sent:** a plugin added to, removed from or reordered in the
//! workspace (any plugin: `plugins` names them all; to every owner), a contributor's grant
//! changed, a plugin that fails or leaves the failed state (a restart, a reset), a
//! contributor's settings changed (`when.setting`), the workspace's folder changed
//! (`when.workspaceHas`), a plugin reloaded (to every owner: its entries and name may differ).
//! The answer's `notAdded` names the valid plugins of the catalogue not added to the workspace. It goes to each owner added to the workspace whose process runs and
//! one of whose view slots the changed plugin fills, once per slot; an owner not running asks
//! `slot.list` when it starts, so it is not told. Nothing is called: the notification is one
//! line on the owner's stdin, queued behind what it is doing.

use crate::host::{Inner, lock, running};
use crate::requests::Answer;
use crate::slot_calls::{added_manifests, existing_paths, manifest_of, settings_of, when_paths};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::slot_list::{
    Listed, SLOT_CHANGED, SlotChangedParams, filled_by, list, name_not_added,
};
use papote_core::plugin::slot_plan::Contributor;
use papote_core::plugin::view::PluginState;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Weak;

/// Answers `caller`'s `slot.list` `params` in `ws`, with the host `inner` (gone: refused).
pub(crate) async fn slot_list(
    inner: Weak<Inner>,
    ws: WorkspaceSlug,
    caller: String,
    params: Value,
) -> Answer {
    let inner = inner
        .upgrade()
        .ok_or_else(|| (-32001, "the core is stopping".to_owned()))?;
    let Some(owner) = manifest_of(&inner, &caller) else {
        return Err((-32001, format!("plugin {caller} is not found")));
    };
    let slot = params
        .get("slot")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let added = added_manifests(&inner, &ws);
    inner.fill_settings(&ws, &added).await;
    let settings = settings_of(&inner, &ws, &added);
    let failures: Vec<Option<String>> = added.iter().map(|m| failure_of(&inner, &ws, m)).collect();
    let folder = lock(&inner.folders).get(&ws).cloned();
    let existing = existing_paths(folder, when_paths(&added, slot)).await;
    let has = |p: &str| existing.contains(p);
    let listed: Vec<Listed<'_>> = added
        .iter()
        .zip(&settings)
        .zip(&failures)
        .map(|((manifest, settings), failure)| Listed {
            contributor: Contributor {
                manifest,
                settings,
                workspace_has: &has,
            },
            failure: failure.as_deref(),
        })
        .collect();
    let mut answered =
        list(&owner, params, &listed).map_err(|e| (i64::from(e.code()), e.to_string()))?;
    let catalog = inner.catalog();
    name_not_added(
        &mut answered,
        catalog
            .entries
            .iter()
            .filter_map(|e| e.manifest.as_ref().ok()),
    );
    serde_json::to_value(answered).map_err(|e| (-32603, e.to_string()))
}

/// The error of `m` in `ws` when its process has failed; `None` otherwise (never started,
/// idle, running, no backend).
fn failure_of(inner: &Inner, ws: &WorkspaceSlug, m: &Manifest) -> Option<String> {
    let slot = inner.existing(ws, m.id.as_str())?;
    let st = lock(&slot.state);
    (st.phase == PluginState::Failed).then(|| {
        st.error
            .clone()
            .unwrap_or_else(|| format!("{} failed", m.id))
    })
}

impl Inner {
    /// Tells the running owners of the view slots that the plugins `changed` fill, in `ws`,
    /// that their list may have changed: `slot.changed` `{ slot }`, once per slot. A plugin
    /// is not told about itself.
    pub(crate) fn tell_slot_owners(&self, ws: &WorkspaceSlug, changed: &[&str]) {
        let changed: Vec<Manifest> = changed
            .iter()
            .filter_map(|id| manifest_of(self, id))
            .collect();
        if changed.is_empty() {
            return;
        }
        for owner in self.added_manifests(ws) {
            if !owner.offer.values().any(|o| o.is_listed()) {
                continue;
            }
            let slots: BTreeSet<String> = changed
                .iter()
                .filter(|c| c.id != owner.id)
                .flat_map(|c| filled_by(&owner, c))
                .collect();
            if slots.is_empty() {
                continue;
            }
            self.tell_owner(ws, &owner, slots);
        }
    }

    /// Tells every running owner of a view slot in `ws` that its list may have changed, once
    /// per view slot: the plugins added changed, which `slot.list`'s `plugins` names whether
    /// they lend to the slot or not.
    pub(crate) fn tell_every_slot_owner(&self, ws: &WorkspaceSlug) {
        for owner in self.added_manifests(ws) {
            let slots: BTreeSet<String> = owner
                .offer
                .iter()
                .filter(|(_, offer)| offer.is_listed())
                .map(|(name, _)| format!("{}.{name}", owner.id))
                .collect();
            if !slots.is_empty() {
                self.tell_owner(ws, &owner, slots);
            }
        }
    }

    /// Sends `owner`'s running process `slot.changed` for each of `slots`; nothing when it
    /// does not run, since it asks when it starts.
    fn tell_owner(&self, ws: &WorkspaceSlug, owner: &Manifest, slots: BTreeSet<String>) {
        let Some(client) = self
            .existing(ws, owner.id.as_str())
            .and_then(|s| running(&s))
        else {
            return;
        };
        for slot in slots {
            match serde_json::to_value(SlotChangedParams { slot }) {
                Ok(params) => client.notify(SLOT_CHANGED, params),
                Err(e) => eprintln!("papote-server: slot.changed not sent: {e}"),
            }
        }
    }
}
