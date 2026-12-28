//! Where the remote backend's access key is kept: the OS keychain, one entry per data folder.
//!
//! The entry holds the key together with the origin it is for (`https://host[:port]`), as JSON, so
//! a key is never sent to an address it was not saved with, whatever happens to `remote.json`
//! (rewritten by another program, half a save, another install). Its account is named after the
//! data folder, so an installed app and a dev build, which keep their data apart, keep their keys
//! apart too.

use crate::remote_address::AccessKey;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use zeroize::{Zeroize, Zeroizing};

/// The keychain entry's service.
const SERVICE: &str = "Papote remote backend";

/// What the keychain entry says: the key and the origin it belongs to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Stored {
    /// `https://host[:port]`, as [`crate::remote_address::Address::https`] writes it.
    pub origin: String,
    /// The access key.
    pub key: AccessKey,
}

/// The sentence for an entry that is not a key and an origin.
const NOT_A_KEY: &str = "The keychain's entry for the remote backend is not a key.";

impl Stored {
    /// The entry's bytes: JSON `{"origin":"…","key":"…"}`. Zeroed when dropped.
    fn encode(&self) -> Zeroizing<Vec<u8>> {
        // The key is hex: nothing to escape. The origin is escaped by the serializer.
        let origin = serde_json::to_string(&self.origin).unwrap_or_default();
        Zeroizing::new(
            format!("{{\"origin\":{origin},\"key\":\"{}\"}}", self.key.expose()).into_bytes(),
        )
    }

    /// Reads an entry's bytes; the refusal never holds them.
    fn decode(bytes: &[u8]) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Raw {
            origin: String,
            key: String,
        }
        let mut raw: Raw = serde_json::from_slice(bytes).map_err(|_| NOT_A_KEY.to_owned())?;
        let key = AccessKey::parse(&raw.key).map_err(|_| NOT_A_KEY.to_owned());
        raw.key.zeroize();
        Ok(Self {
            origin: raw.origin,
            key: key?,
        })
    }
}

/// Where the access key is kept. Blocking. Errors never hold key material.
pub trait KeyStore: Send + Sync {
    /// The saved entry, `None` when there is none.
    fn get(&self) -> Result<Option<Stored>, String>;
    /// Saves the entry, replacing any.
    fn set(&self, entry: &Stored) -> Result<(), String>;
    /// Removes the entry (nothing when there is none).
    fn delete(&self) -> Result<(), String>;
}

/// The keychain account of the data folder `dir`: `access-key@` and the first 16 hex characters of
/// the SHA-256 of its canonical path (for a folder not made yet, its nearest existing parent's).
pub fn account_for(dir: &Path) -> String {
    let digest = Sha256::digest(canonical(dir).to_string_lossy().as_bytes());
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("access-key@{hex}")
}

/// `path` as the file system names it, even when its last parts do not exist yet.
fn canonical(path: &Path) -> PathBuf {
    if let Ok(real) = std::fs::canonicalize(path) {
        return real;
    }
    match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
            canonical(parent).join(name)
        }
        _ => path.to_path_buf(),
    }
}

/// The OS keychain (Windows Credential Manager, macOS Keychain, the Secret Service on Linux), at
/// the entry of one data folder.
#[derive(Debug, Clone)]
pub struct OsKeys {
    account: String,
}

impl OsKeys {
    /// The entry of the data folder `dir`.
    pub fn for_folder(dir: &Path) -> Self {
        Self {
            account: account_for(dir),
        }
    }

    fn entry(&self) -> Result<keyring::v1::Entry, String> {
        keyring::v1::Entry::new(SERVICE, &self.account).map_err(|e| said(&e))
    }
}

/// A keychain error as a sentence: its platform text names no key.
fn said(e: &keyring::v1::Error) -> String {
    match e {
        keyring::v1::Error::NoDefaultStore => "There is no OS keychain on this computer.".into(),
        keyring::v1::Error::BadEncoding(_) | keyring::v1::Error::BadDataFormat(..) => {
            NOT_A_KEY.into()
        }
        other => format!("The OS keychain refused: {other}."),
    }
}

impl KeyStore for OsKeys {
    fn get(&self) -> Result<Option<Stored>, String> {
        match self.entry()?.get_secret() {
            Ok(bytes) => Stored::decode(&Zeroizing::new(bytes)).map(Some),
            Err(keyring::v1::Error::NoEntry) => Ok(None),
            Err(e) => Err(said(&e)),
        }
    }

    fn set(&self, entry: &Stored) -> Result<(), String> {
        self.entry()?
            .set_secret(&entry.encode())
            .map_err(|e| said(&e))
    }

    fn delete(&self) -> Result<(), String> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::v1::Error::NoEntry) => Ok(()),
            Err(e) => Err(said(&e)),
        }
    }
}

/// A keychain in memory, for tests.
#[cfg(test)]
#[derive(Default)]
pub struct MemoryKeys(std::sync::Mutex<Option<Stored>>);

#[cfg(test)]
impl KeyStore for MemoryKeys {
    fn get(&self) -> Result<Option<Stored>, String> {
        Ok(self.0.lock().map_err(|e| e.to_string())?.clone())
    }

    fn set(&self, entry: &Stored) -> Result<(), String> {
        *self.0.lock().map_err(|e| e.to_string())? = Some(entry.clone());
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        *self.0.lock().map_err(|e| e.to_string())? = None;
        Ok(())
    }
}

#[cfg(test)]
#[path = "remote_keys_tests.rs"]
mod tests;
