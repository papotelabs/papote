//! Papote's local secret store (wiki: Secrets): **one encrypted file** in the app data folder,
//! its key in the **OS vault** by default, or wrapped by a **master password** when there is
//! no vault or the person chooses one. Implements the core's
//! [`papote_core::secret_store::SecretStore`].
//!
//! - The file's format and cryptography are in [`envelope`]: XChaCha20-Poly1305 for the
//!   values (names included), Argon2id for the master password. The file never holds a value
//!   or a name in clear.
//! - In `password` mode the store is locked at start; reads then answer
//!   [`SecretStoreError::Locked`], never "not set".
//! - Every change of mode or password draws a **new file key** and seals the values again, so
//!   a key left behind (an old vault entry that could not be removed) opens nothing.
//! - Writes are atomic ([`file::write`]). Slow or blocking work (Argon2id, the disk, the
//!   vault) runs off the async threads.
//! - A write whose new file is in place but whose folder could not be flushed is a change
//!   made: memory follows the file, its vault key stays, and the caller hears
//!   [`SecretStoreError::NotDurable`]. Only a write that fails before the rename changes nothing.
//! - A change (a value, the password, the mode) runs in a task of its own ([`change`]), so a
//!   caller that stops waiting (a request cancelled by a closed connection) never leaves the
//!   file and memory apart.
//! - Nothing here logs; errors carry no value, key or password.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod change;
pub mod envelope;
mod file;
mod state;
pub mod throttle;
pub mod vault;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cancel;
#[cfg(test)]
mod tests_security;
#[cfg(test)]
mod tests_unsure;

use async_trait::async_trait;
use change::detached;
use envelope::KdfParams;
use papote_core::secret_store::{
    KeyMode, SecretKey, SecretStore, SecretStoreError, SecretStoreStatus, SecretText, StoreProblem,
};
use state::{State, blocking, load};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use throttle::{Clock, SystemClock, Throttle};
use vault::KeyVault;
use zeroize::Zeroizing;

/// The store's file name in the app data folder.
pub const FILE_NAME: &str = "secrets.json";

/// The local store: the file at a path, a vault, and the cost of new derivations.
pub struct FileSecretStore {
    inner: Arc<Inner>,
}

/// What the store and its change tasks share: a change holds `state`'s lock from its first
/// read to its last write, in a task that outlives the caller.
pub(crate) struct Inner {
    pub(crate) path: PathBuf,
    pub(crate) vault: Arc<dyn KeyVault>,
    pub(crate) params: KdfParams,
    pub(crate) clock: Arc<dyn Clock>,
    /// Flushes the file's folder after a write: the OS's, or in tests one that fails.
    pub(crate) sync: file::FolderSync,
    pub(crate) state: tokio::sync::Mutex<State>,
}

impl FileSecretStore {
    /// The store whose file is `path` (usually `<app data>/`[`FILE_NAME`]), its key in `vault`
    /// in `vault` mode, new master passwords derived at `params`. Reads the file and, in
    /// `vault` mode, opens it; never fails: a file it cannot open is reported in
    /// [`SecretStoreStatus::problem`].
    pub async fn open(path: PathBuf, vault: Arc<dyn KeyVault>, params: KdfParams) -> Self {
        Self::open_with_clock(path, vault, params, Arc::new(SystemClock)).await
    }

    /// [`FileSecretStore::open`] with `clock` timing the delay after wrong passwords.
    pub async fn open_with_clock(
        path: PathBuf,
        vault: Arc<dyn KeyVault>,
        params: KdfParams,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self::open_with_sync(path, vault, params, clock, file::os_folder_sync()).await
    }

    /// [`FileSecretStore::open_with_clock`] with `sync` flushing the folder after each write.
    pub(crate) async fn open_with_sync(
        path: PathBuf,
        vault: Arc<dyn KeyVault>,
        params: KdfParams,
        clock: Arc<dyn Clock>,
        sync: file::FolderSync,
    ) -> Self {
        let (p, v) = (path.clone(), vault.clone());
        let state = blocking(move || load(&p, &*v))
            .await
            .unwrap_or_else(|e| State {
                exists: true,
                file: None,
                open: None,
                problem: Some((StoreProblem::Unreadable, e.to_string())),
                vault_available: false,
                throttle: Throttle::default(),
            });
        Self {
            inner: Arc::new(Inner {
                path,
                vault,
                params,
                clock,
                sync,
                state: tokio::sync::Mutex::new(state),
            }),
        }
    }

    /// The file's path.
    pub fn path(&self) -> &Path {
        &self.inner.path
    }
}

/// A text the store keeps a copy of, wiped when dropped.
fn owned(text: &SecretText) -> Zeroizing<String> {
    Zeroizing::new(text.expose().to_owned())
}

#[async_trait]
impl SecretStore for FileSecretStore {
    async fn status(&self) -> SecretStoreStatus {
        let st = self.inner.state.lock().await;
        let default_mode = if st.vault_available {
            KeyMode::Vault
        } else {
            KeyMode::Password
        };
        SecretStoreStatus {
            mode: st.file.as_ref().map_or(default_mode, |f| f.mode),
            locked: if st.exists {
                st.open.is_none()
            } else {
                !st.vault_available
            },
            vault_available: st.vault_available,
            created: st.exists,
            problem: st.problem.as_ref().map(|(p, _)| *p),
        }
    }

    async fn get(&self, key: &SecretKey) -> Result<Option<SecretText>, SecretStoreError> {
        let st = self.inner.state.lock().await;
        if !st.exists {
            return Ok(None);
        }
        let open = st.opened()?;
        Ok(open
            .values
            .get(&key.to_string())
            .map(|v| SecretText::new(v.as_str())))
    }

    async fn put(
        &self,
        key: &SecretKey,
        value: Option<&SecretText>,
    ) -> Result<(), SecretStoreError> {
        let inner = self.inner.clone();
        let (name, value) = (key.to_string(), value.map(owned));
        detached(async move { inner.put(name, value).await }).await
    }

    async fn keys(&self) -> Result<Vec<SecretKey>, SecretStoreError> {
        let st = self.inner.state.lock().await;
        if !st.exists {
            return Ok(Vec::new());
        }
        Ok(st
            .opened()?
            .values
            .keys()
            .filter_map(|k| SecretKey::parse(k))
            .collect())
    }

    async fn unlock(&self, password: &SecretText) -> Result<(), SecretStoreError> {
        // Writes nothing: a cancelled unlock leaves the store as locked as it was.
        self.inner.unlock(owned(password)).await
    }

    async fn lock(&self) -> Result<(), SecretStoreError> {
        let mut st = self.inner.state.lock().await;
        if !st.exists {
            return Err(SecretStoreError::NoPassword);
        }
        if st.envelope()?.mode != KeyMode::Password {
            return Err(SecretStoreError::NotPasswordMode);
        }
        st.open = None;
        Ok(())
    }

    async fn set_password(
        &self,
        current: Option<&SecretText>,
        new: &SecretText,
    ) -> Result<(), SecretStoreError> {
        let inner = self.inner.clone();
        let (current, new) = (current.map(owned), owned(new));
        detached(async move { inner.set_password(current, new).await }).await
    }

    async fn use_vault(&self, password: Option<&SecretText>) -> Result<(), SecretStoreError> {
        let inner = self.inner.clone();
        let password = password.map(owned);
        detached(async move { inner.use_vault(password).await }).await
    }
}
