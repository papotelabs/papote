//! A fake of the [`LinkSecrets`] port for tests here and in other crates (feature `fakes`):
//! values in memory, and a lock that answers every method as a locked store does.

use super::id::{LinkId, LinkSecret};
use super::ports::LinkError;
use super::secrets::{LinkSecrets, MIN_HIDDEN_CHARS};
use crate::secret_store::SecretText;
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

/// Link secrets in memory, plus other owners' values (`also_hold`) for the hiding rules.
#[derive(Debug, Default)]
pub struct FakeLinkSecrets {
    values: Mutex<BTreeMap<(LinkId, String), SecretText>>,
    others: Mutex<Vec<SecretText>>,
    locked: AtomicBool,
}

impl FakeLinkSecrets {
    fn values(&self) -> MutexGuard<'_, BTreeMap<(LinkId, String), SecretText>> {
        // A test that panicked while holding the lock already failed; keep going.
        self.values.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Locks or unlocks the store.
    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }

    /// A value the store holds for another owner (a plugin's), hidden like a link's.
    pub fn also_hold(&self, value: &str) {
        self.others
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(SecretText::new(value));
    }

    fn open(&self) -> Result<(), LinkError> {
        if self.locked.load(Ordering::SeqCst) {
            Err(LinkError::SecretStoreLocked)
        } else {
            Ok(())
        }
    }
}

fn key(link: &LinkId, secret: LinkSecret) -> (LinkId, String) {
    (link.clone(), secret.id_for(link))
}

#[async_trait]
impl LinkSecrets for FakeLinkSecrets {
    async fn get(
        &self,
        link: &LinkId,
        secret: LinkSecret,
    ) -> Result<Option<SecretText>, LinkError> {
        self.open()?;
        Ok(self.values().get(&key(link, secret)).cloned())
    }

    async fn put(
        &self,
        link: &LinkId,
        secret: LinkSecret,
        value: Option<&SecretText>,
    ) -> Result<(), LinkError> {
        self.open()?;
        match value {
            Some(v) => self.values().insert(key(link, secret), v.clone()),
            None => self.values().remove(&key(link, secret)),
        };
        Ok(())
    }

    async fn which_set(&self, link: &LinkId) -> Result<Vec<LinkSecret>, LinkError> {
        self.open()?;
        let values = self.values();
        Ok(LinkSecret::ALL
            .into_iter()
            .filter(|s| values.contains_key(&key(link, *s)))
            .collect())
    }

    async fn values_to_hide(&self) -> Vec<SecretText> {
        if self.open().is_err() {
            return Vec::new();
        }
        let others = self.others.lock().unwrap_or_else(|p| p.into_inner());
        self.values()
            .values()
            .chain(others.iter())
            .filter(|v| v.expose().chars().count() >= MIN_HIDDEN_CHARS)
            .cloned()
            .collect()
    }
}
