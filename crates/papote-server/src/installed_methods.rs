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
use std::sync::{Arc, OnceLock, Weak};
use ts_rs::TS;

/// The ids of the valid plugins the catalogue reads from local folders, as it holds them now
/// (a saved folder added or taken out while Papote runs included): those shadow an installed
/// plugin. Read from the host once [`LocalIds::bind`] tied it; none before.
#[derive(Clone, Default)]
pub struct LocalIds(Arc<OnceLock<Weak<papote_plugin_host::Host>>>);

impl LocalIds {
    /// The ids now ([`papote_plugin_host::Catalog::local_ids`] of the host's catalogue).
    pub fn now(&self) -> BTreeSet<String> {
        (self.0.get().and_then(Weak::upgrade))
            .map(|host| host.catalog().local_ids())
            .unwrap_or_default()
    }

    /// Reads them from `host` from now on, weakly: the host outlives every reader. Once.
    pub fn bind(&self, host: &Arc<papote_plugin_host::Host>) {
        let _ = self.0.set(Arc::downgrade(host));
    }
}

impl std::fmt::Debug for LocalIds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("LocalIds").field(&self.now()).finish()
    }
}

/// The installed store the server loaded its catalogue from, and the ids its local folders
/// hold now: those shadow an installed plugin.
#[derive(Debug, Clone)]
pub struct InstalledPlugins {
    /// `<app data>/plugins/`.
    pub store: Arc<InstalledStore>,
    /// The ids local folders hold, live; the server binds it to its host when it starts.
    pub local: LocalIds,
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
        let local = installed.local.now();
        let plugins = (loaded.index.plugins.into_iter())
            .map(|(id, p)| InstalledEntry {
                shadowed: local.contains(id.as_str()),
                id,
                active: p.active,
                previous: p.previous,
                versions: p.versions,
            })
            .collect();
        to_json(&PluginInstalled { plugins })
    }
}
