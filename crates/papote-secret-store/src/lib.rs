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
//! - Nothing here logs; errors carry no value, key or password.

pub mod envelope;
mod file;
mod state;
pub mod vault;

#[cfg(test)]
mod tests;

use async_trait::async_trait;
use envelope::{KdfParams, Values, seal_values};
use papote_core::secret_store::{
    KeyMode, SecretKey, SecretStore, SecretStoreError, SecretStoreStatus, SecretText, StoreProblem,
};
use state::{
    State, blocking, create_password, create_vault, crypto, io, load, open_from_vault,
    open_with_password,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use vault::KeyVault;
use zeroize::Zeroizing;

/// The store's file name in the app data folder.
pub const FILE_NAME: &str = "secrets.json";

/// The local store: the file at a path, a vault, and the cost of new derivations.
pub struct FileSecretStore {
    path: PathBuf,
    vault: Arc<dyn KeyVault>,
    params: KdfParams,
    state: tokio::sync::Mutex<State>,
}

impl FileSecretStore {
    /// The store whose file is `path` (usually `<app data>/`[`FILE_NAME`]), its key in `vault`
    /// in `vault` mode, new master passwords derived at `params`. Reads the file and, in
    /// `vault` mode, opens it; never fails: a file it cannot open is reported in
    /// [`SecretStoreStatus::problem`].
    pub async fn open(path: PathBuf, vault: Arc<dyn KeyVault>, params: KdfParams) -> Self {
        let (p, v) = (path.clone(), vault.clone());
        let state = blocking(move || load(&p, &*v))
            .await
            .unwrap_or_else(|e| State {
                exists: true,
                file: None,
                open: None,
                problem: Some((StoreProblem::Unreadable, e.to_string())),
                vault_available: false,
            });
        Self {
            path,
            vault,
            params,
            state: tokio::sync::Mutex::new(state),
        }
    }

    /// The file's path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[async_trait]
impl SecretStore for FileSecretStore {
    async fn status(&self) -> SecretStoreStatus {
        let st = self.state.lock().await;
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
        let st = self.state.lock().await;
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
        let mut st = self.state.lock().await;
        let name = key.to_string();
        if !st.exists {
            let Some(value) = value else {
                return Ok(());
            };
            if !st.vault_available {
                return Err(SecretStoreError::NoPassword);
            }
            let values = Values::from([(name, Zeroizing::new(value.expose().to_owned()))]);
            let (path, vault) = (self.path.clone(), self.vault.clone());
            let (env, open) = blocking(move || create_vault(&path, &*vault, values)).await??;
            st.opened_as(env, open);
            return Ok(());
        }
        let mut open = st.opened()?.clone();
        let changed = match value {
            Some(v) => {
                open.values
                    .insert(name, Zeroizing::new(v.expose().to_owned()));
                true
            }
            None => open.values.remove(&name).is_some(),
        };
        if !changed {
            return Ok(());
        }
        let mut env = st.envelope()?.clone();
        let path = self.path.clone();
        let (env, open) = blocking(move || {
            env.data = seal_values(&open.key, &open.values).map_err(crypto)?;
            file::write(&path, &env).map_err(io)?;
            Ok::<_, SecretStoreError>((env, open))
        })
        .await??;
        st.opened_as(env, open);
        Ok(())
    }

    async fn keys(&self) -> Result<Vec<SecretKey>, SecretStoreError> {
        let st = self.state.lock().await;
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
        let mut st = self.state.lock().await;
        if !st.exists {
            return Err(SecretStoreError::NoPassword);
        }
        let env = st.envelope()?.clone();
        if env.mode == KeyMode::Vault {
            let vault = self.vault.clone();
            let e = env.clone();
            match blocking(move || open_from_vault(&e, &*vault)).await? {
                Ok(open) => st.opened_as(env, open),
                Err(problem) => {
                    st.problem = Some(problem);
                    return Err(st.opened().err().unwrap_or(SecretStoreError::Locked));
                }
            }
            return Ok(());
        }
        let password = Zeroizing::new(password.expose().to_owned());
        let e = env.clone();
        let open = blocking(move || open_with_password(&e, &password)).await??;
        st.opened_as(env, open);
        Ok(())
    }

    async fn lock(&self) -> Result<(), SecretStoreError> {
        let mut st = self.state.lock().await;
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
        let mut st = self.state.lock().await;
        let new = Zeroizing::new(new.expose().to_owned());
        let current = current.map(|c| Zeroizing::new(c.expose().to_owned()));
        let (path, params, vault) = (self.path.clone(), self.params, self.vault.clone());
        if !st.exists {
            let (env, open) =
                blocking(move || create_password(&path, &new, params, Values::new())).await??;
            st.opened_as(env, open);
            return Ok(());
        }
        let env = st.envelope()?.clone();
        let opened = st.open.clone();
        if env.mode == KeyMode::Vault {
            let values = st.opened()?.values.clone();
            let old = env.vault_account.clone();
            let (env, open) = blocking(move || {
                let made = create_password(&path, &new, params, values)?;
                // Best effort: the key left behind no longer opens the file.
                if let Some(old) = old {
                    let _ = vault.delete(&old);
                }
                Ok::<_, SecretStoreError>(made)
            })
            .await??;
            st.opened_as(env, open);
            return Ok(());
        }
        let current = current.ok_or(SecretStoreError::WrongPassword)?;
        let (env, open) = blocking(move || {
            let checked = open_with_password(&env, &current)?;
            let values = opened.map_or(checked.values, |o| o.values);
            create_password(&path, &new, params, values)
        })
        .await??;
        st.opened_as(env, open);
        Ok(())
    }

    async fn use_vault(&self, password: Option<&SecretText>) -> Result<(), SecretStoreError> {
        let mut st = self.state.lock().await;
        let vault = self.vault.clone();
        let probe = vault.clone();
        st.vault_available = blocking(move || probe.available()).await?;
        if !st.vault_available {
            return Err(SecretStoreError::NoVault(
                "there is no OS vault on this computer".into(),
            ));
        }
        let path = self.path.clone();
        if !st.exists {
            let (env, open) =
                blocking(move || create_vault(&path, &*vault, Values::new())).await??;
            st.opened_as(env, open);
            return Ok(());
        }
        let env = st.envelope()?.clone();
        if env.mode == KeyMode::Vault {
            if st.open.is_some() {
                return Ok(());
            }
            drop(st);
            return self.unlock(&SecretText::new(String::new())).await;
        }
        let values = match (&st.open, password) {
            (Some(open), _) => open.values.clone(),
            (None, Some(password)) => {
                let password = Zeroizing::new(password.expose().to_owned());
                blocking(move || open_with_password(&env, &password))
                    .await??
                    .values
            }
            (None, None) => return Err(SecretStoreError::Locked),
        };
        let (env, open) = blocking(move || create_vault(&path, &*vault, values)).await??;
        st.opened_as(env, open);
        Ok(())
    }
}
