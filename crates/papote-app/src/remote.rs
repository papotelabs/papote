//! The remote backend setting: use a `papote-server` running elsewhere instead of the sidecar.
//!
//! Where it comes from, strongest first:
//!
//! 1. The environment: `PAPOTE_REMOTE_URL` (`https://host[:port]`) and `PAPOTE_REMOTE_KEY_FILE`
//!    (a file holding the access key). Nothing is saved; for scripts and tests.
//! 2. The saved setting: the address in `remote.json` in the app's data folder, the access key
//!    in the OS keychain ([`KeyStore`]). Never the key in a file, a log, an argument or an error.
//!
//! All of it is behind the experimental `remoteBackend` flag (`experimental.json`, read at start):
//! while it is off both are ignored, whatever is set, and the app runs its own sidecar
//! ([`Remote::resolve_enabled`]).
//!
//! With neither, the app runs its own sidecar. A setting that is there but unusable (a key file
//! that cannot be read, a key missing from the keychain) is [`Resolved::Broken`]: the app starts
//! no sidecar and `launch` says why, rather than quietly running a local backend the person did
//! not ask for.

use crate::remote_address::{AccessKey, Address, parse_address};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The environment variable naming the remote backend's address.
pub const ENV_URL: &str = "PAPOTE_REMOTE_URL";
/// The environment variable naming the file that holds the remote backend's access key.
pub const ENV_KEY_FILE: &str = "PAPOTE_REMOTE_KEY_FILE";

/// The address file's name, in the app's data folder.
const FILE_NAME: &str = "remote.json";
/// The keychain entry's service and account.
const SERVICE: &str = "Papote remote backend";
const ACCOUNT: &str = "access-key";
/// A key file is a few dozen bytes; a bigger one is not one.
const MAX_KEY_FILE: u64 = 4096;

/// Where the access key is kept. Blocking. Errors never hold key material.
pub trait KeyStore: Send + Sync {
    /// The saved key, `None` when there is none.
    fn get(&self) -> Result<Option<AccessKey>, String>;
    /// Saves the key, replacing any.
    fn set(&self, key: &AccessKey) -> Result<(), String>;
    /// Removes the key (nothing when there is none).
    fn delete(&self) -> Result<(), String>;
}

/// The OS keychain (Windows Credential Manager, macOS Keychain, the Secret Service on Linux).
#[derive(Debug, Default, Clone, Copy)]
pub struct OsKeys;

/// A keychain error as a sentence: its platform text names no key.
fn said(e: &keyring::v1::Error) -> String {
    match e {
        keyring::v1::Error::NoDefaultStore => "There is no OS keychain on this computer.".into(),
        keyring::v1::Error::BadEncoding(_) | keyring::v1::Error::BadDataFormat(..) => {
            "The keychain's entry for the remote backend is not a key.".into()
        }
        other => format!("The OS keychain refused: {other}."),
    }
}

impl KeyStore for OsKeys {
    fn get(&self) -> Result<Option<AccessKey>, String> {
        let entry = keyring::v1::Entry::new(SERVICE, ACCOUNT).map_err(|e| said(&e))?;
        match entry.get_secret() {
            Ok(bytes) => {
                let text = String::from_utf8(bytes)
                    .map_err(|_| "The keychain's entry for the remote backend is not a key.")?;
                AccessKey::parse(&text)
                    .map(Some)
                    .map_err(|_| "The keychain's entry for the remote backend is not a key.".into())
            }
            Err(keyring::v1::Error::NoEntry) => Ok(None),
            Err(e) => Err(said(&e)),
        }
    }

    fn set(&self, key: &AccessKey) -> Result<(), String> {
        let entry = keyring::v1::Entry::new(SERVICE, ACCOUNT).map_err(|e| said(&e))?;
        entry
            .set_secret(key.expose().as_bytes())
            .map_err(|e| said(&e))
    }

    fn delete(&self) -> Result<(), String> {
        let entry = keyring::v1::Entry::new(SERVICE, ACCOUNT).map_err(|e| said(&e))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::v1::Error::NoEntry) => Ok(()),
            Err(e) => Err(said(&e)),
        }
    }
}

/// A keychain in memory, for tests.
#[cfg(test)]
#[derive(Default)]
pub struct MemoryKeys(std::sync::Mutex<Option<AccessKey>>);

