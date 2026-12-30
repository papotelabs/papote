//! The secret store (wiki: Secrets): one interface, so the local store (one encrypted file, its
//! key in the OS vault or wrapped by a master password, `papote-secret-store`) and a hosted one
//! later are interchangeable. The core keeps the rules ([`service::SecretService`]): which keys
//! exist, which secrets a plugin declares, what the shell sees (names, never values), and the
//! "locked" answer; the adapter keeps the bytes.
//!
//! Values are [`SecretText`], whose `Debug` never prints them, so a value logged by mistake
//! through a `{:?}` shows as redacted.

mod accounts;
mod links;
pub mod service;

#[cfg(any(test, feature = "fakes"))]
pub mod fake;

#[cfg(test)]
mod service_tests;
#[cfg(test)]
mod service_unsure_tests;

use crate::plugin::names::PluginId;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Most bytes of a secret's value: a token, a key file, a connection string.
pub const MAX_VALUE_BYTES: usize = 64 * 1024;

/// Fewest characters of a master password.
pub const MIN_PASSWORD_CHARS: usize = 8;

/// Where the store's file key is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "SecretKeyMode")]
pub enum KeyMode {
    /// In the OS vault (Windows Credential Manager, macOS Keychain, Secret Service): the store
    /// opens by itself at start.
    Vault,
    /// Wrapped by a master password: the store is locked at start until the person unlocks it.
    Password,
}

/// Why the store cannot be opened although nothing was asked of the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "SecretStoreProblem")]
pub enum StoreProblem {
    /// The file says its key is in the OS vault, and the vault answers but holds no such key
    /// (removed by hand, or the file was copied from another computer).
    VaultKeyMissing,
    /// The file says its key is in the OS vault, and the vault cannot be reached.
    VaultUnreachable,
    /// The file is damaged or of an unknown format.
    Unreadable,
}

/// The store's state, as the shell shows it: never a key, a password or a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SecretStoreStatus {
    /// Where the file's key is. Before anything is saved: `vault` when there is one, else
    /// `password` (and a master password must be set before the first secret).
    pub mode: KeyMode,
    /// Whether values can be read or written now. In `password` mode, `true` from the start
    /// until **Unlock**, and after **Lock**; with no file yet and no vault, `true` until a
    /// master password is set.
    pub locked: bool,
    /// Whether an OS vault answers on this computer (so `vault` mode can be chosen).
    pub vault_available: bool,
    /// Whether the store's file exists (something was set up or saved).
    pub created: bool,
    /// Why it cannot open, when it should.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub problem: Option<StoreProblem>,
}

/// A secret value or a password: text that must never be logged. `Debug` prints
/// `SecretText(‹redacted›)`; the text is reached only through [`SecretText::expose`].
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, type = "string")]
pub struct SecretText(String);

impl SecretText {
    /// Wraps a value.
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The text, for the one place that needs it (encryption, the answer to the press).
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// The text, taken.
    pub fn into_inner(self) -> String {
        self.0
    }
}

impl fmt::Debug for SecretText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretText(‹redacted›)")
    }
}

/// The owner of Papote's own secrets: `papote`, one of
/// [`crate::plugin::names::RESERVED_IDS`], so no plugin can declare, read or set them.
pub const SERVER_OWNER: &str = "papote";

/// The key of one value in the store: `secret:<owner>/<id>`. Today the owner is a plugin id;
/// `workspace/<id>` is only *proposed* (wiki: Core tools and cards, `papote.show_secret`) and
/// not built, but the key's shape leaves room for it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SecretKey {
    owner: String,
    id: String,
}

/// Whether `id` is a valid secret id: `[A-Za-z0-9._-]+`, as a reference allows.
pub fn valid_secret_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl SecretKey {
    /// `secret:<plugin>/<id>`; `None` for an id a reference could not name.
    pub fn plugin(plugin: &PluginId, id: &str) -> Option<Self> {
        valid_secret_id(id).then(|| Self {
            owner: plugin.as_str().to_owned(),
            id: id.to_owned(),
        })
    }

    /// `secret:mcp/<link>.<what>`: a link's secret, under the owner no plugin may take
    /// ([`crate::link::LINK_OWNER`]). Always valid: a link id is `[a-z0-9-]+`.
    pub fn link(link: &crate::link::LinkId, secret: crate::link::id::LinkSecret) -> Self {
        Self {
            owner: crate::link::LINK_OWNER.to_owned(),
            id: secret.id_for(link),
        }
    }

    /// `secret:account/<…>`: an account's tokens or a provider's client secret, under the
    /// owner no plugin may take ([`crate::accounts::ACCOUNT_OWNER`]). Always valid.
    pub fn account(secret: &crate::accounts::AccountSecret) -> Self {
        Self {
            owner: crate::accounts::ACCOUNT_OWNER.to_owned(),
            id: secret.id(),
        }
    }

    /// `secret:papote/<id>`: a secret of Papote's own (the Web Push signing key), under the
    /// owner no plugin may take ([`SERVER_OWNER`], a reserved plugin id). `None` for an id a
    /// reference could not name.
    pub fn server(id: &str) -> Option<Self> {
        valid_secret_id(id).then(|| Self {
            owner: SERVER_OWNER.to_owned(),
            id: id.to_owned(),
        })
    }

    /// Reads `secret:<owner>/<id>` as the store keeps it; `None` when it is not one.
    pub fn parse(text: &str) -> Option<Self> {
        let rest = text.strip_prefix(crate::plugin::secrets::REFERENCE_PREFIX)?;
        let (owner, id) = rest.split_once('/')?;
        let owner_ok = !owner.is_empty()
            && owner
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        (owner_ok && valid_secret_id(id)).then(|| Self {
            owner: owner.to_owned(),
            id: id.to_owned(),
        })
    }

    /// The owner: a plugin id.
    pub fn owner(&self) -> &str {
        &self.owner
    }

    /// The secret's id within its owner.
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl fmt::Display for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "secret:{}/{}", self.owner, self.id)
    }
}

