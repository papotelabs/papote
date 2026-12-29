//! [`KeyedProvider`]: OpenAI, Mistral or Mammouth as the engine runs them. Its key is read at each
//! call (the environment, else the plugin's secret), so a key set or changed in the plugin's
//! settings applies at the next turn, and a locked secret store says so on the turn's card.

use crate::provider_keyed::{EnvReader, KeyedApi, find_key, process_env};
use async_trait::async_trait;
use papote_core::agent_file::Tier;
use papote_core::choice::ModelOption;
use papote_core::provider::{
    EventStream, ModelPrice, ModelRequest, Provider, ProviderError, ProviderErrorKind,
};
use papote_core::provider_list::KeyFound;
use papote_core::secret_store::SecretStore;
use papote_provider_openai_compat::CompatProvider;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

/// A provider whose key is read at each call. Its models are fixed when it is made (by a
/// Detect); its prices, label and models come from a client made without a key.
pub struct KeyedProvider {
    api: KeyedApi,
    secrets: Arc<dyn SecretStore>,
    env: Box<EnvReader>,
    /// Made without a key: answers the name, label, prices and models, and fails a call with
    /// the words that say where to set the key.
    keyless: CompatProvider,
    tier_defaults: BTreeMap<Tier, String>,
    /// The client made for the last key read, reused while the key stays the same.
    keyed: Mutex<Option<(String, Arc<CompatProvider>)>>,
}

impl KeyedProvider {
    /// `api`'s provider offering `models`, its key read from the process environment, else from
    /// `secrets`.
    pub fn new(
        api: KeyedApi,
        models: Vec<ModelOption>,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, ProviderError> {
        Self::with_env(api, models, secrets, Box::new(process_env))
    }

    /// The same, the environment read through `env` (tests).
    pub fn with_env(
        api: KeyedApi,
        models: Vec<ModelOption>,
        secrets: Arc<dyn SecretStore>,
        env: Box<EnvReader>,
    ) -> Result<Self, ProviderError> {
        let tier_defaults = (api.tier_defaults)(&models);
        let keyless = (api.provider)(None, &api.base_url, models)?;
        Ok(Self {
            api,
            secrets,
            env,
            keyless,
            tier_defaults,
            keyed: Mutex::default(),
        })
    }

    /// The client for `key`: the last one when the key did not change.
    fn client(&self, key: String) -> Result<Arc<CompatProvider>, ProviderError> {
        let mut keyed = self.keyed.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((held, client)) = keyed.as_ref()
            && *held == key
        {
            return Ok(client.clone());
        }
        let client = Arc::new((self.api.provider)(
            Some(key.clone()),
            &self.api.base_url,
            self.keyless.models(),
        )?);
        *keyed = Some((key, client.clone()));
        Ok(client)
    }
}

#[async_trait]
impl Provider for KeyedProvider {
    fn name(&self) -> &str {
        self.keyless.name()
    }

    fn label(&self) -> &str {
        self.keyless.label()
    }

    fn price(&self, model: &str) -> ModelPrice {
        self.keyless.price(model)
    }

    fn models(&self) -> Vec<ModelOption> {
        self.keyless.models()
    }

    fn tier_defaults(&self) -> BTreeMap<Tier, String> {
        self.tier_defaults.clone()
    }

    async fn stream(&self, request: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        let (found, key) = find_key(&self.api, self.env.as_ref(), self.secrets.as_ref()).await;
        match (found, key) {
            (_, Some(key)) => self.client(key)?.stream(request).await,
            (KeyFound::Locked, None) => Err(ProviderError::new(
                ProviderErrorKind::Authentication,
                format!(
                    "{} is not set and the secret store is locked: unlock it to use the {} plugin's API key",
                    self.api.variable,
                    self.keyless.label()
                ),
            )),
            // No key: the keyless client fails with the words that say where to set one.
            (_, None) => self.keyless.stream(request).await,
        }
    }
}
