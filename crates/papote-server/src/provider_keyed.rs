//! The key-based providers on an OpenAI-compatible API, OpenAI, Mistral and Mammouth, as the sidecar
//! finds and runs them: the key from the provider's environment variable, else from its
//! plugin's secret `apiKey` (`secret:mistral/apiKey`, declared by the Mistral plugin), and,
//! when a key is found, the models its API lists, filtered to those that can run a
//! conversation. The key is never kept in a [`KeyedCheck`], logged or returned.

use papote_core::agent_file::Tier;
use papote_core::choice::ModelOption;
use papote_core::plugin::names::PluginId;
use papote_core::provider::{PriceTable, ProviderError, ProviderErrorKind};
use papote_core::provider_list::{KeyFound, KeyedCheck};
use papote_core::provider_pick::Picked;
use papote_core::secret_store::{SecretKey, SecretStore, SecretStoreError};
use papote_provider_openai_compat::{CompatNetwork, CompatProvider, RemoteModel};
use std::collections::BTreeMap;
use std::time::Duration;

pub use crate::provider_keyed_run::KeyedProvider;

/// How long a Detect waits for a provider's model list.
pub const LIST_TIMEOUT: Duration = Duration::from_secs(10);

/// Reads an environment variable: the process's, or a test's.
pub type EnvReader = dyn Fn(&str) -> Option<String> + Send + Sync;

/// A provider crate's `provider(api_key, base_url, models)`.
pub type MakeProvider =
    fn(Option<String>, &str, Vec<ModelOption>) -> Result<CompatProvider, ProviderError>;

/// One key-based provider: where its key is, where its API is, and its crate's functions.
#[derive(Clone)]
pub struct KeyedApi {
    /// Which provider.
    pub picked: Picked,
    /// The environment variable read first (`MISTRAL_API_KEY`).
    pub variable: &'static str,
    /// The secret's id within the plugin named as the provider (`apiKey`).
    pub secret: &'static str,
    /// The API's root.
    pub base_url: String,
    /// The model of new conversations when it offers it.
    pub default_model: &'static str,
    /// The built-in models.
    pub builtin: fn() -> Vec<ModelOption>,
    /// Its price table, for `provider.status` (the provider itself takes it from its crate).
    pub prices: fn() -> PriceTable,
    /// The models of a listing that can run a conversation.
    pub filter: fn(&[RemoteModel]) -> Vec<ModelOption>,
    /// The tier defaults among the models offered.
    pub tier_defaults: fn(&[ModelOption]) -> BTreeMap<Tier, String>,
    /// The network with a key, to list the models.
    pub network: fn(Option<String>, &str) -> Result<CompatNetwork, ProviderError>,
    /// The provider with a key and its models.
    pub provider: MakeProvider,
}

impl KeyedApi {
    /// OpenAI at `base_url`.
    pub fn openai(base_url: &str) -> Self {
        use papote_provider_openai as o;
        Self {
            picked: Picked::OpenAi,
            variable: o::KEY_VARIABLE,
            secret: o::KEY_SECRET,
            base_url: base_url.to_owned(),
            default_model: o::DEFAULT_MODEL,
            builtin: o::models,
            prices: o::prices,
            filter: o::conversation_models,
            tier_defaults: o::tier_defaults,
            network: o::network,
            provider: o::provider,
        }
    }

    /// Mistral at `base_url`.
    pub fn mistral(base_url: &str) -> Self {
        use papote_provider_mistral as m;
        Self {
            picked: Picked::Mistral,
            variable: m::KEY_VARIABLE,
            secret: m::KEY_SECRET,
            base_url: base_url.to_owned(),
            default_model: m::DEFAULT_MODEL,
            builtin: m::models,
            prices: m::prices,
            filter: m::conversation_models,
            tier_defaults: m::tier_defaults,
            network: m::network,
            provider: m::provider,
        }
    }

    /// Mammouth at `base_url`.
    pub fn mammouth(base_url: &str) -> Self {
        use papote_provider_mammouth as m;
        Self {
            picked: Picked::Mammouth,
            variable: m::KEY_VARIABLE,
            secret: m::KEY_SECRET,
            base_url: base_url.to_owned(),
            default_model: m::DEFAULT_MODEL,
            builtin: m::models,
            prices: m::prices,
            filter: m::conversation_models,
            tier_defaults: |_| papote_provider_mammouth::tier_defaults(),
            network: m::network,
            provider: m::provider,
        }
    }