/// Why the store refused or failed. The texts hold no value, no key and no password.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SecretStoreError {
    /// Values cannot be read or written until the master password is given.
    #[error("the secret store is locked")]
    Locked,
    /// The master password given is not the store's.
    #[error("wrong master password")]
    WrongPassword,
    /// Nothing can be saved yet: there is no OS vault and no master password is set.
    #[error("set a master password first: there is no OS vault on this computer")]
    NoPassword,
    /// The OS vault cannot be reached, or holds no key for this store.
    #[error("the OS vault is not available: {0}")]
    NoVault(String),
    /// Asked of the `password` mode while the store uses the vault (lock, unlock).
    #[error("the secret store keeps its key in the OS vault: there is no master password")]
    NotPasswordMode,
    /// A master password too short.
    #[error("a master password needs at least {MIN_PASSWORD_CHARS} characters")]
    WeakPassword,
    /// The file is damaged or of an unknown format.
    #[error("the secret store's file cannot be read: {0}")]
    Unreadable(String),
    /// Reading or writing the file failed.
    #[error("the secret store's file: {0}")]
    Io(String),
    /// The change **was saved**: the new file is in place and the store follows it, but its
    /// folder could not be flushed, so a power cut may still bring the old file back. Unlike
    /// every other variant, nothing is left as it was: a caller publishes the change as made,
    /// then reports this ([`SecretStoreError::was_saved`]).
    #[error(
        "the change was saved, but it may not survive a power cut: the secret store's folder \
         could not be flushed to disk ({0})"
    )]
    NotDurable(String),
}

/// What a refusal of a `secrets.*` method says to the shell (`data.reason` of its `-32002`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum SecretsRefusal {
    /// [`SecretStoreError::Locked`]: offer **Unlock**.
    Locked,
    /// [`SecretStoreError::WrongPassword`].
    WrongPassword,
    /// [`SecretStoreError::NoPassword`]: offer to set a master password.
    NoPassword,
    /// [`SecretStoreError::NoVault`].
    NoVault,
    /// [`SecretStoreError::NotPasswordMode`].
    NotPasswordMode,
    /// [`SecretStoreError::WeakPassword`].
    WeakPassword,
    /// [`SecretStoreError::Unreadable`].
    Unreadable,
    /// **Show** or **Copy** on a card whose secret is no longer there: cleared, or its plugin
    /// removed or no longer declaring it. The card says the secret is unavailable.
    Unavailable,
}

impl SecretStoreError {
    /// The refusal the shell is told, `None` for a failure (`-32603`).
    pub fn refusal(&self) -> Option<SecretsRefusal> {
        Some(match self {
            Self::Locked => SecretsRefusal::Locked,
            Self::WrongPassword => SecretsRefusal::WrongPassword,
            Self::NoPassword => SecretsRefusal::NoPassword,
            Self::NoVault(_) => SecretsRefusal::NoVault,
            Self::NotPasswordMode => SecretsRefusal::NotPasswordMode,
            Self::WeakPassword => SecretsRefusal::WeakPassword,
            Self::Unreadable(_) => SecretsRefusal::Unreadable,
            Self::Io(_) | Self::NotDurable(_) => return None,
        })
    }

    /// Whether the change this error answers was saved all the same
    /// ([`SecretStoreError::NotDurable`]): the caller then goes on as after a success
    /// (publishes it, tells the plugin) and reports the error after, never "unchanged".
    pub fn was_saved(&self) -> bool {
        matches!(self, Self::NotDurable(_))
    }
}

/// An error that may answer a change saved all the same, not yet sure to survive a power cut:
/// the store's own, and those of the ports over it (accounts, links), which keep that apart
/// from a failure so their callers can finish what the change began.
pub trait MaybeSaved {
    /// Whether the change this error answers was saved all the same.
    fn was_saved(&self) -> bool;
}

impl MaybeSaved for SecretStoreError {
    fn was_saved(&self) -> bool {
        SecretStoreError::was_saved(self)
    }
}

