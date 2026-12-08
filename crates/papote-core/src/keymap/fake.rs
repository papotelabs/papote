//! The keymap's store in memory, for tests.

use super::{KeyBinding, KeyBindingStore, KeyCommand};
use crate::store::StoreError;
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// Overrides in a map; [`MemoryKeyBindings::fail`] makes the next calls fail.
#[derive(Debug, Default)]
pub struct MemoryKeyBindings {
    bindings: Mutex<BTreeMap<KeyCommand, Vec<String>>>,
    fail: Mutex<bool>,
}

impl MemoryKeyBindings {
    /// Every call fails from now on, as a broken disk would.
    pub fn fail(&self) {
        *self.fail.lock().unwrap_or_else(|p| p.into_inner()) = true;
    }

    fn check(&self) -> Result<(), StoreError> {
        if *self.fail.lock().unwrap_or_else(|p| p.into_inner()) {
            return Err(StoreError::Backend("the fake store fails".into()));
        }
        Ok(())
    }
}

#[async_trait]
impl KeyBindingStore for MemoryKeyBindings {
    async fn key_bindings(&self) -> Result<Vec<KeyBinding>, StoreError> {
        self.check()?;
        let map = self.bindings.lock().unwrap_or_else(|p| p.into_inner());
        Ok(map
            .iter()
            .map(|(c, keys)| KeyBinding {
                owner: c.owner.clone(),
                command: c.command.clone(),
                keys: keys.clone(),
            })
            .collect())
    }

    async fn change_key_bindings(
        &self,
        set: Vec<KeyBinding>,
        reset: Vec<KeyCommand>,
        reset_owners: Vec<String>,
    ) -> Result<(), StoreError> {
        self.check()?;
        let mut map = self.bindings.lock().unwrap_or_else(|p| p.into_inner());
        for binding in set {
            map.insert(binding.command(), binding.keys);
        }
        for command in reset {
            map.remove(&command);
        }
        map.retain(|c, _| !reset_owners.contains(&c.owner));
        Ok(())
    }
}
