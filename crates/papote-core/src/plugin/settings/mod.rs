//! A plugin's settings (wiki: Plugin manifest, 8. Settings and Stored values; decision 23 of
//! Files plugin): one JSON file per plugin **in the workspace folder**,
//! `.papote/settings/<plugin id>.json`, holding only the overrides of the manifest's defaults.
//!
//! The core reads the file, checks it against the manifest's schema ([`schema`]), resolves the
//! values the plugin gets ([`resolve`]), writes it from the settings page ([`edit`]) and keeps
//! the person's approvals of `sensitive` values read from it ([`SettingApprovalStore`]). The
//! file's IO, the watcher on it and the messages to the plugin are the host's
//! ([`super::PluginHost::settings`]); the `plugin.settings*` methods go through
//! [`service::SettingsService`].
//!
//! Invariants: defaults never come from the file; a secret never reads or writes it; a value
//! read from the file that fails its schema is ignored (its default applies) without touching
//! the others; a file that is not a JSON object is ignored whole and never rewritten; a
//! `sensitive` value read from the file applies only once approved (by the hash of the value),
//! and a cloned file cannot widen a grant: grants live in the person's store. An absolute folder
//! setting ([`folder`]) is never read from the file: it is kept on this computer ([`local`]) and
//! saved only once its grant is given.

pub mod edit;
pub mod folder;
pub mod host_format;
pub mod local;
pub mod path_format;
pub mod resolve;
pub mod schema;
mod schema_message;
pub mod service;
mod service_folder;

#[cfg(test)]
mod folder_tests;
#[cfg(test)]
mod host_format_tests;
#[cfg(test)]
mod order_tests;
#[cfg(test)]
mod path_format_tests;
#[cfg(test)]
mod schema_message_tests;
#[cfg(test)]
mod schema_tests;
#[cfg(test)]
mod service_folder_tests;
#[cfg(test)]
mod service_tests;
#[cfg(test)]
mod tests;

use crate::store::StoreError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use ts_rs::TS;

pub use folder::{PathAccess, PathScope};
pub use local::{LocalSetting, LocalSettingStore};
pub use path_format::PathMode;
pub use schema::{SettingSchema, SettingType};

/// The folder of the settings files, relative to the workspace folder.
pub const SETTINGS_DIR: &str = ".papote/settings";
/// Key of the resolved settings in the `_meta` of MCP `initialize`.
pub const SETTINGS_META: &str = "papote/settings";
/// The notification to a running plugin when its settings change:
/// `{ changed: { key: value }, settings: { … } }`; a key that lost its value is `null` in
/// `changed`.
pub const SETTINGS_CHANGED: &str = "papote/settings.changed";
/// The request a plugin may send the core for its settings (`{}`, answered with the same object
/// as [`SETTINGS_META`]); a wasm plugin's runner relays it from `papote:plugin/settings`.
pub const SETTINGS_GET: &str = "settings.get";
/// The reserved key of the parts switched off (wiki: Switching parts on and off). Kept, never a
/// setting, not sent to the plugin.
pub const DISABLED_KEY: &str = "disabled";
/// The prefix of the reserved keys of the choices on `one` and `chain` slots. Kept and sent to
/// the plugin as written (the owner reads its choices with its settings).
pub const SLOT_PREFIX: &str = "slot.";
/// Largest settings file read, in bytes: a larger one is ignored whole, as an invalid one.
pub const MAX_FILE: u64 = 1024 * 1024;

/// The settings file of `plugin`, relative to the workspace folder, `/`-separated.
pub fn settings_path(plugin: &str) -> String {
    format!("{SETTINGS_DIR}/{plugin}.json")
}

