//! The `remoteMarketplace` gate of the source methods (Settings › Experimental): the flag
//! turns off only what fetches from the network (decided 2026-11-26, widened 2026-11-27). A
//! saved **local folder** is not a TUF repository, and an **offline-export** source (a remote
//! repository copied to a folder) is read through the filesystem transport only
//! (`Address::Folder`): neither touches the network, so neither waits on the flag. Every other
//! kind (the Papote catalogue, company-copy and the rest, all https) is gated; see
//! [`usable_while_off`].
//!
//! **While off**, per method:
//! - `plugin.sources`: answers, listing only the folder-backed sources
//!   ([`App::sources_list`] filters).
//! - `plugin.sourceProbe`, `plugin.sourceAdd`: of `kind: "local-folder"` or `"offline-export"`
//!   only.
//! - `plugin.sourceUpdate`, `plugin.sourceRemove`, `plugin.sourcePlan`, `plugin.sourceCheck`
//!   with an `id`, `plugin.sourceReload` and `plugin.remoteLogo`: when the source named is a
//!   saved folder-backed one (an id saved nowhere goes on, to the method's own
//!   `unknown-source`).
//! - `plugin.sourceMove`: when the source moved, and the one it goes before if named, are.
//! - `plugin.remoteList`: answers the plugins of the offline-export sources only (a local
//!   folder has no index); network sources' plugins are left out
//!   ([`crate::remote_read::read_listing`]).
//! - `plugin.sourceCheck` without an `id` (Check now over every source) and
//!   `plugin.updateSettings`: refused, unless `updates` is on (below). The start/daily
//!   schedule waits for one of the two flags, and while both are off a
//!   check job while off reads only the one folder-backed source it is named for
//!   ([`crate::source_checks::CheckJob::run`]).
//! - **Plugin updates** need only `updates`
//!   ([`papote_core::experimental::ExperimentalFlags::plugin_updates`]): while it is on,
//!   `plugin.sourceCheck` (with or without an `id`), `plugin.updateSettings` and
//!   `plugin.sourcePlan` of a plugin already installed go through, and the schedule checks
//!   every enabled source ([`crate::source_checks`]). Browsing, adding a source and
//!   installing a plugin not installed yet stay behind `remoteMarketplace`.
//!
//! A refusal is `-32008` with [`crate::error_data::FeatureDisabledData`], as before.

use crate::experimental_methods::feature_disabled;
use crate::methods::App;
use crate::remote_read::installed_now;
use crate::rpc::RpcError;
use papote_core::experimental::ExperimentalFlag;
use papote_core::plugin::sources::SourceKind;
use serde_json::Value;

/// Whether a source of `kind` stays usable while `remoteMarketplace` is off: those that read
/// a folder, never the network. Adding a kind here is a promise that reading it does no
/// network IO.
pub(crate) fn usable_while_off(kind: SourceKind) -> bool {
    matches!(kind, SourceKind::LocalFolder | SourceKind::OfflineExport)
}

/// The ids a call of `method` names, for the gate; `None` for a method that is refused whole
/// while off (or a kind-checked one).
fn named_ids<'a>(method: &str, params: &'a Value) -> Option<Vec<&'a str>> {
    let field = |name: &str| params.get(name).and_then(Value::as_str);
    let ids = match method {
        "plugin.sourceUpdate" | "plugin.sourceRemove" => vec![field("id")?],
        "plugin.sourceCheck" | "plugin.sourceReload" => vec![field("id")?],
        "plugin.sourcePlan" | "plugin.remoteLogo" => vec![field("source")?],
        "plugin.sourceMove" => std::iter::once(field("id")?)
            .chain(field("before"))
            .collect(),
        _ => return None,
    };
    Some(ids)
}

impl App {
    /// `Ok` when `remoteMarketplace` is on, or when the call of `method` touches only
    /// folder-backed sources (see the module); the `-32008` refusal otherwise.
    pub(crate) async fn require_source_gate(
        &self,
        method: &str,
        params: &Value,
    ) -> Result<(), RpcError> {
        let flags = self.experimental.now();
        if flags.remote_marketplace {
            return Ok(());
        }
        if flags.plugin_updates() && self.serves_plugin_updates(method, params).await? {
            return Ok(());
        }
        let refused = || Err(feature_disabled(ExperimentalFlag::RemoteMarketplace));
        match method {
            "plugin.sources" => return Ok(()),
            "plugin.sourceProbe" | "plugin.sourceAdd" => {
                let kind = params.get("kind").cloned().map(serde_json::from_value);
                return match kind {
                    Some(Ok(kind)) if usable_while_off(kind) => Ok(()),
                    _ => refused(),
                };
            }
            _ => {}
        }
        let Some(ids) = named_ids(method, params) else {
            return refused();
        };
        // Without an app data folder the method answers its own error.
        let Some(sources) = self.sources.clone() else {
            return Ok(());
        };
        let store = sources.store.clone();
        let read = tokio::task::spawn_blocking(move || store.read())
            .await
            .map_err(|e| RpcError::new(crate::rpc::codes::INTERNAL, e.to_string()))?;
        let remote = ids
            .iter()
            .any(|id| read.file.get(id).is_some_and(|s| !usable_while_off(s.kind)));
        match remote {
            true => refused(),
            false => Ok(()),
        }
    }

    /// Whether the call of `method` is part of plugin updates, which `updates` alone lets
    /// through: Check now (over every source or one), the update settings, and the plan of a
    /// plugin already installed (the **Update** button; installing a new plugin from a source
    /// stays behind `remoteMarketplace`).
    async fn serves_plugin_updates(&self, method: &str, params: &Value) -> Result<bool, RpcError> {
        match method {
            "plugin.sourceCheck" | "plugin.updateSettings" => Ok(true),
            "plugin.sourcePlan" => {
                let Some(plugin) = params.get("plugin").and_then(Value::as_str) else {
                    return Ok(false);
                };
                let (index, _) = installed_now(self.installed.as_ref()).await?;
                Ok(index.get(plugin).is_some())
            }
            _ => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_ids_named_are_those_each_method_touches() {
        let move_params = json!({ "id": "dev", "before": "acme" });
        assert_eq!(
            named_ids("plugin.sourceMove", &move_params),
            Some(vec!["dev", "acme"])
        );
        let to_end = json!({ "id": "dev" });
        assert_eq!(named_ids("plugin.sourceMove", &to_end), Some(vec!["dev"]));
        let plan = json!({ "source": "dev", "plugin": "notes" });
        assert_eq!(named_ids("plugin.sourcePlan", &plan), Some(vec!["dev"]));
        let logo = json!({ "source": "acme", "plugin": "notes", "version": "1.0.0" });
        assert_eq!(named_ids("plugin.remoteLogo", &logo), Some(vec!["acme"]));
        assert!(usable_while_off(SourceKind::OfflineExport));
        assert!(!usable_while_off(SourceKind::PapoteCatalogue));
        // Check now over every source names none: refused whole.
        assert_eq!(named_ids("plugin.sourceCheck", &json!({})), None);
        assert_eq!(named_ids("plugin.updateSettings", &json!({})), None);
    }
}