/// Splits a change's answer: `Err` when nothing was saved; `Ok(Some(e))` when it was saved but
/// `e` must still be reported once the change is published and the flow that made it has
/// finished ([`MaybeSaved::was_saved`]); `Ok(None)` when it was saved for sure.
pub fn saved<E: MaybeSaved>(answer: Result<(), E>) -> Result<Option<E>, E> {
    match answer {
        Ok(()) => Ok(None),
        Err(e) if e.was_saved() => Ok(Some(e)),
        Err(e) => Err(e),
    }
}

/// The store itself: values by [`SecretKey`], and its key's protection. Implemented by the
/// local encrypted file (`papote-secret-store`); a hosted store implements it later. Every
/// method is safe to call at any time: a locked store answers [`SecretStoreError::Locked`],
/// never "not set".
#[async_trait]
pub trait SecretStore: Send + Sync {
    /// Its state now.
    async fn status(&self) -> SecretStoreStatus;

    /// One value; `None` when not set. With no file yet, every key is unset (not locked).
    async fn get(&self, key: &SecretKey) -> Result<Option<SecretText>, SecretStoreError>;

    /// Sets a value, or removes it with `None`. Saved before it returns.
    async fn put(
        &self,
        key: &SecretKey,
        value: Option<&SecretText>,
    ) -> Result<(), SecretStoreError>;

    /// The keys that hold a value (names only).
    async fn keys(&self) -> Result<Vec<SecretKey>, SecretStoreError>;

    /// Opens a `password` store with its master password (in `vault` mode: asks the vault
    /// again, for a store whose vault was not reachable at start).
    async fn unlock(&self, password: &SecretText) -> Result<(), SecretStoreError>;

    /// Forgets the opened key of a `password` store until the next unlock.
    async fn lock(&self) -> Result<(), SecretStoreError>;

    /// Sets the master password, switching a `vault` store to `password` mode (the key is
    /// wrapped again and removed from the vault), or changes it (`current` required then).
    /// With no file yet, creates the store with it. The store stays unlocked.
    async fn set_password(
        &self,
        current: Option<&SecretText>,
        new: &SecretText,
    ) -> Result<(), SecretStoreError>;

    /// Moves the key into the OS vault (`vault` mode). From `password` mode the store must be
    /// unlocked or `password` given.
    async fn use_vault(&self, password: Option<&SecretText>) -> Result<(), SecretStoreError>;
}

/// A [`SecretStore`] for a server with none: always empty, never locked, refusing to save.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoStore;

#[async_trait]
impl SecretStore for NoStore {
    async fn status(&self) -> SecretStoreStatus {
        SecretStoreStatus {
            mode: KeyMode::Password,
            locked: false,
            vault_available: false,
            created: false,
            problem: None,
        }
    }

    async fn get(&self, _key: &SecretKey) -> Result<Option<SecretText>, SecretStoreError> {
        Ok(None)
    }

    async fn put(
        &self,
        _key: &SecretKey,
        _value: Option<&SecretText>,
    ) -> Result<(), SecretStoreError> {
        Err(SecretStoreError::Io(
            "this Papote has no secret store".into(),
        ))
    }

    async fn keys(&self) -> Result<Vec<SecretKey>, SecretStoreError> {
        Ok(Vec::new())
    }

    async fn unlock(&self, _password: &SecretText) -> Result<(), SecretStoreError> {
        Err(SecretStoreError::NotPasswordMode)
    }

    async fn lock(&self) -> Result<(), SecretStoreError> {
        Err(SecretStoreError::NotPasswordMode)
    }

    async fn set_password(
        &self,
        _current: Option<&SecretText>,
        _new: &SecretText,
    ) -> Result<(), SecretStoreError> {
        Err(SecretStoreError::Io(
            "this Papote has no secret store".into(),
        ))
    }

    async fn use_vault(&self, _password: Option<&SecretText>) -> Result<(), SecretStoreError> {
        Err(SecretStoreError::NoVault(
            "this Papote has no secret store".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_and_values_never_print() -> Result<(), String> {
        let gh = PluginId::parse("github")?;
        let key = SecretKey::plugin(&gh, "token").ok_or("key")?;
        assert_eq!(key.to_string(), "secret:github/token");
        assert_eq!(SecretKey::parse("secret:github/token"), Some(key));
        assert_eq!(
            SecretKey::parse("secret:workspace/db").map(|k| k.to_string()),
            Some("secret:workspace/db".into())
        );
        for bad in ["github/token", "secret:Git/x", "secret:a/", "secret:a/b/c"] {
            assert_eq!(SecretKey::parse(bad), None, "{bad}");
        }
        assert_eq!(SecretKey::plugin(&gh, "a b"), None);
        // Papote's own secrets live under an owner no plugin may take.
        assert!(crate::plugin::names::RESERVED_IDS.contains(&SERVER_OWNER));
        let own = SecretKey::server("push.vapid").ok_or("server key")?;
        assert_eq!(own.to_string(), "secret:papote/push.vapid");
        let text = SecretText::new("ghp_123");
        assert!(!format!("{text:?}").contains("ghp_123"));
        Ok(())
    }
}