#[cfg(test)]
impl KeyStore for MemoryKeys {
    fn get(&self) -> Result<Option<AccessKey>, String> {
        Ok(self.0.lock().map_err(|e| e.to_string())?.clone())
    }

    fn set(&self, key: &AccessKey) -> Result<(), String> {
        *self.0.lock().map_err(|e| e.to_string())? = Some(key.clone());
        Ok(())
    }

    fn delete(&self) -> Result<(), String> {
        *self.0.lock().map_err(|e| e.to_string())? = None;
        Ok(())
    }
}

/// The two environment variables, as read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Env {
    /// `PAPOTE_REMOTE_URL`.
    pub url: Option<String>,
    /// `PAPOTE_REMOTE_KEY_FILE`.
    pub key_file: Option<PathBuf>,
}

impl Env {
    /// Reads the process's environment; an empty value is no value.
    pub fn from_process() -> Self {
        let read = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        Self {
            url: read(ENV_URL).map(|v| v.to_string_lossy().into_owned()),
            key_file: read(ENV_KEY_FILE).map(PathBuf::from),
        }
    }
}

/// Where the active setting came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// The environment variables.
    Env,
    /// The saved setting.
    Saved,
}

/// What the app should connect to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// No remote backend: the app's own sidecar.
    Local,
    /// A remote backend.
    Remote {
        /// Its address.
        address: Address,
        /// The access key.
        key: AccessKey,
        /// Where the setting is from.
        source: Source,
    },
    /// A remote backend is set but unusable; the sentence says why. No sidecar is started.
    Broken(String),
}

/// The address file's content.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    address: Option<String>,
}

/// The remote backend setting of one data folder, with its keychain.
#[derive(Clone)]
pub struct Remote {
    file: PathBuf,
    /// The server's `experimental.json` in the same folder, for the `remoteBackend` flag.
    flags_file: PathBuf,
    keys: Arc<dyn KeyStore>,
    env: Env,
}

impl Remote {
    /// The setting kept in `data_dir`, its key in `keys`, with `env` over it.
    pub fn new(data_dir: &Path, keys: Arc<dyn KeyStore>, env: Env) -> Self {
        Self {
            file: data_dir.join(FILE_NAME),
            flags_file: data_dir.join(papote_core::experimental::FILE_NAME),
            keys,
            env,
        }
    }

    /// Whether the experimental `remoteBackend` flag is on in `experimental.json`, read now
    /// (a missing or damaged file reads as off; the damage is the updates flag's to report).
    /// Blocking.
    pub fn enabled(&self) -> bool {
        crate::experimental_flag::load(&self.flags_file)
            .0
            .remote_backend
    }

    /// What the app connects to if it started now: [`Remote::resolve`] while the flag is on,
    /// else [`Resolved::Local`], whatever is saved or in the environment. Blocking.
    pub fn resolve_enabled(&self) -> Resolved {
        if self.enabled() {
            self.resolve()
        } else {
            Resolved::Local
        }
    }

    /// Whether a saved or environment setting exists that the flag being off keeps unused.
    /// Blocking.
    pub fn set_aside(&self) -> bool {
        !self.enabled() && self.resolve() != Resolved::Local
    }

    /// What the app connects to now: the environment, else the saved setting, else local.
    /// Blocking (a file and the keychain).
    pub fn resolve(&self) -> Resolved {
        if let Some(url) = &self.env.url {
            return self.resolve_env(url);
        }
        let address = match self.saved_address() {
            Ok(None) => return Resolved::Local,
            Ok(Some(address)) => address,
            Err(why) => return Resolved::Broken(why),
        };
        match self.keys.get() {
            Ok(Some(key)) => Resolved::Remote {
                address,
                key,
                source: Source::Saved,
            },
            Ok(None) => Resolved::Broken(
                "The remote backend's access key is missing from the OS keychain: set the remote backend again, or clear it.".into(),
            ),
            Err(why) => Resolved::Broken(why),
        }
    }

