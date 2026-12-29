//! A plugin backend's background activities: three notifications it sends Papote (a wasm
//! component through `host.notify`, a native backend as a line on its stdout), under a name of
//! its own choosing, its `id`:
//!
//! - `background.begin` `{ "id", "label", "detail"?, "estimate"?, "progress"? }`: begins the
//!   activity `id`; one of the same `id` still running is replaced. `estimate` is
//!   `{ "remainingMs": n }` or `{ "endAt": <ms since the epoch> }`, `progress` from 0 to 1.
//! - `background.update` `{ "id", "label"?, "detail"?, "estimate"?, "progress"? }`: changes it;
//!   a field absent is left as it is, `null` clears the detail, the estimate or the progress.
//! - `background.end` `{ "id" }`: ends it.
//!
//! Notifications, so nothing is answered: a begin refused (a cap, no label) is logged by the
//! host, and an update or end of an `id` not running is dropped. The source and the workspace
//! are never the plugin's to say: the host fills them from the process the line came from, and
//! ends that process's activities when it stops ([`super::BackgroundOwner::PluginProcess`]).
//!
//! The runner sends [`BACKGROUND_RESET`] itself when it starts the component again (a timeout,
//! a trap): the instance that would have ended them is gone.

pub use super::wire::{BACKGROUND_BEGIN, BACKGROUND_END, BACKGROUND_UPDATE};
use super::{
    BackgroundBegin, BackgroundError, BackgroundEstimate, BackgroundOwner, BackgroundRegistry,
    BackgroundSource, BackgroundUpdate,
};
use crate::ids::WorkspaceSlug;
use crate::plugin::names::PluginId;
use serde::Deserialize;
use serde_json::Value;

/// Ends every activity of the plugin's process: `{}`. Sent by the runner when its component is
/// started again; a backend may send it too.
pub const BACKGROUND_RESET: &str = "background.reset";

/// The prefix of the family.
pub const BACKGROUND_PREFIX: &str = "background.";

/// The longest `id` a plugin gives an activity, in bytes.
pub const MAX_KEY: usize = 64;

#[derive(Deserialize)]
struct BeginParams {
    id: String,
    label: String,
    #[serde(default)]
    detail: Option<String>,
    #[serde(default)]
    estimate: Option<BackgroundEstimate>,
    #[serde(default)]
    progress: Option<f64>,
}

#[derive(Deserialize)]
struct UpdateParams {
    id: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default, deserialize_with = "crate::present::deserialize")]
    detail: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::present::deserialize")]
    estimate: Option<Option<BackgroundEstimate>>,
    #[serde(default, deserialize_with = "crate::present::deserialize")]
    progress: Option<Option<f64>>,
}

#[derive(Deserialize)]
struct EndParams {
    id: String,
}

/// One notification of the family, read and checked.
#[derive(Debug, Clone, PartialEq)]
pub enum PluginBackground {
    /// `background.begin`.
    Begin {
        /// The plugin's name for it.
        key: String,
        /// What to begin, its source and workspace the host's.
        begin: BackgroundBegin,
    },
    /// `background.update`.
    Update {
        /// The plugin's name for it.
        key: String,
        /// What to change.
        update: BackgroundUpdate,
    },
    /// `background.end`.
    End {
        /// The plugin's name for it.
        key: String,
    },
    /// `background.reset`.
    Reset,
}

impl PluginBackground {
    /// Reads the notification `method` with `params` that `plugin` sent in `workspace`.
    /// `None` when `method` is not of the family; `Err` says why it is dropped.
    pub fn from_plugin(
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        method: &str,
        params: Value,
    ) -> Option<Result<Self, String>> {
        let read = match method {
            BACKGROUND_BEGIN => parse::<BeginParams>(params).and_then(|p| {
                let begin = BackgroundBegin {
                    source: BackgroundSource::plugin(plugin.clone()),
                    workspace: Some(workspace.clone()),
                    label: p.label,
                    detail: p.detail,
                    estimate: p.estimate,
                    progress: p.progress,
                };
                Ok(Self::Begin {
                    key: key(p.id)?,
                    begin,
                })
            }),
            BACKGROUND_UPDATE => parse::<UpdateParams>(params).and_then(|p| {
                let update = BackgroundUpdate {
                    label: p.label,
                    detail: p.detail,
                    estimate: p.estimate,
                    progress: p.progress,
                };
                Ok(Self::Update {
                    key: key(p.id)?,
                    update,
                })
            }),
            BACKGROUND_END => {
                parse::<EndParams>(params).and_then(|p| Ok(Self::End { key: key(p.id)? }))
            }
            BACKGROUND_RESET => Ok(Self::Reset),
            _ => return None,
        };
        Some(read)
    }

    /// Whether it adds to what the watchers receive (a begin, an update): what the host limits
    /// the rate of. An end or a reset only ever removes, and is never dropped.
    pub fn adds(&self) -> bool {
        matches!(self, Self::Begin { .. } | Self::Update { .. })
    }

    /// Does it in `registry`, for the process `owner`. An update or an end of a name not
    /// running is [`BackgroundError::NotFound`].
    pub fn apply(
        self,
        registry: &BackgroundRegistry,
        owner: &BackgroundOwner,
    ) -> Result<(), BackgroundError> {
        match self {
            Self::Begin { key, begin } => {
                registry.begin_keyed(owner.clone(), &key, begin).map(|_| ())
            }
            Self::Update { key, update } => registry.update_keyed(owner, &key, update),
            Self::End { key } => registry
                .end_keyed(owner, &key)
                .then_some(())
                .ok_or(BackgroundError::NotFound),
            Self::Reset => {
                registry.end_owner(owner);
                Ok(())
            }
        }
    }
}

