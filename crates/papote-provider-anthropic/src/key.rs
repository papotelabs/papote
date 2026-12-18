//! Where the API key comes from: the secret `secret:anthropic/apiKey` (declared by the
//! `anthropic` plugin, saved on its settings page) first, then `ANTHROPIC_API_KEY`.
//!
//! The key is read at each call, not once at start: the person may save it, change it or
//! unlock the store while Papote runs. It is held as [`SecretText`], whose `Debug` never prints
//! it, and leaves this crate only in the `x-api-key` header.

use papote_core::plugin::names::PluginId;
use papote_core::provider::{ProviderError, ProviderErrorKind};
use papote_core::provider_list::ApiKeyFound;
use papote_core::secret_store::{SecretKey, SecretStore, SecretStoreError, SecretText};
use std::sync::Arc;

/// The plugin that declares the key's secret.
pub const SECRET_PLUGIN: &str = "anthropic";

/// The secret's id in that plugin's `permissions.secrets`.
pub const SECRET_ID: &str = "apiKey";

/// The environment variable read when no key is saved.
pub const ENV_VAR: &str = "ANTHROPIC_API_KEY";

/// The key's place in the store, `secret:anthropic/apiKey`.
pub fn secret_key() -> Option<SecretKey> {
    let plugin = PluginId::parse(SECRET_PLUGIN).ok()?;
    SecretKey::plugin(&plugin, SECRET_ID)
}

/// The value of `ANTHROPIC_API_KEY` when it is set and not blank.
pub fn env_key() -> Option<SecretText> {
    std::env::var(ENV_VAR)
        .ok()
        .filter(|k| !k.trim().is_empty())
        .map(SecretText::new)
}

/// The two places a key may be, in their order.
#[derive(Clone, Default)]
pub struct KeySource {
    store: Option<Arc<dyn SecretStore>>,
    env: Option<SecretText>,
}

impl std::fmt::Debug for KeySource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeySource")
            .field("store", &self.store.is_some())
            .field("env", &self.env.is_some())
            .finish()
    }
}

impl KeySource {
    /// No store; `env` is the variable's value (blank counts as unset). Tests and callers with
    /// no secret store.
    pub fn env_only(env: Option<String>) -> Self {
        Self {
            store: None,
            env: env.filter(|k| !k.trim().is_empty()).map(SecretText::new),
        }
    }

    /// The store first, then `env`.
    pub fn new(store: Option<Arc<dyn SecretStore>>, env: Option<SecretText>) -> Self {
        Self {
            store,
            env: env.filter(|k| !k.expose().trim().is_empty()),
        }
    }

    /// The key to send now. A saved key wins; a locked store falls back to the variable
    /// (the saved key cannot be read until it is unlocked). Fails with `authentication` when
    /// there is none, saying where to put one. The error text never holds a key.
    pub async fn key(&self) -> Result<SecretText, ProviderError> {
        let stored = match (&self.store, secret_key()) {
            (Some(store), Some(at)) => store.get(&at).await,
            _ => Ok(None),
        };
        let locked = match stored {
            Ok(Some(key)) if !key.expose().trim().is_empty() => return Ok(key),
            Ok(_) => false,
            Err(SecretStoreError::Locked) => true,
            Err(e) => {
                // An unreadable store proves nothing about the variable: use it if set.
                if let Some(env) = &self.env {
                    return Ok(env.clone());
                }
                return Err(ProviderError::new(
                    ProviderErrorKind::Authentication,
                    format!("the Anthropic API key could not be read: {e}"),
                ));
            }
        };
        if let Some(env) = &self.env {
            return Ok(env.clone());
        }
        let said = if locked {
            "the secret store is locked: unlock it to use the Anthropic API key saved in Papote, \
             or set ANTHROPIC_API_KEY"
        } else {
            "no Anthropic API key: save one in the Anthropic plugin's settings, or set \
             ANTHROPIC_API_KEY before starting Papote"
        };
        Err(ProviderError::new(ProviderErrorKind::Authentication, said))
    }

