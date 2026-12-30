//! An in-memory [`SecretStore`] for tests: the rules of the real one (modes, locking, the
//! master password) without encryption or files.

use super::{KeyMode, SecretKey, SecretStore, SecretStoreError, SecretStoreStatus, SecretText};
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

#[derive(Debug)]
struct State {
    mode: KeyMode,
    password: Option<String>,
    locked: bool,
    vault: bool,
    created: bool,
    values: BTreeMap<SecretKey, SecretText>,
    /// Each change is applied, then answered [`SecretStoreError::NotDurable`].
    unsure: bool,
}

impl State {
    /// The answer to a change just applied.
    fn applied(&self) -> Result<(), SecretStoreError> {
        if self.unsure {
            return Err(SecretStoreError::NotDurable(
                "the folder was not flushed".into(),
            ));
        }
        Ok(())
    }
}

/// Values in memory; `password` mode once a password is set, locked by [`MemorySecretStore::lock`].
#[derive(Debug)]
pub struct MemorySecretStore(Mutex<State>);

impl MemorySecretStore {
    /// A store with an OS vault (`vault: true`) or without, nothing saved yet.
    pub fn new(vault: bool) -> Self {
        Self(Mutex::new(State {
            mode: if vault {
                KeyMode::Vault
            } else {
                KeyMode::Password
            },
            password: None,
            locked: !vault,
            vault,
            created: false,
            values: BTreeMap::new(),
            unsure: false,
        }))
    }

    /// From now on (`true`), each change (`put`, `set_password`, `use_vault`) is applied, then
    /// answered [`SecretStoreError::NotDurable`], as a store whose folder cannot be flushed. A
    /// removal of a value not there changes nothing, so it still answers `Ok`, as the real one.
    pub fn set_unsure(&self, unsure: bool) {
        self.state().unsure = unsure;
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[async_trait]
impl SecretStore for MemorySecretStore {
    async fn status(&self) -> SecretStoreStatus {
        let s = self.state();
        SecretStoreStatus {
            mode: s.mode,
            locked: s.locked,
            vault_available: s.vault,
            created: s.created,
            problem: None,
        }
    }

    async fn get(&self, key: &SecretKey) -> Result<Option<SecretText>, SecretStoreError> {
        let s = self.state();
        if !s.created {
            return Ok(None);
        }
        if s.locked {
            return Err(SecretStoreError::Locked);
        }
        Ok(s.values.get(key).cloned())
    }

    async fn put(
        &self,
        key: &SecretKey,
        value: Option<&SecretText>,
    ) -> Result<(), SecretStoreError> {
        let mut s = self.state();
        // As the real store: removing from a store not made yet changes nothing, and is no error.
        if value.is_none() && !s.created {
            return Ok(());
        }
        if !s.created && !s.vault {
            return Err(SecretStoreError::NoPassword);
        }
        if s.locked {
            return Err(SecretStoreError::Locked);
        }
        s.created = true;
        let changed = match value {
            Some(v) => {
                s.values.insert(key.clone(), v.clone());
                true
            }
            None => s.values.remove(key).is_some(),
        };
        // A removal of a value not there writes nothing: it is sure, as the real store answers.
        if changed { s.applied() } else { Ok(()) }
    }

    async fn keys(&self) -> Result<Vec<SecretKey>, SecretStoreError> {
        let s = self.state();
        if !s.created {
            return Ok(Vec::new());
        }
        if s.locked {
            return Err(SecretStoreError::Locked);
        }
        Ok(s.values.keys().cloned().collect())
    }

    async fn unlock(&self, password: &SecretText) -> Result<(), SecretStoreError> {
        let mut s = self.state();
        if s.mode != KeyMode::Password {
            return Err(SecretStoreError::NotPasswordMode);
        }
        if s.password.as_deref() != Some(password.expose()) {
            return Err(SecretStoreError::WrongPassword);
        }
        s.locked = false;
        Ok(())
    }

    async fn lock(&self) -> Result<(), SecretStoreError> {
        let mut s = self.state();
        if s.mode != KeyMode::Password || s.password.is_none() {
            return Err(SecretStoreError::NotPasswordMode);
        }
        s.locked = true;
        Ok(())
    }

    async fn set_password(
        &self,
        current: Option<&SecretText>,
        new: &SecretText,
    ) -> Result<(), SecretStoreError> {
        let mut s = self.state();
        if s.mode == KeyMode::Password && s.password.is_some() {
            if s.password.as_deref() != current.map(SecretText::expose) {
                return Err(SecretStoreError::WrongPassword);
            }
        } else if s.locked && s.created {
            return Err(SecretStoreError::Locked);
        }
        s.mode = KeyMode::Password;
        s.password = Some(new.expose().to_owned());
        s.locked = false;
        s.created = true;
        s.applied()
    }

    async fn use_vault(&self, password: Option<&SecretText>) -> Result<(), SecretStoreError> {
        let mut s = self.state();
        if !s.vault {
            return Err(SecretStoreError::NoVault("none on this computer".into()));
        }
        if s.locked && s.password.as_deref() != password.map(SecretText::expose) {
            return Err(SecretStoreError::WrongPassword);
        }
        s.mode = KeyMode::Vault;
        s.password = None;
        s.locked = false;
        s.applied()
    }
}