/// A setting key the manifest may declare: a letter then letters, digits or `_`, at most 64,
/// and not a reserved key (no `.`, so never `slot.<id>`).
pub fn is_setting_key(key: &str) -> bool {
    let mut chars = key.chars();
    key.len() <= 64
        && key != DISABLED_KEY
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `key` is one of the reserved keys the core keeps in the file without checking it.
pub fn is_reserved_key(key: &str) -> bool {
    key == DISABLED_KEY || key.starts_with(SLOT_PREFIX)
}

/// The SHA-256 (lowercase hex) of `value` written canonically (object keys sorted, no space), so
/// an approval holds whatever the file's layout.
pub fn value_hash(value: &Value) -> String {
    let text = canonical(value).to_string();
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `value` with every object's keys sorted.
pub(crate) fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, Value> =
                map.iter().map(|(k, v)| (k, canonical(v))).collect();
            Value::Object(sorted.into_iter().map(|(k, v)| (k.clone(), v)).collect())
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        other => other.clone(),
    }
}

/// A plugin's settings as the core resolved them from its file: what the plugin gets, and what
/// the settings page shows about the file. Served by `plugin.settings` and in the plugin's view
/// on `workspace/<slug>/plugins` (`settings`), where `when.setting` reads `values`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginSettings {
    /// The file, relative to the workspace folder: `.papote/settings/<plugin id>.json`.
    pub file: String,
    /// The values the plugin gets: each declared setting's default, replaced by the file's
    /// valid value (a `sensitive` one only once approved), then the file's `slot.*` choices as
    /// written. No secret, no `disabled`. A setting without a default and without a value is
    /// absent.
    #[ts(type = "Record<string, unknown>")]
    pub values: BTreeMap<String, Value>,
    /// The settings whose value comes from the file (an override in effect), then the absolute
    /// folder settings whose value comes from this computer's store, by key.
    pub overridden: Vec<String>,
    /// Why the whole file is ignored (not JSON, not an object, too large); `null` when it is
    /// read, or absent.
    pub file_error: Option<String>,
    /// The file's values that are ignored or held back, one per key, by key.
    pub issues: Vec<SettingIssue>,
    /// Why the page cannot save now; `null` when it can.
    pub read_only: Option<ReadOnlyReason>,
}

impl PluginSettings {
    /// The settings of `plugin` with nothing read: its defaults only.
    pub fn defaults(plugin: &str, schemas: &BTreeMap<String, SettingSchema>) -> Self {
        resolve::resolve(plugin, schemas, None, &BTreeMap::new())
    }
}

/// Why a value of the file does not apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SettingIssueKind {
    /// It fails its schema (type, range, pattern, choices): its default applies.
    Invalid,
    /// The manifest declares no such setting (an older or newer plugin): ignored, kept in the
    /// file.
    Unknown,
    /// A `sensitive` value from the file that the person has not approved: its default applies
    /// until they approve it with `plugin.settings.approve`.
    NeedsApproval,
}

/// One value of the file that does not apply, for the settings page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SettingIssue {
    /// The key in the file.
    pub key: String,
    /// Why it does not apply.
    pub kind: SettingIssueKind,
    /// For the person: the schema's complaint, or what the kind means.
    pub reason: String,
    /// The value as the file holds it (an approval sends it back).
    #[ts(type = "unknown")]
    pub value: Value,
}

/// Why the settings cannot be saved now; the values last read stay in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum ReadOnlyReason {
    /// The workspace has no folder, so no file: the defaults apply.
    NoFolder,
    /// The workspace's folder is gone: the values last read stay in use.
    FolderGone,
}

/// The person's approval of one `sensitive` value read from the settings file: the value whose
/// hash is `hash` applies; any other value of that key waits for a new approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingApproval {
    /// The plugin's id.
    pub plugin: String,
    /// The setting's key.
    pub key: String,
    /// [`value_hash`] of the approved value.
    pub hash: String,
}

/// Where the approvals are kept: the person's SQLite store (never the workspace folder, which a
/// clone brings), in memory in the fakes. Per workspace.
#[async_trait]
pub trait SettingApprovalStore: Send + Sync {
    /// Every approval in `workspace`, by plugin then key.
    async fn setting_approvals(
        &self,
        workspace: &crate::ids::WorkspaceSlug,
    ) -> Result<Vec<SettingApproval>, StoreError>;

