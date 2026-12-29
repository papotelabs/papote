//! The core's side of the secret store: what the shell may see and change, and the reads of
//! runners and tools (wiki: Secrets).
//!
//! - The shell sees the store's [`SecretStoreStatus`] and, per plugin, which **declared**
//!   secrets hold a value: names only, never a value. Both are on the topic `secrets`
//!   ([`SecretsSnapshot`]), patched on every change so every window follows.
//! - A plugin's secrets are those its manifest declares in `permissions.secrets`; a value for
//!   any other id is refused. The store is per person, not per workspace: the key is
//!   `secret:<plugin id>/<secret id>`.
//! - A read while the store is locked answers [`SecretReadError::Locked`], never "not set", and
//!   tells the person once a minute per workspace with a `notice` offering **Unlock**.

use super::{
    MAX_VALUE_BYTES, MIN_PASSWORD_CHARS, SecretKey, SecretStore, SecretStoreError,
    SecretStoreStatus, SecretText, saved,
};
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::plugin::PluginHost;
use crate::plugin::names::PluginId;
use crate::plugin::secrets::{SecretReadError, SecretSource};
use crate::time::{Clock, Timestamp};
use crate::view::{EventSink, Notice, PatchOp, Topic};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use ts_rs::TS;

/// Least time between two "locked" notices for one workspace, in milliseconds: a plugin
/// resolving a header on every request must not flood the person.
pub const LOCKED_NOTICE_EVERY_MS: i64 = 60_000;

/// Snapshot of the topic `secrets`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SecretsSnapshot {
    /// The store's state. Patched (`set`) at `["status"]`.
    pub status: SecretStoreStatus,
    /// For each plugin id, the ids of its secrets that hold a value, sorted; a plugin with
    /// none is absent. Empty while the store is locked (unknown then). Patched (`set`) whole
    /// at `["set"]`.
    pub set: BTreeMap<String, Vec<String>>,
}

/// One declared secret of a plugin, as its settings page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSecret {
    /// Its id (`secret:<plugin>/<id>`; a `"type": "secret"` setting's key).
    pub id: String,
    /// From `permissions.secrets`.
    pub label: String,
    /// From `permissions.secrets`.
    pub description: String,
    /// Whether it holds a value; `null` while the store is locked.
    pub set: Option<bool>,
}

/// A plugin's declared secrets (`secrets.list`, `secrets.set`, `secrets.clear`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSecrets {
    /// The plugin's id.
    pub plugin: String,
    /// In the manifest's order.
    pub secrets: Vec<PluginSecret>,
    /// The store's state, so a page shows **Unlock** when needed.
    pub status: SecretStoreStatus,
}

/// Why a `secrets.*` call about a plugin's secret failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretsError {
    /// No valid manifest of that id was found.
    #[error("unknown plugin {0:?}")]
    UnknownPlugin(String),
    /// A secret the manifest does not declare, or a value refused (empty, too long).
    #[error("{0}")]
    Invalid(String),
    /// The store refused or failed.
    #[error(transparent)]
    Store(#[from] SecretStoreError),
}

/// Told after every change the service makes to the store (a value set or removed, the store
/// locked, unlocked, its key moved), once it is saved and published: the server re-checks
/// where the Anthropic API key is. Must not block: called from the change's own task.
pub trait SecretsWatcher: Send + Sync {
    /// The store changed; read it again for what matters to the watcher.
    fn secrets_changed(&self);
}

/// The secret store as the core serves it. Also the [`SecretSource`] of runners and of
/// `papote.show_secret`.
pub struct SecretService {
    store: Arc<dyn SecretStore>,
    plugins: Arc<dyn PluginHost>,
    sink: Arc<dyn EventSink>,
    clock: Arc<dyn Clock>,
    /// When each workspace was last told the store is locked.
    noticed: Mutex<HashMap<WorkspaceSlug, Timestamp>>,
    /// Told after each change.
    watchers: Vec<Arc<dyn SecretsWatcher>>,
}

