//! The store's changes: setting a value, the master password, the mode. Each holds the
//! state's lock from its first read to its last write and runs in a task of its own
//! ([`detached`]), so the file and memory move together even when the caller stops waiting.

use crate::Inner;
use crate::envelope::{Values, seal_values};
use crate::file::{self, Written};
use crate::state::{
    Made, blocking, create_password, create_vault, crypto, io, open_from_vault, open_with_password,
};
use papote_core::secret_store::{KeyMode, SecretStoreError};
use std::sync::Arc;
use zeroize::Zeroizing;

/// Runs `change` in a task of its own and waits for its result.
///
/// A change writes the file, then swaps the state in memory. Awaited in place, it would stop
/// between the two when the caller's future is dropped (the server drops a request's future
/// when its connection closes) while its blocking write still lands: the next change would
/// then seal with the old key, or over values memory never saw. A spawned task runs to its
/// end whatever happens to the caller.
pub(crate) async fn detached<T: Send + 'static>(
    change: impl Future<Output = Result<T, SecretStoreError>> + Send + 'static,
) -> Result<T, SecretStoreError> {
    tokio::spawn(change)
        .await
        .map_err(|e| SecretStoreError::Io(e.to_string()))?
}

impl Inner {
    /// Sets (`Some`) or clears (`None`) the value `name`.
    pub(crate) async fn put(
        self: Arc<Self>,
        name: String,
        value: Option<Zeroizing<String>>,
    ) -> Result<(), SecretStoreError> {
        let mut st = self.state.lock().await;
        if !st.exists {
            let Some(value) = value else {
                return Ok(());
            };
            if !st.vault_available {
                return Err(SecretStoreError::NoPassword);
            }
            let values = Values::from([(name, value)]);
            let (path, vault, sync) = (self.path.clone(), self.vault.clone(), self.sync.clone());
            let made = blocking(move || create_vault(&path, &*vault, &*sync, values)).await??;
            return st.took(made);
        }
        let mut open = st.opened()?.clone();
        let changed = match value {
            Some(v) => {
                open.values.insert(name, v);
                true
            }
            None => open.values.remove(&name).is_some(),
        };
        if !changed {
            return Ok(());
        }
        let mut env = st.envelope()?.clone();
        let (path, sync) = (self.path.clone(), self.sync.clone());
        let made = blocking(move || {
            env.data = seal_values(&open.key, &open.values).map_err(crypto)?;
            let written = file::write(&path, &env, &*sync).map_err(io)?;
            Ok::<_, SecretStoreError>(Made { env, open, written })
        })
        .await??;
        st.took(made)
    }

    /// Opens the store: with the vault's key in `vault` mode (`password` unused), with
    /// `password` in `password` mode. Writes nothing.
    pub(crate) async fn unlock(&self, password: Zeroizing<String>) -> Result<(), SecretStoreError> {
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
        st.throttle.check(self.clock.now())?;
        let e = env.clone();
        let tried = blocking(move || open_with_password(&e, &password)).await?;
        st.throttle.record(self.clock.now(), &tried);
        st.opened_as(env, tried?);
        Ok(())
    }

    /// Sets the master password (`current` needed when one is set), under a new file key.
    pub(crate) async fn set_password(
        self: Arc<Self>,
        current: Option<Zeroizing<String>>,
        new: Zeroizing<String>,
    ) -> Result<(), SecretStoreError> {
        let mut st = self.state.lock().await;
        let (path, params, sync) = (self.path.clone(), self.params, self.sync.clone());
        if !st.exists {
            let made =
                blocking(move || create_password(&path, &new, params, &*sync, Values::new()))
                    .await??;
            return st.took(made);
        }
        let env = st.envelope()?.clone();
        let opened = st.open.clone();
        if env.mode == KeyMode::Vault {
            let values = st.opened()?.values.clone();
            let old = env.vault_account.clone();
            let made =
                blocking(move || create_password(&path, &new, params, &*sync, values)).await??;
            let sure = made.written == Written::Sure;
            let told = st.took(made);
            // Only now that memory holds the new file, and only once it is sure to stay: a
            // power cut after an unsure write may bring back the old file, which only the old
            // key opens. Best effort: the key left behind no longer opens anything.
            if let (true, Some(old)) = (sure, old) {
                let vault = self.vault.clone();
                let _ = blocking(move || vault.delete(&old)).await;
            }
            return told;
        }
        let current = current.ok_or(SecretStoreError::WrongPassword)?;
        st.throttle.check(self.clock.now())?;
        // A write that is unsure still answers `Ok` here: the password was right.
        let done = blocking(move || {
            let checked = open_with_password(&env, &current)?;
            let values = opened.map_or(checked.values, |o| o.values);
            create_password(&path, &new, params, &*sync, values)
        })
        .await?;
        st.throttle.record(self.clock.now(), &done);
        st.took(done?)
    }

    /// Moves the file key into the OS vault, under a new file key. A `password` store, locked
    /// or not, needs its `password`: the vault takes the place of the master password.
    pub(crate) async fn use_vault(
        self: Arc<Self>,
        password: Option<Zeroizing<String>>,
    ) -> Result<(), SecretStoreError> {
        let mut st = self.state.lock().await;
        let vault = self.vault.clone();
        let probe = vault.clone();
        st.vault_available = blocking(move || probe.available()).await?;
        if !st.vault_available {
            return Err(SecretStoreError::NoVault(
                "there is no OS vault on this computer".into(),
            ));
        }
        let (path, sync) = (self.path.clone(), self.sync.clone());
        if !st.exists {
            let made =
                blocking(move || create_vault(&path, &*vault, &*sync, Values::new())).await??;
            return st.took(made);
        }
        let env = st.envelope()?.clone();
        if env.mode == KeyMode::Vault {
            if st.open.is_some() {
                return Ok(());
            }
            drop(st);
            return self.unlock(Zeroizing::new(String::new())).await;
        }
        // Leaving `password` mode drops the master password, so it is checked every time,
        // the store unlocked or not.
        let Some(password) = password else {
            return Err(if st.open.is_some() {
                SecretStoreError::WrongPassword
            } else {
                SecretStoreError::Locked
            });
        };
        st.throttle.check(self.clock.now())?;
        let tried = blocking(move || open_with_password(&env, &password)).await?;
        st.throttle.record(self.clock.now(), &tried);
        let checked = tried?;
        let values = st
            .open
            .as_ref()
            .map_or(checked.values, |open| open.values.clone());
        let made = blocking(move || create_vault(&path, &*vault, &*sync, values)).await??;
        st.took(made)
    }
}
