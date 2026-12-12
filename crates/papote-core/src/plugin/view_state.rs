//! A plugin's view state: a small key-value store per plugin and workspace that its views use
//! for what the person set up in them (filters, a manual order, the active sub-view), served
//! by `plugin.state.get` and `plugin.state.set`.
//!
//! **Server-side**, so it survives closing the tab and is the same in every window. **In
//! Papote's own store** ([`ViewStateStore`], SQLite), never in the workspace folder, which may be
//! in git: what one person arranged is not the team's. **Views only**: the shell passes the
//! workspace and the plugin from the view's own identity, so a view reads and writes only its
//! own plugin's state; the plugin's backend has no access (it keeps its data in `${data}`).
//! **Removed with the plugin**: the store drops a plugin's entries when it is removed from the
//! workspace, and the workspace's when it is deleted.
//!
//! Limits, so a view cannot fill the person's database: a key is 1 to [`MAX_KEY`] characters
//! of `[A-Za-z0-9._-]`; a value is any JSON, at most [`MAX_VALUE`] bytes written compactly; per
//! plugin and workspace at most [`MAX_KEYS`] keys and [`MAX_TOTAL`] bytes (keys and values).

use super::PluginError;
use crate::ids::WorkspaceSlug;
use crate::not_found::NotFoundReason;
use crate::store::{Store, StoreError};
use async_trait::async_trait;
use futures_util::lock::Mutex;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Longest key, in characters.
pub const MAX_KEY: usize = 64;
/// Largest value, in bytes of its compact JSON.
pub const MAX_VALUE: usize = 16 * 1024;
/// Largest state of one plugin in one workspace, in bytes: every key and value together.
pub const MAX_TOTAL: usize = 256 * 1024;
/// Most keys of one plugin in one workspace.
pub const MAX_KEYS: usize = 200;

/// Whether `key` can name an entry: 1 to [`MAX_KEY`] characters, each an ASCII letter, a digit,
/// `.`, `_` or `-`. The error says why not, for the view's author.
pub fn check_key(key: &str) -> Result<(), String> {
    let fine = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    if key.is_empty() || key.len() > MAX_KEY || !key.chars().all(fine) {
        return Err(format!(
            "key {key:?}: 1 to {MAX_KEY} characters, each a letter, a digit, '.', '_' or '-'"
        ));
    }
    Ok(())
}