impl SecretService {
    /// Serves `store`; the declared secrets come from the manifests `plugins` found, changes
    /// go to `sink`.
    pub fn new(
        store: Arc<dyn SecretStore>,
        plugins: Arc<dyn PluginHost>,
        sink: Arc<dyn EventSink>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            store,
            plugins,
            sink,
            clock,
            noticed: Mutex::default(),
            watchers: Vec::new(),
        }
    }

    /// The same, `watcher` told after each change.
    pub fn with_watcher(mut self, watcher: Arc<dyn SecretsWatcher>) -> Self {
        self.watchers.push(watcher);
        self
    }

    /// The store's state.
    pub async fn status(&self) -> SecretStoreStatus {
        self.store.status().await
    }

    /// The topic's snapshot.
    pub async fn snapshot(&self) -> SecretsSnapshot {
        let status = self.store.status().await;
        let set = self.set_map().await;
        SecretsSnapshot { status, set }
    }

    /// The snapshot as a decision reads it, where an empty `set` must mean that no secret holds
    /// a value: keys the store refuses as locked read as a locked store (unknown), even when
    /// its state said open a moment before; any other failure to read them is `Err`, with the
    /// state, since it proves nothing about what is set.
    pub async fn names(&self) -> Result<SecretsSnapshot, (SecretStoreStatus, SecretStoreError)> {
        let mut status = self.store.status().await;
        match self.store.keys().await {
            Ok(keys) => Ok(SecretsSnapshot {
                status,
                set: by_owner(keys),
            }),
            Err(SecretStoreError::Locked) => {
                status.locked = true;
                Ok(SecretsSnapshot {
                    status,
                    set: BTreeMap::new(),
                })
            }
            Err(e) => Err((status, e)),
        }
    }

    /// Unlocks a `password` store.
    pub async fn unlock(
        &self,
        password: &SecretText,
    ) -> Result<SecretStoreStatus, SecretStoreError> {
        self.store.unlock(password).await?;
        Ok(self.changed().await)
    }

    /// Locks a `password` store.
    pub async fn lock(&self) -> Result<SecretStoreStatus, SecretStoreError> {
        self.store.lock().await?;
        Ok(self.changed().await)
    }

    /// Sets or changes the master password (from `vault` mode: switches to `password`).
    pub async fn set_password(
        &self,
        current: Option<&SecretText>,
        new: &SecretText,
    ) -> Result<SecretStoreStatus, SecretStoreError> {
        if new.expose().chars().count() < MIN_PASSWORD_CHARS {
            return Err(SecretStoreError::WeakPassword);
        }
        let unsure = saved(self.store.set_password(current, new).await)?;
        let status = self.changed().await;
        unsure.map_or(Ok(status), Err)
    }

    /// Moves the key into the OS vault.
    pub async fn use_vault(
        &self,
        password: Option<&SecretText>,
    ) -> Result<SecretStoreStatus, SecretStoreError> {
        let unsure = saved(self.store.use_vault(password).await)?;
        let status = self.changed().await;
        unsure.map_or(Ok(status), Err)
    }

    /// `plugin`'s declared secrets and whether each holds a value.
    pub async fn plugin_secrets(&self, plugin: &str) -> Result<PluginSecrets, SecretsError> {
        let found = self.plugins.found();
        let manifest = found
            .get(plugin)
            .ok_or_else(|| SecretsError::UnknownPlugin(plugin.to_owned()))?;
        let status = self.store.status().await;
        let held: Option<Vec<String>> = match self.store.keys().await {
            Ok(keys) => Some(
                keys.into_iter()
                    .filter(|k| k.owner() == plugin)
                    .map(|k| k.id().to_owned())
                    .collect(),
            ),
            Err(SecretStoreError::Locked) => None,
            Err(e) => return Err(e.into()),
        };
        let secrets = manifest
            .permissions
            .secrets
            .iter()
            .map(|d| PluginSecret {
                id: d.id.clone(),
                label: d.label.clone(),
                description: d.description.clone(),
                set: held.as_ref().map(|h| h.contains(&d.id)),
            })
            .collect();
        Ok(PluginSecrets {
            plugin: plugin.to_owned(),
            secrets,
            status,
        })
    }

    /// Gives `plugin`'s declared secret `id` a value (not empty, at most
    /// [`MAX_VALUE_BYTES`]).
    pub async fn set(
        &self,
        plugin: &str,
        id: &str,
        value: &SecretText,
    ) -> Result<PluginSecrets, SecretsError> {
        if value.expose().is_empty() {
            return Err(SecretsError::Invalid(
                "a secret's value cannot be empty: clear it instead".into(),
            ));
        }
        if value.expose().len() > MAX_VALUE_BYTES {
            return Err(SecretsError::Invalid(format!(
                "a secret's value is at most {MAX_VALUE_BYTES} bytes"
            )));
        }
        let key = self.declared_key(plugin, id)?;
        let unsure = saved(self.store.put(&key, Some(value)).await)?;
        self.changed().await;
        self.tell_plugin(plugin, id, true);
        if let Some(e) = unsure {
            return Err(e.into());
        }
        self.plugin_secrets(plugin).await
    }

    /// Removes the value of `plugin`'s declared secret `id` (nothing when it has none).
    pub async fn clear(&self, plugin: &str, id: &str) -> Result<PluginSecrets, SecretsError> {
        self.remove_value(plugin, id).await?;
        self.plugin_secrets(plugin).await
    }

    /// As [`SecretService::clear`], without reading the plugin's secrets back: `Ok` once the
    /// removal is saved, told to every window and to the plugin's processes. An `Err` comes
    /// only before the store took the change, so it means nothing changed, but for
    /// [`SecretStoreError::NotDurable`]: saved and told, yet not sure to survive a power cut. A
    /// caller that reports the outcome (`papote.set_security_settings`) cannot then call a
    /// saved removal unchanged because a later read failed.
    pub async fn remove_value(&self, plugin: &str, id: &str) -> Result<(), SecretsError> {
        let key = self.declared_key(plugin, id)?;
        let unsure = saved(self.store.put(&key, None).await)?;
        self.changed().await;
        self.tell_plugin(plugin, id, false);
        unsure.map_or(Ok(()), |e| Err(e.into()))
    }

    /// Tells `plugin`'s running processes that its secret `id` changed (`secret.changed`), after
    /// the store took the change, so a read that follows the notification finds it.
    fn tell_plugin(&self, plugin: &str, id: &str, set: bool) {
        if let Ok(plugin) = PluginId::parse(plugin) {
            self.plugins.secret_changed(&plugin, id, set);
        }
    }

    fn declared_key(&self, plugin: &str, id: &str) -> Result<SecretKey, SecretsError> {
        let found = self.plugins.found();
        let manifest = found
            .get(plugin)
            .ok_or_else(|| SecretsError::UnknownPlugin(plugin.to_owned()))?;
        if !manifest.permissions.secrets.iter().any(|d| d.id == id) {
            return Err(SecretsError::Invalid(format!(
                "{plugin} declares no secret {id:?} in permissions.secrets"
            )));
        }
        SecretKey::plugin(&manifest.id, id)
            .ok_or_else(|| SecretsError::Invalid(format!("{id:?} is not a secret id")))
    }

    /// The key of `plugin`'s secret `id` when its manifest declares it now, for a read: a
    /// secret it stopped declaring in an update keeps its value in the store until cleared,
    /// and that value must not be handed out (wiki: Secrets).
    fn declared_for_read(&self, plugin: &PluginId, id: &str) -> Option<SecretKey> {
        self.declared_key(plugin.as_str(), id).ok()
    }

    /// Which secrets hold a value, by plugin; empty while locked or unreadable.
    async fn set_map(&self) -> BTreeMap<String, Vec<String>> {
        by_owner(self.store.keys().await.unwrap_or_default())
    }

    /// The store itself, for the links' port (`links.rs`).
    pub(super) fn store(&self) -> &dyn SecretStore {
        self.store.as_ref()
    }

    /// Publishes the state and the names after a change made apart from these methods.
    pub(super) async fn publish_change(&self) {
        self.changed().await;
    }

    /// Publishes the state and the names after a change; returns the state.
    async fn changed(&self) -> SecretStoreStatus {
        let SecretsSnapshot { status, set } = self.snapshot().await;
        self.sink.publish(
            &Topic::Secrets,
            vec![
                PatchOp::set(path!["status"], &status),
                PatchOp::set(path!["set"], &set),
            ],
        );
        for watcher in &self.watchers {
            watcher.secrets_changed();
        }
        status
    }

    /// Tells the person in `workspace` that the store is locked, at most once a minute.
    fn notice_locked(&self, workspace: &WorkspaceSlug, plugin: &PluginId, id: &str) {
        let now = self.clock.now();
        {
            let mut noticed = self.noticed.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(last) = noticed.get(workspace)
                && now.0 - last.0 < LOCKED_NOTICE_EVERY_MS
            {
                return;
            }
            noticed.insert(workspace.clone(), now);
        }
        self.sink.notice(Notice {
            workspace: workspace.clone(),
            title: "The secret store is locked".into(),
            body: Some(format!(
                "{plugin} needed its secret {id:?}. Unlock the store with its master password, \
                 then try again."
            )),
            refused: None,
            secret_store_locked: true,
            program_missing: None,
        });
    }
}

