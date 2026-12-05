//! `plugin.installed`: what is installed under `<app data>/plugins/` (wiki: Updates and
//! distribution › Installed plugins), each plugin with its active version, the one kept for
//! Undo, each version's origin, checksum and date, and whether a local folder's plugin of the
//! same id shadows it. Instance-wide: no workspace. Installing, Undo and removal from disk are
//! [`crate::install_methods`].

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::plugin::install::{InstalledEntry, PluginInstalled};
use papote_plugin_host::InstalledStore;
use papote_plugin_host::installed::Incoming;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;
use ts_rs::TS;

/// The installed store the server loaded its catalogue from, and the ids its local folders
/// gave (fixed at start, as the catalogue is): those shadow an installed plugin.
#[derive(Debug, Clone)]
pub struct InstalledPlugins {
    /// `<app data>/plugins/`.
    pub store: Arc<InstalledStore>,
    /// [`papote_plugin_host::Catalog::local_ids`] of the catalogue loaded at start.
    pub local: BTreeSet<String>,
    /// Where `plugin.installPlan` reads a folder or a zip into a candidate:
    /// `<app data>/plugin-incoming`, swept at start.
    pub incoming: Arc<Incoming>,
}

/// `plugin.installed` params: none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginInstalledParams {}

impl App {
    /// `plugin.installed`: the record, read again (repaired if it must be). Empty when the
    /// server has no installed store (tests).
    pub(crate) async fn plugin_installed(&self, params: Value) -> Result<Value, RpcError> {
        let _: PluginInstalledParams = parse_params(params)?;
        let Some(installed) = self.installed.clone() else {
            return to_json(&PluginInstalled {
                plugins: Vec::new(),
            });
        };
        let store = installed.store.clone();
        let loaded = tokio::task::spawn_blocking(move || store.load())
            .await
            .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
        for w in &loaded.warnings {
            eprintln!("papote-server: installed plugins: {w}");
        }
        let plugins = (loaded.index.plugins.into_iter())
            .map(|(id, p)| InstalledEntry {
                shadowed: installed.local.contains(id.as_str()),
                id,
                active: p.active,
                previous: p.previous,
                versions: p.versions,
            })
            .collect();
        to_json(&PluginInstalled { plugins })
    }
}
