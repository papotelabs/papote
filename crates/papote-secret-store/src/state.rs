//! The store's state in memory and the blocking steps that read, open and make its file:
//! called by [`crate::FileSecretStore`] off the async threads.

use crate::envelope::{
    CryptoError, Envelope, FORMAT, KdfParams, Key, Values, key_from, new_account, new_key,
    open_values, seal_values, unwrap_key, wrap_key,
};
use crate::file::{self, SyncFn, Written};
use crate::throttle::Throttle;
use crate::vault::KeyVault;
use papote_core::secret_store::{KeyMode, SecretStoreError, StoreProblem};
use std::path::Path;

/// The file key and the values, once opened.
#[derive(Clone)]
pub(crate) struct Opened {
    pub(crate) key: Key,
    pub(crate) values: Values,
}

pub(crate) struct State {
    /// Whether a file is on disk (read or not).
    pub(crate) exists: bool,
    /// The file, when it could be read.
    pub(crate) file: Option<Envelope>,
    /// Open: the store is unlocked.
    pub(crate) open: Option<Opened>,
    /// Why it cannot open by itself, and the words for it.
    pub(crate) problem: Option<(StoreProblem, String)>,
    /// Whether the OS vault answered when last asked.
    pub(crate) vault_available: bool,
    /// The delay after wrong master passwords.
    pub(crate) throttle: Throttle,
}

impl State {
    pub(crate) fn opened(&self) -> Result<&Opened, SecretStoreError> {
        if let Some(open) = &self.open {
            return Ok(open);
        }
        Err(match &self.problem {
            Some((StoreProblem::Unreadable, why)) => SecretStoreError::Unreadable(why.clone()),
            Some((_, why)) => SecretStoreError::NoVault(why.clone()),
            None => SecretStoreError::Locked,
        })
    }

    pub(crate) fn envelope(&self) -> Result<&Envelope, SecretStoreError> {
        self.file.as_ref().ok_or_else(|| match &self.problem {
            Some((_, why)) => SecretStoreError::Unreadable(why.clone()),
            None => SecretStoreError::Unreadable("the file was not read".into()),
        })
    }

    pub(crate) fn opened_as(&mut self, file: Envelope, open: Opened) {
        self.exists = true;
        self.file = Some(file);
        self.open = Some(open);
        self.problem = None;
    }

    /// Memory takes the file `made` put in place, then the caller hears whether it is sure to
    /// stay: [`SecretStoreError::NotDurable`] when its folder could not be flushed. Memory
    /// follows the file either way, so the next change seals over what is on disk.
    pub(crate) fn took(&mut self, made: Made) -> Result<(), SecretStoreError> {
        self.opened_as(made.env, made.open);
        match made.written {
            Written::Sure => Ok(()),
            Written::Unsure(why) => Err(SecretStoreError::NotDurable(why)),
        }
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, SecretStoreError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| SecretStoreError::Io(e.to_string()))
}

pub(crate) fn crypto(e: CryptoError) -> SecretStoreError {
    match e {
        CryptoError::Mismatch => {
            SecretStoreError::Unreadable("the file does not match its key".into())
        }
        CryptoError::Malformed(why) => SecretStoreError::Unreadable(why),
        CryptoError::Random(why) => SecretStoreError::Io(why),
    }
}

pub(crate) fn io(e: std::io::Error) -> SecretStoreError {
    SecretStoreError::Io(e.to_string())
}

/// Opens a `vault` file with the vault's key.
pub(crate) fn open_from_vault(
    env: &Envelope,
    vault: &dyn KeyVault,
) -> Result<Opened, (StoreProblem, String)> {
    let unreadable = |why: String| (StoreProblem::Unreadable, why);
    let account = env
        .vault_account
        .as_deref()
        .ok_or_else(|| unreadable("the file names no vault entry".into()))?;
    let bytes = match vault.get(account) {
        Ok(Some(bytes)) => bytes,
        Ok(None) => {
            return Err((
                StoreProblem::VaultKeyMissing,
                "the OS vault holds no key for this store".into(),
            ));
        }
        Err(e) => return Err((StoreProblem::VaultUnreachable, e.0)),
    };
    let key = key_from(&bytes).map_err(|_| unreadable("the vault's key is not 32 bytes".into()))?;
    let values = open_values(&key, &env.data)
        .map_err(|_| unreadable("the file does not open with the vault's key".into()))?;
    Ok(Opened { key, values })
}