/// `keys` by owner, each owner's ids sorted.
fn by_owner(keys: Vec<SecretKey>) -> BTreeMap<String, Vec<String>> {
    let mut set: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for key in keys {
        set.entry(key.owner().to_owned())
            .or_default()
            .push(key.id().to_owned());
    }
    for ids in set.values_mut() {
        ids.sort();
    }
    set
}

/// A secret its plugin does not declare (any more) reads as not set, whatever the caller
/// checked: a secret exists only if its plugin declared it.
#[async_trait]
impl SecretSource for SecretService {
    async fn read(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<Option<String>, SecretReadError> {
        let Some(key) = self.declared_for_read(plugin, id) else {
            return Ok(None);
        };
        match self.store.get(&key).await {
            Ok(value) => Ok(value.map(SecretText::into_inner)),
            Err(SecretStoreError::Locked) => {
                self.notice_locked(workspace, plugin, id);
                Err(SecretReadError::Locked)
            }
            Err(e) => Err(SecretReadError::Unavailable(e.to_string())),
        }
    }

    /// From the store's keys: the value is not decrypted.
    async fn is_set(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        id: &str,
    ) -> Result<bool, SecretReadError> {
        let Some(key) = self.declared_for_read(plugin, id) else {
            return Ok(false);
        };
        match self.store.keys().await {
            Ok(keys) => Ok(keys.contains(&key)),
            Err(SecretStoreError::Locked) => {
                self.notice_locked(workspace, plugin, id);
                Err(SecretReadError::Locked)
            }
            Err(e) => Err(SecretReadError::Unavailable(e.to_string())),
        }
    }
}