/// Where the view state is kept: the person's SQLite store, in memory in the fakes. Values are
/// kept as their compact JSON text. An implementation drops a plugin's entries when the plugin
/// leaves the workspace's added list ([`Store::set_added_plugins`] without it) and when the
/// workspace is deleted.
#[async_trait]
pub trait ViewStateStore: Send + Sync {
    /// Every entry of `plugin` in `workspace`: key to JSON text.
    async fn view_state(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<BTreeMap<String, String>, StoreError>;

    /// Sets `key` to `value` (JSON text), or removes it (`None`).
    async fn set_view_state(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<String>,
    ) -> Result<(), StoreError>;
}

/// Why a view state call was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ViewStateError {
    /// The workspace is not there, or the plugin is not added to it (`-32001`).
    #[error(transparent)]
    Plugin(#[from] PluginError),
    /// A bad key, a value too large, or the plugin's state full (`-32602`): nothing written.
    #[error("{0}")]
    Invalid(String),
    /// The store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// The view state for the server. Cheap to clone.
#[derive(Clone)]
pub struct ViewStateService {
    store: Arc<dyn Store>,
    states: Arc<dyn ViewStateStore>,
    /// Held from reading the totals to writing, so two writes never both pass the limits.
    writing: Arc<Mutex<()>>,
}

impl ViewStateService {
    /// Over the workspaces and added plugins of `store`, keeping the state in `states`.
    pub fn new(store: Arc<dyn Store>, states: Arc<dyn ViewStateStore>) -> Self {
        Self {
            store,
            states,
            writing: Arc::default(),
        }
    }

    /// `plugin.state.get`: the entries of `plugin` in `workspace`, every one or only `keys`
    /// (a key with no entry is absent from the answer).
    pub async fn get(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        keys: Option<&[String]>,
    ) -> Result<BTreeMap<String, Value>, ViewStateError> {
        if let Some(keys) = keys {
            if keys.len() > MAX_KEYS {
                return Err(ViewStateError::Invalid(format!(
                    "at most {MAX_KEYS} keys in one call"
                )));
            }
            keys.iter()
                .try_for_each(|k| check_key(k))
                .map_err(ViewStateError::Invalid)?;
        }
        self.check(workspace, plugin).await?;
        let all = self.states.view_state(workspace, plugin).await?;
        let mut out = BTreeMap::new();
        for (key, text) in all {
            if keys.is_some_and(|keys| !keys.contains(&key)) {
                continue;
            }
            let value = serde_json::from_str(&text)
                .map_err(|e| StoreError::Corrupt(format!("view state {key:?}: {e}")))?;
            out.insert(key, value);
        }
        Ok(out)
    }

    /// `plugin.state.set`: sets `key` of `plugin` in `workspace` to `value`; `null` removes
    /// it. Refused, nothing written, past a limit (see the module).
    pub async fn set(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: &Value,
    ) -> Result<(), ViewStateError> {
        check_key(key).map_err(ViewStateError::Invalid)?;
        let text = match value {
            Value::Null => None,
            v => {
                Some(serde_json::to_string(v).map_err(|e| ViewStateError::Invalid(e.to_string()))?)
            }
        };
        if let Some(t) = &text
            && t.len() > MAX_VALUE
        {
            return Err(ViewStateError::Invalid(format!(
                "the value of {key:?} is {} bytes; at most {MAX_VALUE}",
                t.len()
            )));
        }
        self.check(workspace, plugin).await?;
        let _writing = self.writing.lock().await;
        if let Some(t) = &text {
            let all = self.states.view_state(workspace, plugin).await?;
            let others = all.iter().filter(|(k, _)| k.as_str() != key);
            let count = others.clone().count() + 1;
            if count > MAX_KEYS {
                return Err(ViewStateError::Invalid(format!(
                    "this plugin's view state holds {MAX_KEYS} keys already: remove one first"
                )));
            }
            let total: usize =
                others.map(|(k, v)| k.len() + v.len()).sum::<usize>() + key.len() + t.len();
            if total > MAX_TOTAL {
                return Err(ViewStateError::Invalid(format!(
                    "this plugin's view state would be {total} bytes; at most {MAX_TOTAL}"
                )));
            }
        }
        self.states
            .set_view_state(workspace, plugin, key, text)
            .await?;
        Ok(())
    }

    /// Refuses a workspace that does not exist and a plugin not added to it.
    async fn check(&self, workspace: &WorkspaceSlug, plugin: &str) -> Result<(), ViewStateError> {
        if self.store.workspace(workspace).await?.is_none() {
            return Err(PluginError::not_found(
                NotFoundReason::UnknownWorkspace,
                format!("workspace {workspace}"),
            )
            .into());
        }
        let added = self.store.added_plugins(workspace).await?;
        if !added.iter().any(|g| g.plugin.as_str() == plugin) {
            return Err(PluginError::not_found(
                NotFoundReason::NotAdded,
                format!("plugin {plugin} is not added to workspace {workspace}"),
            )
            .into());
        }
        Ok(())
    }
}

/// The view state in memory: a [`ViewStateStore`] for tests. Unlike the SQLite store it is not
/// told when a plugin is removed.
#[cfg(any(test, feature = "fakes"))]
#[derive(Debug, Default)]
pub struct MemoryViewState(std::sync::Mutex<BTreeMap<(WorkspaceSlug, String, String), String>>);

#[cfg(any(test, feature = "fakes"))]
#[async_trait]
impl ViewStateStore for MemoryViewState {
    async fn view_state(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
    ) -> Result<BTreeMap<String, String>, StoreError> {
        let map = self.0.lock().unwrap_or_else(|p| p.into_inner());
        Ok(map
            .iter()
            .filter(|((w, p, _), _)| w == workspace && p == plugin)
            .map(|((_, _, k), v)| (k.clone(), v.clone()))
            .collect())
    }

    async fn set_view_state(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &str,
        key: &str,
        value: Option<String>,
    ) -> Result<(), StoreError> {
        let mut map = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let at = (workspace.clone(), plugin.to_owned(), key.to_owned());
        match value {
            Some(v) => map.insert(at, v),
            None => map.remove(&at),
        };
        Ok(())
    }
}

#[cfg(test)]
#[path = "view_state_tests.rs"]
mod tests;