    /// Records `approval` in `workspace`, replacing that key's earlier one.
    async fn approve_setting(
        &self,
        workspace: &crate::ids::WorkspaceSlug,
        approval: SettingApproval,
    ) -> Result<(), StoreError>;
}

/// Why a settings change or read was refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// The plugin, or the workspace, is not there.
    #[error(transparent)]
    Plugin(#[from] crate::plugin::PluginError),
    /// The key is not a setting the page may write, or the value fails its schema: nothing is
    /// written.
    #[error("{0}")]
    Invalid(String),
    /// The page cannot write now (`reason`); nothing is written.
    #[error("{message}")]
    Refused {
        /// Why, for the shell.
        reason: SettingsRefusal,
        /// For the person.
        message: String,
    },
    /// An absolute folder setting whose folder the plugin's grant does not reach yet: nothing
    /// is saved until the person accepts `item` on a card and the shell sends the value again
    /// with `grant: true`.
    #[error("{message}")]
    NeedsGrant {
        /// The item to grant, `files.read:<folder>` or `files.write:<folder>`, as the Granted
        /// list writes it.
        item: String,
        /// For the person.
        message: String,
    },
    /// Another change of the workspace's plugins is under way; try again.
    #[error("busy: another change of this workspace's plugins is in progress")]
    Busy,
    /// Reading or writing the file failed.
    #[error("settings file: {0}")]
    Io(String),
    /// The approvals' store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Why a write or an approval was refused (`data.reason` of the `-32002` error).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SettingsRefusal {
    /// The file is not a JSON object: the core does not rewrite a file the person is editing.
    FileInvalid,
    /// The workspace has no folder.
    NoFolder,
    /// The workspace's folder is gone.
    FolderGone,
    /// The value to approve is no longer the file's.
    Changed,
    /// An absolute folder whose grant the person has not given yet
    /// ([`SettingsError::NeedsGrant`]): `data.item` names it, `data.size` its size.
    NeedsGrant,
    /// An absolute folder that the plugin's Blocked list covers: the person unblocks it on the
    /// plugin's page first.
    Blocked,
    /// The file holds a `sensitive` value of the key that waits for the person's approval: a
    /// new value would drop it unseen. The person approves it (`plugin.settings.approve`) or
    /// discards it (`plugin.settings.reset`) first.
    AwaitingApproval,
}

impl SettingsError {
    /// A [`SettingsError::Refused`].
    pub fn refused(reason: SettingsRefusal, message: impl Into<String>) -> Self {
        SettingsError::Refused {
            reason,
            message: message.into(),
        }
    }
}

/// What the settings page needs of one plugin: its schema and its settings now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SettingsPage {
    /// The plugin's id.
    pub plugin: String,
    /// The manifest's `settings`, by key, as checked.
    pub schema: BTreeMap<String, SettingSchema>,
    /// The keys of `schema`, each once and none other, in the order the manifest writes them:
    /// the order of the page's rows. Absent in an older answer (read as empty).
    #[serde(default)]
    pub order: Vec<String>,
    /// The values and the file's state.
    pub settings: PluginSettings,
}

impl SettingsPage {
    /// The page of `plugin`. `order` is the manifest's order of its settings
    /// ([`crate::plugin::manifest::Manifest::settings_order`]): a key not in `schema` is left
    /// out, a repeated one kept once, and a key of `schema` it lacks is added after, by key.
    pub fn new(
        plugin: impl Into<String>,
        schema: BTreeMap<String, SettingSchema>,
        order: &[String],
        settings: PluginSettings,
    ) -> Self {
        let mut keys: Vec<String> = Vec::with_capacity(schema.len());
        let known = order.iter().chain(schema.keys());
        for key in known {
            if schema.contains_key(key) && !keys.contains(key) {
                keys.push(key.clone());
            }
        }
        Self {
            plugin: plugin.into(),
            schema,
            order: keys,
            settings,
        }
    }
}
