//! The host's side of `slot.call` (wiki: Plugin runtime, Calling the contributors of a slot):
//! it gathers what the core's rules read (the plugins added to the workspace, in the order
//! added, their settings, which `when.workspaceHas` paths exist) and calls each contributor's
//! handler on its backend, started on demand. The rules are the core's
//! ([`papote_core::plugin::slot_call`]).
//!
//! **Time:** each contributor's call has the handler timeout (15 s), and the whole `slot.call`
//! ends within [`DEADLINE_SHARE`] of that timeout from the request (10 s): a contributor still
//! running then is a `-32005` timeout in the answer, a chain stops there. The owner is itself
//! inside a call bounded by the handler timeout (a handler of the shell's), so the rest is
//! left for it to use the answer and reply before its own caller gives up.

use crate::host::{Inner, lock};
use crate::requests::Answer;
use async_trait::async_trait;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginError;
use papote_core::plugin::manifest::Manifest;
use papote_core::plugin::names::{PluginId, check_relative_path};
use papote_core::plugin::slot_call::{SlotCaller, answer};
use papote_core::plugin::slot_plan::Contributor;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use tokio::time::Instant;

/// The share of the handler timeout a whole `slot.call` may take, as a fraction (2/3).
const DEADLINE_SHARE: (u32, u32) = (2, 3);

/// Calls contributors' handlers in one workspace until `deadline`.
struct Calls {
    inner: Arc<Inner>,
    ws: WorkspaceSlug,
    deadline: Instant,
}

#[async_trait]
impl SlotCaller for Calls {
    async fn call(
        &self,
        plugin: &PluginId,
        handler: &str,
        params: Value,
    ) -> Result<Value, PluginError> {
        let calling = async {
            let slot = self.inner.slot(&self.ws, plugin.as_str())?;
            let _in_use = crate::lifecycle::InUse::of(&slot);
            let client = self.inner.ensure_running(&slot).await?;
            client
                .call(handler, params, self.inner.timeouts.handler)
                .await
        };
        tokio::time::timeout_at(self.deadline, calling)
            .await
            .unwrap_or_else(|_| {
                Err(PluginError::Timeout(format!(
                    "{plugin} did not answer before the slot call's time ran out"
                )))
            })
    }
}

/// Answers `caller`'s `slot.call` `params` in `ws`, with the host `inner` (gone: refused).
pub(crate) async fn slot_call(
    inner: Weak<Inner>,
    ws: WorkspaceSlug,
    caller: String,
    params: Value,
) -> Answer {
    let inner = inner
        .upgrade()
        .ok_or_else(|| (-32001, "the core is stopping".to_owned()))?;
    let deadline = Instant::now() + inner.timeouts.handler * DEADLINE_SHARE.0 / DEADLINE_SHARE.1;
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
    let folder = lock(&inner.folders).get(&ws).cloned();
    let existing = existing_paths(folder, when_paths(&added, slot)).await;
    let has = |p: &str| existing.contains(p);
    let contributors: Vec<Contributor<'_>> = added
        .iter()
        .zip(&settings)
        .map(|(manifest, settings)| Contributor {
            manifest,
            settings,
            workspace_has: &has,
        })
        .collect();
    let calls = Calls {
        inner: inner.clone(),
        ws: ws.clone(),
        deadline,
    };
    let answered = answer(&ws, &owner, params, &contributors, &calls)
        .await
        .map_err(|e| (i64::from(e.code()), e.to_string()))?;
    serde_json::to_value(answered).map_err(|e| (-32603, e.to_string()))
}

pub(crate) fn manifest_of(inner: &Inner, key: &str) -> Option<Manifest> {
    inner.entry(key)?.manifest.as_ref().ok().cloned()
}

/// The manifests of the plugins added to `ws`, in the order added; one no longer found,
/// refused, or whose grant is held back ([`Inner::grant_in`]) contributes nothing.
pub(crate) fn added_manifests(inner: &Inner, ws: &WorkspaceSlug) -> Vec<Manifest> {
    let grants = inner.in_force_in(&lock(&inner.added), ws);
    grants
        .iter()
        .filter_map(|g| manifest_of(inner, g.plugin.as_str()))
        .collect()
}

/// The resolved settings of each of `added` in `ws`, for `when.setting`; empty when unknown.
pub(crate) fn settings_of(
    inner: &Inner,
    ws: &WorkspaceSlug,
    added: &[Manifest],
) -> Vec<Map<String, Value>> {
    added
        .iter()
        .map(|m| match inner.settings_answer(ws, m.id.as_str()) {
            Some(Value::Object(values)) => values,
            _ => Map::new(),
        })
        .collect()
}

/// The `when.workspaceHas` paths the contributions to `slot` name, as written.
pub(crate) fn when_paths(added: &[Manifest], slot: &str) -> BTreeSet<String> {
    added
        .iter()
        .filter_map(|m| m.contribute.other.get(slot))
        .flatten()
        .filter_map(|e| e.pointer("/when/workspaceHas")?.as_array())
        .flatten()
        .filter_map(Value::as_str)
        .filter(|p| check_relative_path(p.strip_suffix('/').unwrap_or(p)).is_ok())
        .map(str::to_owned)
        .collect()
}

/// Those of `paths` that exist under `folder` (a trailing `/` asks for a folder); none
/// without a folder. Read off the async threads.
pub(crate) async fn existing_paths(
    folder: Option<PathBuf>,
    paths: BTreeSet<String>,
) -> BTreeSet<String> {
    let Some(folder) = folder else {
        return BTreeSet::new();
    };
    if paths.is_empty() {
        return paths;
    }
    tokio::task::spawn_blocking(move || {
        paths
            .into_iter()
            .filter(|p| crate::added::path_exists(&folder, p))
            .collect()
    })
    .await
    .unwrap_or_default()
}
