//! The secret service as the [`AccountSecrets`] port of the connected accounts (design:
//! Connected accounts › 6): an account has no manifest, so its secrets are those the owner
//! `account` names (`secret:account/<id>.oauth`, `secret:account/<provider>.client-secret`),
//! not a declaration. The owner is reserved as a plugin id, so no plugin reads or sets them.
//!
//! A change publishes the topic `secrets` like a plugin's (names only); a locked store answers
//! [`AccountError::Locked`], in the store's own words.

use super::service::SecretService;
use super::{MAX_VALUE_BYTES, SecretText, saved};
use crate::accounts::{AccountError, AccountSecret, AccountSecrets};
use async_trait::async_trait;

#[async_trait]
impl AccountSecrets for SecretService {
    async fn get(&self, secret: &AccountSecret) -> Result<Option<SecretText>, AccountError> {
        Ok(self.store().get(&secret.key()).await?)
    }

    async fn put(
        &self,
        secret: &AccountSecret,
        value: Option<&SecretText>,
    ) -> Result<(), AccountError> {
        if let Some(value) = value {
            if value.expose().is_empty() {
                return Err(AccountError::Invalid(
                    "a secret's value cannot be empty: clear it instead".into(),
                ));
            }
            if value.expose().len() > MAX_VALUE_BYTES {
                return Err(AccountError::Invalid(format!(
                    "a secret's value is at most {MAX_VALUE_BYTES} bytes"
                )));
            }
        }
        let unsure = saved(self.store().put(&secret.key(), value).await)?;
        self.publish_change().await;
        unsure.map_or(Ok(()), |e| Err(e.into()))
    }

    async fn is_locked(&self) -> bool {
        self.store().status().await.locked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::ProviderId;
    use crate::fakes::{FakeClock, RecordingSink, block_on};
    use crate::ids::AccountId;
    use crate::plugin::fake::FakePlugins;
    use crate::secret_store::fake::MemorySecretStore;
    use crate::secret_store::{SecretKey, SecretStore, SecretStoreError};
    use crate::view::Topic;
    use std::sync::Arc;

    fn service(store: Arc<MemorySecretStore>, sink: Arc<RecordingSink>) -> SecretService {
        SecretService::new(
            store,
            Arc::new(FakePlugins::default()),
            sink,
            Arc::new(FakeClock::default()),
        )
    }

    #[test]
    fn an_accounts_secrets_live_under_the_account_owner() {
        block_on(async {
            let store = Arc::new(MemorySecretStore::new(true));
            let sink = Arc::new(RecordingSink::default());
            let secrets = service(store.clone(), sink.clone());
            let id = AccountId::parse("ac_01JD3X9A2K0000000000000000").unwrap();
            let tokens = AccountSecret::Tokens(id);
            let blob = SecretText::new("{\"accessToken\":\"at-123456\"}");
            secrets.put(&tokens, Some(&blob)).await.unwrap();
            let key = SecretKey::parse("secret:account/ac_01JD3X9A2K0000000000000000.oauth");
            assert_eq!(store.get(&key.unwrap()).await.unwrap(), Some(blob.clone()));
            assert_eq!(secrets.get(&tokens).await.unwrap(), Some(blob));
            assert!(
                sink.ops().iter().any(|(topic, _)| *topic == Topic::Secrets),
                "the topic follows"
            );
            let client = AccountSecret::ClientSecret(ProviderId::parse("google").unwrap());
            assert_eq!(secrets.get(&client).await.unwrap(), None);
            secrets.put(&tokens, None).await.unwrap();
            assert_eq!(secrets.get(&tokens).await.unwrap(), None);
            let empty = SecretText::new("");
            let refused = secrets.put(&client, Some(&empty)).await;
            assert!(matches!(refused, Err(AccountError::Invalid(_))));
            assert!(!secrets.is_locked().await);
        });
    }

    #[test]
    fn a_locked_store_answers_its_own_words() {
        block_on(async {
            let store = Arc::new(MemorySecretStore::new(false));
            store
                .set_password(None, &SecretText::new("password1"))
                .await
                .unwrap();
            let secrets = service(store.clone(), Arc::new(RecordingSink::default()));
            store.lock().await.unwrap();
            assert!(secrets.is_locked().await);
            let client = AccountSecret::ClientSecret(ProviderId::parse("meta").unwrap());
            let e = secrets.get(&client).await.unwrap_err();
            assert_eq!(e, AccountError::Locked);
            assert_eq!(e.to_string(), SecretStoreError::Locked.to_string());
        });
    }
}