/// Reads the file and, in `vault` mode, opens it.
pub(crate) fn load(path: &Path, vault: &dyn KeyVault) -> State {
    let vault_available = vault.available();
    let mut state = State {
        exists: false,
        file: None,
        open: None,
        problem: None,
        vault_available,
        throttle: Throttle::default(),
    };
    match file::read(path) {
        file::OnDisk::Missing => {}
        file::OnDisk::Unreadable(why) => {
            state.exists = true;
            state.problem = Some((StoreProblem::Unreadable, why));
        }
        file::OnDisk::Read(env) => {
            state.exists = true;
            if env.mode == KeyMode::Vault {
                match open_from_vault(&env, vault) {
                    Ok(open) => state.open = Some(open),
                    Err(problem) => state.problem = Some(problem),
                }
            }
            state.file = Some(env);
        }
    }
    state
}

/// A file a change put in place: what memory holds from now on, and whether the write is sure
/// to survive a power cut.
pub(crate) struct Made {
    pub(crate) env: Envelope,
    pub(crate) open: Opened,
    pub(crate) written: Written,
}

/// A new `vault` file holding `values`, under a new key kept in the vault. The key is removed
/// again only when the file was not put in place: an unsure write's file is the store's, and
/// only that key opens it.
pub(crate) fn create_vault(
    path: &Path,
    vault: &dyn KeyVault,
    sync: &SyncFn,
    values: Values,
) -> Result<Made, SecretStoreError> {
    let key = new_key().map_err(crypto)?;
    let account = new_account().map_err(crypto)?;
    vault
        .set(&account, key.as_ref())
        .map_err(|e| SecretStoreError::NoVault(e.0))?;
    let env = Envelope {
        format: FORMAT,
        mode: KeyMode::Vault,
        vault_account: Some(account.clone()),
        kdf: None,
        wrapped_key: None,
        data: seal_values(&key, &values).map_err(crypto)?,
    };
    let written = match file::write(path, &env, sync) {
        Ok(written) => written,
        Err(e) => {
            // The key of a file never written is of no use.
            let _ = vault.delete(&account);
            return Err(io(e));
        }
    };
    let open = Opened { key, values };
    Ok(Made { env, open, written })
}

/// A new `password` file holding `values`, under a new key wrapped by `password`.
pub(crate) fn create_password(
    path: &Path,
    password: &str,
    params: KdfParams,
    sync: &SyncFn,
    values: Values,
) -> Result<Made, SecretStoreError> {
    let key = new_key().map_err(crypto)?;
    let (kdf, wrapped) = wrap_key(&key, password, params).map_err(crypto)?;
    let env = Envelope {
        format: FORMAT,
        mode: KeyMode::Password,
        vault_account: None,
        kdf: Some(kdf),
        wrapped_key: Some(wrapped),
        data: seal_values(&key, &values).map_err(crypto)?,
    };
    let written = file::write(path, &env, sync).map_err(io)?;
    let open = Opened { key, values };
    Ok(Made { env, open, written })
}

/// Opens a `password` file with `password`.
pub(crate) fn open_with_password(
    env: &Envelope,
    password: &str,
) -> Result<Opened, SecretStoreError> {
    let (Some(kdf), Some(wrapped)) = (&env.kdf, &env.wrapped_key) else {
        return Err(SecretStoreError::Unreadable(
            "the file has no wrapped key".into(),
        ));
    };
    let key = unwrap_key(kdf, wrapped, password).map_err(|e| match e {
        CryptoError::Mismatch => SecretStoreError::WrongPassword,
        other => crypto(other),
    })?;
    let values = open_values(&key, &env.data).map_err(crypto)?;
    Ok(Opened { key, values })
}