    /// Where a key is, for Detect, without decrypting the saved one (the store's names only).
    pub async fn found(&self) -> ApiKeyFound {
        let held = match (&self.store, secret_key()) {
            (Some(store), Some(at)) => store.keys().await.map(|keys| keys.contains(&at)),
            _ => Ok(false),
        };
        match (held, self.env.is_some()) {
            (Ok(true), _) => ApiKeyFound::Stored,
            (_, true) => ApiKeyFound::Env,
            (Err(SecretStoreError::Locked), false) => ApiKeyFound::Locked,
            _ => ApiKeyFound::Missing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::secret_store::fake::MemorySecretStore;

    const STORED: &str = "stored-test-key";
    const ENV: &str = "env-test-key";

    async fn store_with(key: Option<&str>) -> Arc<MemorySecretStore> {
        let store = Arc::new(MemorySecretStore::new(true));
        if let (Some(k), Some(at)) = (key, secret_key()) {
            store.put(&at, Some(&SecretText::new(k))).await.unwrap();
        }
        store
    }

    fn source(store: Arc<MemorySecretStore>, env: Option<&str>) -> KeySource {
        KeySource::new(Some(store), env.map(SecretText::new))
    }

    #[test]
    fn the_secret_is_the_anthropic_plugins_api_key() {
        assert_eq!(
            secret_key().map(|k| k.to_string()).as_deref(),
            Some("secret:anthropic/apiKey")
        );
    }

    #[tokio::test]
    async fn the_stored_key_comes_first_then_the_variable() {
        let both = source(store_with(Some(STORED)).await, Some(ENV));
        assert_eq!(both.key().await.unwrap().expose(), STORED);
        assert_eq!(both.found().await, ApiKeyFound::Stored);

        let env = source(store_with(None).await, Some(ENV));
        assert_eq!(env.key().await.unwrap().expose(), ENV);
        assert_eq!(env.found().await, ApiKeyFound::Env);

        let stored = source(store_with(Some(STORED)).await, None);
        assert_eq!(stored.key().await.unwrap().expose(), STORED);

        let none = source(store_with(None).await, Some("  "));
        let err = none.key().await.unwrap_err();
        assert_eq!(err.kind, ProviderErrorKind::Authentication);
        assert!(err.message.contains("Anthropic plugin's settings"));
        assert_eq!(none.found().await, ApiKeyFound::Missing);
        assert_eq!(
            KeySource::env_only(None).found().await,
            ApiKeyFound::Missing
        );
    }

    #[tokio::test]
    async fn a_key_saved_while_running_is_used_at_the_next_call() {
        let store = store_with(None).await;
        let keys = source(store.clone(), None);
        assert!(keys.key().await.is_err());
        let at = secret_key().unwrap();
        store
            .put(&at, Some(&SecretText::new(STORED)))
            .await
            .unwrap();
        assert_eq!(keys.key().await.unwrap().expose(), STORED);
    }

    #[tokio::test]
    async fn a_locked_store_falls_back_to_the_variable_or_says_it_is_locked() {
        let store = store_with(Some(STORED)).await;
        let pw = SecretText::new("master-password");
        store.set_password(None, &pw).await.unwrap();
        store.lock().await.unwrap();

        let env = source(store.clone(), Some(ENV));
        assert_eq!(env.key().await.unwrap().expose(), ENV);
        assert_eq!(env.found().await, ApiKeyFound::Env);

        let alone = source(store.clone(), None);
        let err = alone.key().await.unwrap_err();
        assert_eq!(err.kind, ProviderErrorKind::Authentication);
        assert!(err.message.contains("locked"), "{}", err.message);
        assert_eq!(alone.found().await, ApiKeyFound::Locked);

        store.unlock(&pw).await.unwrap();
        assert_eq!(env.key().await.unwrap().expose(), STORED);
    }

    #[tokio::test]
    async fn debug_never_shows_a_key() {
        let keys = source(store_with(Some(STORED)).await, Some(ENV));
        let shown = format!("{keys:?} {:?}", keys.key().await.unwrap());
        assert!(!shown.contains(STORED) && !shown.contains(ENV), "{shown}");
    }
}