fn parse<T: serde::de::DeserializeOwned>(params: Value) -> Result<T, String> {
    serde_json::from_value(params).map_err(|e| e.to_string())
}

/// A plugin's name for an activity: 1 to [`MAX_KEY`] bytes, no control character.
fn key(id: String) -> Result<String, String> {
    if id.is_empty() || id.len() > MAX_KEY || id.chars().any(char::is_control) {
        return Err(format!(
            "`id` must be 1 to {MAX_KEY} bytes, with no control character"
        ));
    }
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::{CountingIds, FakeClock, RecordingSink};
    use serde_json::json;
    use std::sync::Arc;

    fn ws() -> WorkspaceSlug {
        WorkspaceSlug::parse("dev").unwrap()
    }

    fn git() -> PluginId {
        PluginId::parse("git").unwrap()
    }

    fn read(method: &str, params: Value) -> Option<Result<PluginBackground, String>> {
        PluginBackground::from_plugin(&ws(), &git(), method, params)
    }

    fn process(generation: u64) -> BackgroundOwner {
        BackgroundOwner::PluginProcess {
            workspace: ws(),
            plugin: git(),
            generation,
        }
    }

    fn registry() -> Arc<BackgroundRegistry> {
        BackgroundRegistry::new(
            Arc::new(FakeClock::default()),
            Arc::new(CountingIds::default()),
            Arc::new(RecordingSink::default()),
        )
    }

    fn labels(registry: &BackgroundRegistry) -> Vec<String> {
        let slots = registry.snapshot().slots;
        slots.into_iter().flatten().map(|a| a.label).collect()
    }

    #[test]
    fn the_source_and_the_workspace_are_the_hosts_never_the_plugins() {
        let params = json!({ "id": "fetch", "label": "Fetching origin", "workspace": "other",
            "source": { "kind": "papote", "part": "core" }, "progress": 0.2 });
        let Some(Ok(PluginBackground::Begin { key, begin })) = read(BACKGROUND_BEGIN, params)
        else {
            panic!("a begin");
        };
        assert_eq!(key, "fetch");
        assert_eq!(begin.source, BackgroundSource::plugin(git()));
        assert_eq!(begin.workspace, Some(ws()));
        assert_eq!(begin.progress, Some(0.2));
    }

    #[test]
    fn a_malformed_one_is_dropped_and_another_method_is_not_the_familys() {
        assert!(read("status.changed", json!({})).is_none());
        assert!(matches!(
            read(BACKGROUND_BEGIN, json!({ "id": "a" })),
            Some(Err(_))
        ));
        assert!(matches!(
            read(BACKGROUND_BEGIN, json!({ "label": "a" })),
            Some(Err(_))
        ));
        for id in ["", "a\nb", &"k".repeat(MAX_KEY + 1)] {
            let bad = read(BACKGROUND_END, json!({ "id": id }));
            assert!(matches!(bad, Some(Err(_))), "{id:?}");
        }
        assert_eq!(
            read(BACKGROUND_RESET, Value::Null),
            Some(Ok(PluginBackground::Reset))
        );
        let cleared = read(BACKGROUND_UPDATE, json!({ "id": "a", "detail": null }));
        let Some(Ok(PluginBackground::Update { update, .. })) = cleared else {
            panic!("an update");
        };
        assert_eq!(update.detail, Some(None));
        assert_eq!(update.progress, None);
    }

    #[test]
    fn a_plugin_begins_updates_and_ends_under_its_own_names() {
        let registry = registry();
        let apply = |method: &str, params: Value, generation: u64| {
            read(method, params)
                .unwrap()
                .unwrap()
                .apply(&registry, &process(generation))
        };
        apply(
            BACKGROUND_BEGIN,
            json!({ "id": "a", "label": "Fetching" }),
            1,
        )
        .unwrap();
        apply(
            BACKGROUND_BEGIN,
            json!({ "id": "b", "label": "Indexing" }),
            1,
        )
        .unwrap();
        // The same name again replaces it.
        apply(
            BACKGROUND_BEGIN,
            json!({ "id": "a", "label": "Fetching again" }),
            1,
        )
        .unwrap();
        assert_eq!(labels(&registry), ["Fetching again", "Indexing"]);
        apply(
            BACKGROUND_UPDATE,
            json!({ "id": "b", "label": "Indexing 2/3" }),
            1,
        )
        .unwrap();
        assert_eq!(labels(&registry), ["Fetching again", "Indexing 2/3"]);
        // A name of another process of the same plugin is not this one's.
        let other = apply(BACKGROUND_END, json!({ "id": "a" }), 2);
        assert_eq!(other, Err(BackgroundError::NotFound));
        apply(BACKGROUND_END, json!({ "id": "a" }), 1).unwrap();
        assert_eq!(labels(&registry), ["Indexing 2/3"]);
        // The runner started the component again: what the old instance left ends.
        apply(BACKGROUND_RESET, json!({}), 1).unwrap();
        assert!(labels(&registry).is_empty());
    }
}