    fn resolve_env(&self, url: &str) -> Resolved {
        let broken = |why: String| Resolved::Broken(format!("{ENV_URL}: {why}"));
        let address = match parse_address(url) {
            Ok(a) => a,
            Err(why) => return broken(why),
        };
        let Some(file) = &self.env.key_file else {
            return broken(format!("{ENV_KEY_FILE} is not set."));
        };
        match read_key_file(file) {
            Ok(key) => Resolved::Remote {
                address,
                key,
                source: Source::Env,
            },
            Err(why) => broken(why),
        }
    }

    /// The saved address: `None` when there is none.
    pub fn saved_address(&self) -> Result<Option<Address>, String> {
        let text = match std::fs::read_to_string(&self.file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{} could not be read: {e}", self.file.display())),
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let saved: Saved = serde_json::from_str(text)
            .map_err(|e| format!("{FILE_NAME} could not be read: {e}"))?;
        match saved.address {
            None => Ok(None),
            Some(address) => parse_address(&address)
                .map(Some)
                .map_err(|why| format!("{FILE_NAME}: {why}")),
        }
    }

    /// Whether a key is saved in the keychain.
    pub fn key_saved(&self) -> Result<bool, String> {
        self.keys.get().map(|k| k.is_some())
    }

    /// Saves `address` and, when given, `key`; without one the saved key stays, which needs one to
    /// exist and the address to keep its origin (scheme, host and port: [`Address`] is
    /// normalised, so equality is origin equality). The saved key never goes to another host: a
    /// new address comes with a new key.
    ///
    /// Address and key change together: the address file is written aside first, then the key
    /// is set, then the file is moved over; a failure puts the previous key back, so the new key
    /// is never paired with the old address.
    pub fn save(&self, address: &Address, key: Option<&AccessKey>) -> Result<(), String> {
        // With a new key, an unreadable old entry only means nothing to put back.
        let previous_key = match key {
            Some(_) => self.keys.get().ok().flatten(),
            None => self.keys.get()?,
        };
        if key.is_none() {
            if previous_key.is_none() {
                return Err("Enter the access key: none is saved yet.".into());
            }
            if !matches!(self.saved_address(), Ok(Some(old)) if &old == address) {
                return Err("Type the access key again for a new address.".into());
            }
        }
        let text = serde_json::to_string_pretty(&Saved {
            address: Some(address.https()),
        })
        .map_err(|e| e.to_string())?;
        let tmp = stage(&self.file, &text)?;
        let Some(key) = key else {
            return commit(&tmp, &self.file);
        };
        if let Err(why) = self.keys.set(key) {
            let _ = std::fs::remove_file(&tmp);
            return Err(why);
        }
        commit(&tmp, &self.file).inspect_err(|_| {
            // Best effort: the failure to report is the file's.
            let _ = match &previous_key {
                Some(old) => self.keys.set(old),
                None => self.keys.delete(),
            };
        })
    }

    /// Forgets the saved address and key.
    pub fn clear(&self) -> Result<(), String> {
        self.keys.delete()?;
        match std::fs::remove_file(&self.file) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("{} could not be removed: {e}", self.file.display())),
        }
    }
}

/// Reads an access key from the file named by the environment. The error names the file, never
/// its content.
fn read_key_file(path: &Path) -> Result<AccessKey, String> {
    let shown = path.display();
    let meta = std::fs::metadata(path).map_err(|e| format!("{shown} could not be read: {e}"))?;
    if !meta.is_file() || meta.len() > MAX_KEY_FILE {
        return Err(format!("{shown} is not a key file."));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("{shown} could not be read: {e}"))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{shown} is not a key file."))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    AccessKey::parse(text).map_err(|why| format!("{shown}: {why}"))
}

/// Writes `text` beside `path` and returns that temporary file, for [`commit`].
fn stage(path: &Path, text: &str) -> Result<PathBuf, String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("{} could not be created: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)
        .map_err(|e| format!("{} could not be written: {e}", tmp.display()))?;
    Ok(tmp)
}

/// Renames the staged `tmp` over `path`, so a crash leaves no half a file. A failure removes it.
fn commit(tmp: &Path, path: &Path) -> Result<(), String> {
    std::fs::rename(tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(tmp);
        format!("{} could not be written: {e}", path.display())
    })
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "remote_hostile_tests.rs"]
mod hostile_tests;

#[cfg(test)]
#[path = "remote_origin_tests.rs"]
mod origin_tests;
