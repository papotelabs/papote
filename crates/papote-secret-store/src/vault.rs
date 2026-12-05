//! Where the file key lives in `vault` mode: the OS vault (Windows Credential Manager, macOS
//! Keychain, the Secret Service on Linux) through `keyring`. Calls block: the store makes them
//! off the async threads.

use std::collections::BTreeMap;
use std::sync::Mutex;
use zeroize::Zeroizing;

/// The vault entries' service name.
pub const SERVICE: &str = "Papote secret store";

/// The vault could not be used. Its text never holds key material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VaultError(pub String);

/// A place for one key per account. Blocking.
pub trait KeyVault: Send + Sync {
    /// Whether the vault answers on this computer.
    fn available(&self) -> bool;
    /// The key of `account`, `None` when there is none.
    fn get(&self, account: &str) -> Result<Option<Zeroizing<Vec<u8>>>, VaultError>;
    /// Sets the key of `account`.
    fn set(&self, account: &str, key: &[u8]) -> Result<(), VaultError>;
    /// Removes the key of `account` (nothing when there is none).
    fn delete(&self, account: &str) -> Result<(), VaultError>;
}

/// The OS vault.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsVault;

/// A `keyring` error as text, never with the bytes some variants carry.
fn said(e: &keyring::v1::Error) -> VaultError {
    use keyring::v1::Error as E;
    VaultError(match e {
        E::BadEncoding(_) | E::BadDataFormat(..) => "the vault's entry is not a key".into(),
        E::PlatformFailure(_) | E::NoStorageAccess(_) => format!("the OS vault failed: {e}"),
        E::NoDefaultStore => "there is no OS vault on this computer".into(),
        _ => format!("the OS vault refused: {e}"),
    })
}

impl KeyVault for OsVault {
    fn available(&self) -> bool {
        if keyring::v1::Entry::store_status().is_err() {
            return false;
        }
        // An entry never set: answering "none" proves the vault is there.
        let probe = keyring::v1::Entry::new(SERVICE, "availability-check").map(|e| e.get_secret());
        matches!(probe, Ok(Ok(_)) | Ok(Err(keyring::v1::Error::NoEntry)))
    }

    fn get(&self, account: &str) -> Result<Option<Zeroizing<Vec<u8>>>, VaultError> {
        let entry = keyring::v1::Entry::new(SERVICE, account).map_err(|e| said(&e))?;
        match entry.get_secret() {
            Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
            Err(keyring::v1::Error::NoEntry) => Ok(None),
            Err(e) => Err(said(&e)),
        }
    }

    fn set(&self, account: &str, key: &[u8]) -> Result<(), VaultError> {
        let entry = keyring::v1::Entry::new(SERVICE, account).map_err(|e| said(&e))?;
        entry.set_secret(key).map_err(|e| said(&e))
    }

    fn delete(&self, account: &str) -> Result<(), VaultError> {
        let entry = keyring::v1::Entry::new(SERVICE, account).map_err(|e| said(&e))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::v1::Error::NoEntry) => Ok(()),
            Err(e) => Err(said(&e)),
        }
    }
}

/// A vault in memory, for tests and for checking the store without touching the OS vault.
/// `available: false` stands for a computer without one.
#[derive(Debug, Default)]
pub struct MemoryVault {
    unavailable: bool,
    keys: Mutex<BTreeMap<String, Vec<u8>>>,
}

impl MemoryVault {
    /// A vault that answers.
    pub fn new() -> Self {
        Self::default()
    }

    /// A computer without a vault.
    pub fn missing() -> Self {
        Self {
            unavailable: true,
            keys: Mutex::default(),
        }
    }

    /// How many keys it holds.
    pub fn len(&self) -> usize {
        self.keys.lock().map(|k| k.len()).unwrap_or(0)
    }

    /// Whether it holds no key.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Forgets every key, as when the person removes the entry by hand.
    pub fn clear(&self) {
        if let Ok(mut k) = self.keys.lock() {
            k.clear();
        }
    }

    fn check(&self) -> Result<(), VaultError> {
        if self.unavailable {
            Err(VaultError("there is no OS vault on this computer".into()))
        } else {
            Ok(())
        }
    }
}

impl KeyVault for MemoryVault {
    fn available(&self) -> bool {
        !self.unavailable
    }

    fn get(&self, account: &str) -> Result<Option<Zeroizing<Vec<u8>>>, VaultError> {
        self.check()?;
        let keys = self
            .keys
            .lock()
            .map_err(|_| VaultError("poisoned".into()))?;
        Ok(keys.get(account).cloned().map(Zeroizing::new))
    }

    fn set(&self, account: &str, key: &[u8]) -> Result<(), VaultError> {
        self.check()?;
        let mut keys = self
            .keys
            .lock()
            .map_err(|_| VaultError("poisoned".into()))?;
        keys.insert(account.to_owned(), key.to_vec());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), VaultError> {
        self.check()?;
        let mut keys = self
            .keys
            .lock()
            .map_err(|_| VaultError("poisoned".into()))?;
        keys.remove(account);
        Ok(())
    }
}
