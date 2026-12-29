//! The secret service as the [`LinkSecrets`] port of the MCP links (wiki: Secrets, External
//! MCP servers › Authentication): a link has no manifest, so its secrets are those the owner
//! `mcp` and the link's kind name (`secret:mcp/<id>.token`, `.header`, `.oauth`), not a
//! declaration. The owner is reserved as a plugin id, so no plugin reads or sets them.
//!
//! A change publishes the topic `secrets` like a plugin's (names only); a locked store answers
//! [`LinkError::SecretStoreLocked`], in the store's own words.

use super::service::SecretService;
use super::{MAX_VALUE_BYTES, SecretStoreError, SecretText, saved};
use crate::link::id::{LinkId, LinkSecret};
use crate::link::ports::LinkError;
use crate::link::secrets::{LinkSecrets, MIN_HIDDEN_CHARS, link_secret_of, secret_key};
use async_trait::async_trait;

fn link_error(e: SecretStoreError) -> LinkError {
    match e {
        SecretStoreError::Locked => LinkError::SecretStoreLocked,
        e @ SecretStoreError::NotDurable(_) => LinkError::NotDurable(e.to_string()),
        other => LinkError::Store(other.to_string()),
    }
}

#[async_trait]
impl LinkSecrets for SecretService {
    async fn get(
        &self,
        link: &LinkId,
        secret: LinkSecret,
    ) -> Result<Option<SecretText>, LinkError> {
        self.store()
            .get(&secret_key(link, secret))
            .await
            .map_err(link_error)
    }

    async fn put(
        &self,
        link: &LinkId,
        secret: LinkSecret,
        value: Option<&SecretText>,
    ) -> Result<(), LinkError> {
        if let Some(value) = value {
            if value.expose().is_empty() {
                return Err(LinkError::Invalid(
                    "a secret's value cannot be empty: clear it instead".into(),
                ));
            }
            if value.expose().len() > MAX_VALUE_BYTES {
                return Err(LinkError::Invalid(format!(
                    "a secret's value is at most {MAX_VALUE_BYTES} bytes"
                )));
            }
        }
        let answer = self.store().put(&secret_key(link, secret), value).await;
        let unsure = saved(answer).map_err(link_error)?;
        self.publish_change().await;
        unsure.map_or(Ok(()), |e| Err(link_error(e)))
    }

    async fn which_set(&self, link: &LinkId) -> Result<Vec<LinkSecret>, LinkError> {
        let keys = self.store().keys().await.map_err(link_error)?;
        let mut set: Vec<LinkSecret> = keys
            .iter()
            .filter_map(|k| link_secret_of(link, k))
            .collect();
        set.sort_by_key(|s| LinkSecret::ALL.iter().position(|a| a == s));
        Ok(set)
    }

    async fn values_to_hide(&self) -> Vec<SecretText> {
        let Ok(keys) = self.store().keys().await else {
            return Vec::new();
        };
        let mut values = Vec::new();
        for key in keys {
            if let Ok(Some(value)) = self.store().get(&key).await
                && value.expose().chars().count() >= MIN_HIDDEN_CHARS
            {
                values.push(value);
            }
        }
        values
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::{FakeClock, RecordingSink, block_on};
    use crate::plugin::fake::FakePlugins;
    use crate::secret_store::fake::MemorySecretStore;
    use crate::secret_store::{SecretKey, SecretStore};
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
    fn a_links_secrets_live_under_the_mcp_owner() {
        block_on(async {
            let store = Arc::new(MemorySecretStore::new(true));
            let sink = Arc::new(RecordingSink::default());
            let secrets = service(store.clone(), sink.clone());
            let acme = LinkId::parse("acme").unwrap();
            let token = SecretText::new("tok-123456");
            secrets
                .put(&acme, LinkSecret::Token, Some(&token))
                .await
                .unwrap();
            let key = SecretKey::parse("secret:mcp/acme.token").unwrap();
            assert_eq!(store.get(&key).await.unwrap(), Some(token.clone()));
            assert_eq!(
                secrets.get(&acme, LinkSecret::Token).await.unwrap(),
                Some(token)
            );
            assert_eq!(secrets.which_set(&acme).await.unwrap(), [LinkSecret::Token]);
            assert!(
                sink.ops().iter().any(|(topic, _)| *topic == Topic::Secrets),
                "the topic follows"
            );
            let other = LinkId::parse("other").unwrap();
            assert!(secrets.which_set(&other).await.unwrap().is_empty());
            secrets.clear_all(&acme).await.unwrap();
            assert_eq!(store.get(&key).await.unwrap(), None);
            let empty = SecretText::new("");
            let refused = secrets.put(&acme, LinkSecret::Header, Some(&empty)).await;
            assert!(matches!(refused, Err(LinkError::Invalid(_))));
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
            let acme = LinkId::parse("acme").unwrap();
            secrets
                .put(
                    &acme,
                    LinkSecret::Header,
                    Some(&SecretText::new("value-1234")),
                )
                .await
                .unwrap();
            assert_eq!(secrets.values_to_hide().await.len(), 1);
            store.lock().await.unwrap();
            let e = secrets.get(&acme, LinkSecret::Header).await.unwrap_err();
            assert_eq!(e, LinkError::SecretStoreLocked);
            assert_eq!(e.to_string(), SecretStoreError::Locked.to_string());
            assert_eq!(
                secrets.which_set(&acme).await,
                Err(LinkError::SecretStoreLocked)
            );
            assert!(secrets.values_to_hide().await.is_empty());
        });
    }
}
