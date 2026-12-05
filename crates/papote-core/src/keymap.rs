//! The person's own key bindings (Settings › Keyboard shortcuts, decision 29 of the Files
//! plugin page; wiki: Plugin manifest, Keys and focus scopes).
//!
//! Only what differs from the defaults is kept: one override per command, the keys it has
//! instead of its manifest's (or the core's built-in) `keys`; an empty list removes every
//! binding of the command. **Reset** deletes the override, and the default applies again. The
//! overrides are the person's, in their store, the same in every workspace, never in a
//! workspace folder: committing a keymap to a shared project would change everyone's keys.
//!
//! The core keeps and checks them; it does not know every command (the core's own are the
//! shell's), so it neither drops an override whose command is gone (the plugin may return; the
//! shell shows it dimmed) nor finds conflicts: the shell, which has every command and its scope,
//! shows them and sends both changes of a **Replace** in one [`Keymap::set`].
//!
//! Invariants: every key kept is in its canonical form ([`crate::plugin::keys::canonical`]),
//! none is reserved ([`RESERVED_KEYS`]), a command holds at most [`MAX_KEYS`], once each.

use crate::plugin::keys::canonical;
use crate::plugin::names::{PluginId, check_entry_id};
use crate::store::StoreError;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::Arc;
use ts_rs::TS;

pub use crate::plugin::keys::RESERVED_KEYS;

/// The owner of the core's own commands; a plugin id can never be it.
pub const CORE_OWNER: &str = "papote";

/// Most keys one command may hold.
pub const MAX_KEYS: usize = 4;

/// Most commands one `keys.set` or `keys.reset` names.
pub const MAX_CHANGE: usize = 200;

/// A command, by owner: `papote` for the core's, else the plugin's id; and its bare id.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct KeyCommand {
    /// `papote` or a plugin id.
    pub owner: String,
    /// The command's bare id (`shell.command`'s `id`).
    pub command: String,
}

/// The person's override of one command's keys.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct KeyBinding {
    /// `papote` or a plugin id.
    pub owner: String,
    /// The command's bare id.
    pub command: String,
    /// Its keys instead of the default, canonical (`Mod+Shift+P`); empty: no key at all.
    pub keys: Vec<String>,
}

impl KeyBinding {
    /// The command it binds.
    pub fn command(&self) -> KeyCommand {
        KeyCommand {
            owner: self.owner.clone(),
            command: self.command.clone(),
        }
    }
}

/// Where the overrides are kept: SQLite in `papote-store-sqlite`, in memory in the fakes.
#[async_trait]
pub trait KeyBindingStore: Send + Sync {
    /// Every override, by owner then command.
    async fn key_bindings(&self) -> Result<Vec<KeyBinding>, StoreError>;

    /// In one transaction: each of `set` replaces the override of its command, and the
    /// override of each of `reset` goes (none there: nothing happens).
    async fn change_key_bindings(
        &self,
        set: Vec<KeyBinding>,
        reset: Vec<KeyCommand>,
    ) -> Result<(), StoreError>;
}

/// Why a change of the keymap was refused or failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum KeymapError {
    /// The change is malformed or names a reserved key; nothing changed.
    #[error("invalid: {0}")]
    Invalid(String),
    /// The store failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// The person's keymap: list, set and reset, each checked. Cheap to clone.
#[derive(Clone)]
pub struct Keymap {
    store: Arc<dyn KeyBindingStore>,
}

impl Keymap {
    /// A keymap kept in `store`.
    pub fn new(store: Arc<dyn KeyBindingStore>) -> Self {
        Self { store }
    }

    /// Every override, by owner then command.
    pub async fn list(&self) -> Result<Vec<KeyBinding>, KeymapError> {
        let mut bindings = self.store.key_bindings().await?;
        bindings.sort_by_key(KeyBinding::command);
        Ok(bindings)
    }

    /// Sets the overrides of `bindings`' commands, all or none: a malformed command or key, a
    /// reserved key, a key twice, more than [`MAX_KEYS`] or a command named twice refuses the
    /// whole change. Keys are kept canonical. Answers every override after.
    pub async fn set(&self, bindings: Vec<KeyBinding>) -> Result<Vec<KeyBinding>, KeymapError> {
        check_count(bindings.len())?;
        let mut seen = BTreeSet::new();
        let mut checked = Vec::with_capacity(bindings.len());
        for binding in bindings {
            let command = binding.command();
            check_command(&command)?;
            if !seen.insert(command.clone()) {
                return Err(invalid(&command, "is named twice"));
            }
            let keys = check_keys(&command, &binding.keys)?;
            checked.push(KeyBinding { keys, ..binding });
        }
        self.store.change_key_bindings(checked, Vec::new()).await?;
        self.list().await
    }

    /// Resets `commands`, and every command of each of `owners`, to their defaults. Answers
    /// every override after.
    pub async fn reset(
        &self,
        commands: Vec<KeyCommand>,
        owners: Vec<String>,
    ) -> Result<Vec<KeyBinding>, KeymapError> {
        check_count(commands.len() + owners.len())?;
        for command in &commands {
            check_command(command)?;
        }
        for owner in &owners {
            check_owner(owner)?;
        }
        let mut reset = commands;
        if !owners.is_empty() {
            let current = self.store.key_bindings().await?;
            reset.extend(
                current
                    .iter()
                    .filter(|b| owners.contains(&b.owner))
                    .map(KeyBinding::command),
            );
        }
        self.store.change_key_bindings(Vec::new(), reset).await?;
        self.list().await
    }
}

fn invalid(command: &KeyCommand, why: &str) -> KeymapError {
    KeymapError::Invalid(format!("{}.{} {why}", command.owner, command.command))
}

fn check_count(n: usize) -> Result<(), KeymapError> {
    if n > MAX_CHANGE {
        return Err(KeymapError::Invalid(format!(
            "{n} commands: at most {MAX_CHANGE} a call"
        )));
    }
    Ok(())
}

fn check_owner(owner: &str) -> Result<(), KeymapError> {
    if owner == CORE_OWNER {
        return Ok(());
    }
    PluginId::parse(owner)
        .map(|_| ())
        .map_err(|e| KeymapError::Invalid(format!("owner: {e}")))
}

fn check_command(command: &KeyCommand) -> Result<(), KeymapError> {
    check_owner(&command.owner)?;
    check_entry_id(&command.command).map_err(|e| KeymapError::Invalid(format!("command: {e}")))
}

/// The keys of one override, canonical, or why not.
fn check_keys(command: &KeyCommand, keys: &[String]) -> Result<Vec<String>, KeymapError> {
    if keys.len() > MAX_KEYS {
        return Err(invalid(command, &format!("has more than {MAX_KEYS} keys")));
    }
    let mut out: Vec<String> = Vec::with_capacity(keys.len());
    for key in keys {
        let (key, reserved) = canonical(key).map_err(KeymapError::Invalid)?;
        if reserved {
            return Err(KeymapError::Invalid(format!(
                "key {key:?} is reserved for Papote"
            )));
        }
        if out.contains(&key) {
            return Err(invalid(command, &format!("has {key:?} twice")));
        }
        out.push(key);
    }
    Ok(out)
}

#[cfg(any(test, feature = "fakes"))]
pub mod fake;

#[cfg(test)]
mod tests;
