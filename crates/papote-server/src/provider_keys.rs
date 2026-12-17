//! The API keys the person saves for Anthropic and OpenAI in Papote's secret store
//! (`providers.setKey`), under the owner no plugin may take: `secret:provider/<id>.api-key`.
//! The environment variable wins over a saved key; a saved key is read at each call
//! ([`SavedKey`]), so saving, changing or removing it applies from the next turn. A key is never
//! logged, echoed or returned.

use papote_core::provider::{ProviderError, ProviderErrorKind, StoredKey};
use papote_core::provider_pick::Picked;
use papote_core::secret_store::{MAX_VALUE_BYTES, SecretKey, SecretStore, SecretStoreError};
use std::sync::Arc;

/// The environment variable of a provider that takes an API key; `None` for the others.
pub fn key_variable(provider: Picked) -> Option<&'static str> {
    match provider {
        Picked::Anthropic => Some("ANTHROPIC_API_KEY"),
        Picked::OpenAi => Some(papote_provider_openai_compat::openai::KEY_VARIABLE),
        Picked::ClaudeCode | Picked::Demo => None,
    }
}

/// The store key of `provider`'s saved API key; `None` for a provider that takes none.
pub fn store_key(provider: Picked) -> Option<SecretKey> {
    key_variable(provider).and(SecretKey::provider_key(provider.id()))
}

/// Why a key given to `providers.setKey` is refused. Its words never hold the key.
pub fn check_key(key: &str) -> Result<(), String> {
    if key.trim().is_empty() {
        return Err("the key is empty: give a key, or null to remove the one saved".into());
    }
    if key.len() > MAX_VALUE_BYTES {
        return Err(format!(
            "the key is longer than {} KiB",
            MAX_VALUE_BYTES / 1024
        ));
    }
    // It goes in an HTTP header, and the providers' keys are printable ASCII: no space inside,
    // no line break, no control or non-ASCII character (one would fail every call later).
    if !key.trim().chars().all(|c| c.is_ascii_graphic()) {
        return Err(
            "the key may hold only printable ASCII characters, with no space, line break or accent inside"
                .into(),
        );
    }
    Ok(())
}

/// A provider's key as saved in the secret store, read at each call.
pub struct SavedKey {
    store: Arc<dyn SecretStore>,
    key: SecretKey,
    /// The provider's display name, for the error words (`OpenAI`).
    label: &'static str,
}

impl SavedKey {
    /// The saved key of `provider` in `store`; `None` for a provider that takes none.
    pub fn new(store: Arc<dyn SecretStore>, provider: Picked, label: &'static str) -> Option<Self> {
        Some(Self {
            store,
            key: store_key(provider)?,
            label,
        })
    }
}

#[async_trait::async_trait]
impl StoredKey for SavedKey {
    async fn read(&self) -> Result<Option<String>, ProviderError> {
        match self.store.get(&self.key).await {
            Ok(value) => Ok(value
                .map(|v| v.into_inner().trim().to_owned())
                .filter(|v| !v.is_empty())),
            Err(SecretStoreError::Locked) => Err(ProviderError::new(
                ProviderErrorKind::Authentication,
                format!(
                    "the secret store is locked: unlock it to use the {} key saved in Papote",
                    self.label
                ),
            )),
            // The store's error words hold no value.
            Err(e) => Err(ProviderError::new(
                ProviderErrorKind::Authentication,
                format!("the {} key saved in Papote cannot be read: {e}", self.label),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::secret_store::SecretText;
    use papote_core::secret_store::fake::MemorySecretStore;

    #[test]
    fn only_api_providers_take_a_key_and_a_bad_one_is_refused_without_its_text() {
        assert_eq!(
            store_key(Picked::OpenAi).map(|k| k.to_string()).as_deref(),
            Some("secret:provider/openai.api-key")
        );
        assert!(store_key(Picked::Anthropic).is_some());
        assert_eq!(store_key(Picked::ClaudeCode), None);
        assert_eq!(store_key(Picked::Demo), None);
        assert!(check_key("sk-proj-abc").is_ok());
        assert!(
            check_key("  sk-proj-abc\n").is_ok(),
            "surrounding blanks are trimmed"
        );
        for bad in [
            "",
            "   ",
            "sk a",
            "sk\nx",
            "sk\u{7}",
            "sk-é",
            "sk\u{a0}x",
            "sk\tx",
            "sk-\u{200b}x",
        ] {
            let words = check_key(bad).unwrap_err();
            assert!(
                bad.trim().is_empty() || !words.contains(bad.trim()),
                "{words}"
            );
        }
        assert!(check_key(&"k".repeat(MAX_VALUE_BYTES + 1)).is_err());
    }

    #[tokio::test]
    async fn the_saved_key_is_read_at_each_call_and_a_locked_store_says_so() {
        let store = Arc::new(MemorySecretStore::new(true));
        let saved = SavedKey::new(store.clone(), Picked::OpenAi, "OpenAI").unwrap();
        assert_eq!(saved.read().await, Ok(None));
        let key = store_key(Picked::OpenAi).unwrap();
        store
            .put(&key, Some(&SecretText::new(" sk-1 ")))
            .await
            .unwrap();
        assert_eq!(saved.read().await, Ok(Some("sk-1".into())));
        store
            .put(&key, Some(&SecretText::new("sk-2")))
            .await
            .unwrap();
        assert_eq!(
            saved.read().await,
            Ok(Some("sk-2".into())),
            "a change applies at once"
        );
        store.put(&key, None).await.unwrap();
        assert_eq!(saved.read().await, Ok(None));

        let locked = Arc::new(MemorySecretStore::new(false));
        locked
            .set_password(None, &SecretText::new("long enough"))
            .await
            .unwrap();
        locked.lock().await.unwrap();
        let saved = SavedKey::new(locked, Picked::Anthropic, "Anthropic").unwrap();
        let error = saved.read().await.unwrap_err();
        assert_eq!(error.kind, ProviderErrorKind::Authentication);
        assert!(error.message.contains("locked"), "{error}");
    }
}
