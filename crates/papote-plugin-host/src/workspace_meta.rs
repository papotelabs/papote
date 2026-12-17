//! The workspace a plugin runs in, told in `_meta` (wiki: Agent protocol › Context on every
//! tool call; Plugin runtime › Protocol), so a plugin need not guess it from its environment:
//! - on every `tools/call`, `"papote/workspace": { slug, name }` ([`tool_meta`]), its folder
//!   being `"papote/workspaceFolder"` there ([`crate::calls::WORKSPACE_FOLDER_META`]);
//! - on `initialize`, beside `papote/settings`, `"papote/workspace": { slug, name, folder? }`
//!   (`folder` absolute, left out when the workspace has none) and `"papote/folders": { data,
//!   cache? }` ([`Inner::initialize_meta`]).
//!
//! **The folders.** A native backend is given the absolute paths of its `${data}` and `${cache}`
//! for this workspace, as the host computes them for grants (`<app data>/plugin-data/<ws>/<id>`
//! and `plugin-cache`); the host does not make them, the backend does when it writes. A wasm
//! component is given them as it sees them: `/data`, always pre-opened by the runner, and
//! `/cache` only when its grant names the `${cache}` root itself, since otherwise it has no
//! such folder. A host without the app's data folder (tests, tools) sends no `papote/folders`.
//!
//! **The name** is the workspace's as the core knows it ([`crate::Host::set_conversations`]),
//! else its slug; read at each call, and at each start for `initialize` (a rename reaches a
//! running plugin at its next call, its `initialize` only after a restart).

use crate::host::{Inner, Slot, lock};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::manifest::BackendKind;
use serde_json::{Map, Value, json};

/// Key of the workspace (`{ slug, name }`, and `folder` on `initialize`) in `_meta`.
pub const WORKSPACE_META: &str = "papote/workspace";

/// Key of the plugin's own folders (`{ data, cache }`) in `initialize`'s `_meta`.
pub const FOLDERS_META: &str = "papote/folders";

/// The folders of a wasm component, as it sees them.
const GUEST_DATA: &str = "/data";
const GUEST_CACHE: &str = "/cache";

/// The value of [`WORKSPACE_META`] on a `tools/call`.
pub(crate) fn tool_meta(ws: &WorkspaceSlug, name: &str) -> Value {
    json!({ "slug": ws.as_str(), "name": name })
}

/// Adds `meta`'s keys to the `_meta` of `params`, made when it has none.
pub(crate) fn extend(params: &mut Value, meta: Map<String, Value>) {
    let Some(object) = params.as_object_mut() else {
        return;
    };
    let entry = object.entry("_meta").or_insert_with(|| json!({}));
    if let Some(existing) = entry.as_object_mut() {
        existing.extend(meta);
    }
}

impl Inner {
    /// The [`WORKSPACE_META`] and [`FOLDERS_META`] of `slot`'s `initialize`.
    pub(crate) async fn initialize_meta(&self, slot: &Slot) -> Map<String, Value> {
        let name = self.workspace_name(&slot.ws).await;
        let mut workspace = json!({ "slug": slot.ws.as_str(), "name": name });
        if let Some(folder) = lock(&self.folders).get(&slot.ws) {
            workspace["folder"] = folder.display().to_string().into();
        }
        let mut meta = Map::new();
        meta.insert(WORKSPACE_META.into(), workspace);
        if let Some(folders) = self.folders_meta(slot) {
            meta.insert(FOLDERS_META.into(), folders);
        }
        meta
    }

    /// `{ data, cache? }` for `slot`'s backend (module doc); `None` without the app's data
    /// folder, or for a slot without a backend.
    fn folders_meta(&self, slot: &Slot) -> Option<Value> {
        let sandbox = self.sandbox.as_ref()?;
        let id = slot.manifest.id.as_str();
        match slot.manifest.backend.as_ref()?.kind() {
            BackendKind::Native => Some(json!({
                "data": sandbox.data_dir(&slot.ws, id).display().to_string(),
                "cache": sandbox.cache_dir(&slot.ws, id).display().to_string(),
            })),
            BackendKind::Wasm => {
                let files = self.widened_grant(&slot.ws, id)?.permissions.files;
                let cache = files
                    .read
                    .iter()
                    .chain(&files.write)
                    .chain(&files.cache)
                    .any(|root| root.trim_end_matches('/') == "${cache}");
                let mut folders = json!({ "data": GUEST_DATA });
                if cache {
                    folders["cache"] = GUEST_CACHE.into();
                }
                Some(folders)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meta_is_added_beside_what_is_there() {
        let mut params = json!({ "protocolVersion": "x", "_meta": { "papote/settings": {} } });
        let mut meta = Map::new();
        meta.insert(
            WORKSPACE_META.into(),
            json!({ "slug": "dev", "name": "Dev" }),
        );
        extend(&mut params, meta.clone());
        assert_eq!(
            params["_meta"],
            json!({ "papote/settings": {}, "papote/workspace": { "slug": "dev", "name": "Dev" } })
        );
        let mut bare = json!({});
        extend(&mut bare, meta);
        assert_eq!(bare["_meta"]["papote/workspace"]["name"], "Dev");
        let ws = WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(
            tool_meta(&ws, "Dev"),
            json!({ "slug": "dev", "name": "Dev" })
        );
    }
}