    /// The models to offer: those a Detect listed, else the built-in ones.
    pub fn offered(&self, check: &KeyedCheck) -> Vec<ModelOption> {
        match &check.listed {
            Some(listed) if !listed.is_empty() => listed.clone(),
            _ => (self.builtin)(),
        }
    }

    /// The model of new conversations among `models`: its default when offered, else its
    /// balanced tier's, else the first.
    pub fn default_model_of(&self, models: &[ModelOption]) -> String {
        let offered = |id: &str| models.iter().any(|m| m.id == id);
        if offered(self.default_model) {
            return self.default_model.to_owned();
        }
        (self.tier_defaults)(models)
            .remove(&Tier::Balanced)
            .or_else(|| models.first().map(|m| m.id.clone()))
            .unwrap_or_else(|| self.default_model.to_owned())
    }

    /// The secret holding the key: `secret:<provider id>/<secret>`.
    fn secret_key(&self) -> Option<SecretKey> {
        let plugin = PluginId::parse(self.picked.id()).ok()?;
        SecretKey::plugin(&plugin, self.secret)
    }
}

/// The key, read now: `env(variable)` when set and not blank, else the plugin's secret. The
/// key is returned for the one call that needs it, with where it was found.
pub async fn find_key(
    api: &KeyedApi,
    env: &EnvReader,
    secrets: &dyn SecretStore,
) -> (KeyFound, Option<String>) {
    if let Some(key) = env(api.variable).filter(|k| !k.trim().is_empty()) {
        return (KeyFound::Env, Some(key));
    }
    let Some(secret) = api.secret_key() else {
        return (KeyFound::None, None);
    };
    match secrets.get(&secret).await {
        Ok(Some(value)) if !value.expose().trim().is_empty() => {
            (KeyFound::Secret, Some(value.into_inner()))
        }
        Ok(_) => (KeyFound::None, None),
        Err(SecretStoreError::Locked) => (KeyFound::Locked, None),
        Err(_) => {
            // Only the provider's name: nothing derived from the secret reaches the log.
            eprintln!(
                "papote-server: the {} key could not be read",
                api.picked.id()
            );
            (KeyFound::None, None)
        }
    }
}

/// The process environment, as [`find_key`] reads it.
pub fn process_env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

/// What a Detect finds of `api`: where its key is and, with a key, the models its API lists
/// that can run a conversation (at most [`LIST_TIMEOUT`]). The key is dropped here.
pub async fn check(api: &KeyedApi, env: &EnvReader, secrets: &dyn SecretStore) -> KeyedCheck {
    let (key, value) = find_key(api, env, secrets).await;
    let Some(value) = value else {
        return KeyedCheck {
            key,
            ..KeyedCheck::default()
        };
    };
    match list(api, value).await {
        Ok(listed) => KeyedCheck {
            key,
            listed: Some(listed),
            list_failed: None,
            key_refused: false,
        },
        // A key was sent, so an authentication error is the API refusing it (`401`/`403`, or
        // an error typed authentication or permission): the provider is not usable. A
        // timeout, a `5xx` or no network leaves it usable on its built-in list.
        Err(e) => KeyedCheck {
            key,
            listed: None,
            key_refused: e.kind == ProviderErrorKind::Authentication,
            list_failed: Some(e.to_string()),
        },
    }
}

/// The models `api` lists with `key`, filtered. Its errors' words hold no key.
async fn list(api: &KeyedApi, key: String) -> Result<Vec<ModelOption>, ProviderError> {
    let network = (api.network)(Some(key), &api.base_url)?;
    let listed = tokio::time::timeout(LIST_TIMEOUT, network.list_models())
        .await
        .map_err(|_| {
            ProviderError::new(
                ProviderErrorKind::Other,
                format!("no answer in {} s", LIST_TIMEOUT.as_secs()),
            )
        })??;
    Ok((api.filter)(&listed))
}

#[cfg(test)]
#[path = "provider_keyed_tests.rs"]
mod tests;
