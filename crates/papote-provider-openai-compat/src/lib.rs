//! Any OpenAI-compatible Chat Completions API (`<base>/chat/completions`, `<base>/models`) as a
//! Papote provider, built from the three agent-run layers: [`CompatPresentation`],
//! [`CompatNetwork`] and [`CompatParsing`]. OpenAI itself is [`openai`]; another server
//! (Ollama, Mistral, Mammouth) is a [`CompatConfig`] with its base URL, its key, and its
//! [`Dialect`].
//!
//! The key comes from the caller (`papote-server` reads `OPENAI_API_KEY` from its environment
//! for OpenAI). It is sent as a bearer token, removed from any error text, never logged.

mod errors;
mod network;
pub mod openai;
mod parsing;
mod presentation;
mod sse;

pub use network::{CompatNetwork, NetworkConfig};
pub use parsing::{CompatParser, CompatParsing};
pub use presentation::{CompatPresentation, Dialect};

use async_trait::async_trait;
use papote_core::agent_file::Tier;
use papote_core::choice::{ModelOption, ProviderKind};
use papote_core::provider::{
    EventStream, LayeredProvider, ModelPrice, ModelRequest, PriceTable, Provider, ProviderError,
};
use std::collections::BTreeMap;
use std::sync::{PoisonError, RwLock};

/// One OpenAI-compatible provider: who it is, where it is, what it offers.
#[derive(Debug, Clone)]
pub struct CompatConfig {
    /// Its id, as in `<id>/<model>` (`openai`).
    pub id: String,
    /// Its display name (`OpenAI`).
    pub label: String,
    /// Where and how to call it.
    pub network: NetworkConfig,
    /// What its request bodies take.
    pub dialect: Dialect,
    /// The models offered before (or without) a model list, with their display names and what
    /// they take; may be empty for a server whose models are only known by listing them.
    pub models: Vec<ModelOption>,
    /// Prices by model; the fallback prices any other model, so it must be the dearest.
    pub prices: PriceTable,
    /// Papote's default model of each tier ([`Provider::tier_defaults`]).
    pub tiers: BTreeMap<Tier, String>,
    /// Which ids of `GET <base>/models` are chat models worth offering (OpenAI lists
    /// embeddings, speech, images too).
    pub list_filter: fn(&str) -> bool,
}

/// The layers of a compatible provider.
pub type CompatLayers = LayeredProvider<CompatPresentation, CompatNetwork, CompatParsing>;

/// An OpenAI-compatible provider. Its models are the configured ones until
/// [`CompatProvider::refresh_models`] adds those the server lists.
pub struct CompatProvider {
    layers: CompatLayers,
    network: CompatNetwork,
    curated: Vec<ModelOption>,
    models: RwLock<Vec<ModelOption>>,
    tiers: BTreeMap<Tier, String>,
    list_filter: fn(&str) -> bool,
}

impl CompatProvider {
    /// The provider of `config`; nothing is sent yet.
    pub fn new(config: CompatConfig) -> Result<Self, ProviderError> {
        let network = CompatNetwork::new(config.network)?;
        let layers = LayeredProvider::new(
            config.id,
            config.prices,
            CompatPresentation {
                dialect: config.dialect,
            },
            network.clone(),
            CompatParsing,
        )
        .with_label(config.label)
        .with_models(config.models.clone());
        Ok(Self {
            layers,
            network,
            models: RwLock::new(config.models.clone()),
            curated: config.models,
            tiers: config.tiers,
            list_filter: config.list_filter,
        })
    }

    /// Asks the server for its models (`GET <base>/models`) and offers, after the configured
    /// ones, those its filter keeps. Returns how many it offers now. On failure the models are
    /// left as they were.
    pub async fn refresh_models(&self) -> Result<usize, ProviderError> {
        let listed = self.network.list_models().await?;
        let merged = merge_models(&self.curated, &listed, self.list_filter);
        let count = merged.len();
        *self.models.write().unwrap_or_else(PoisonError::into_inner) = merged;
        Ok(count)
    }
}

/// `curated` in its order, then each id of `listed` it lacks that `keep` accepts, sorted. A
/// listed model is named by its id and said to take neither an effort nor images: what it
/// takes is unknown, and a refused field would fail every turn.
pub fn merge_models(
    curated: &[ModelOption],
    listed: &[String],
    keep: fn(&str) -> bool,
) -> Vec<ModelOption> {
    let mut extra: Vec<&String> = listed
        .iter()
        .filter(|id| keep(id) && !curated.iter().any(|m| &m.id == *id))
        .collect();
    extra.sort();
    extra.dedup();
    curated
        .iter()
        .cloned()
        .chain(
            extra
                .into_iter()
                .map(|id| ModelOption::unnamed(id.clone(), false)),
        )
        .collect()
}

#[async_trait]
impl Provider for CompatProvider {
    fn name(&self) -> &str {
        self.layers.name()
    }

    fn label(&self) -> &str {
        self.layers.label()
    }

    fn price(&self, model: &str) -> ModelPrice {
        self.layers.price(model)
    }

    fn models(&self) -> Vec<ModelOption> {
        self.models
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn tier_defaults(&self) -> BTreeMap<Tier, String> {
        self.tiers.clone()
    }

    fn kind(&self) -> ProviderKind {
        ProviderKind::Api
    }

    async fn stream(&self, request: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        self.layers.stream(request).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(id: &str) -> ModelOption {
        ModelOption {
            id: id.into(),
            label: id.to_uppercase(),
            takes_effort: true,
            takes_images: true,
        }
    }

    #[test]
    fn listed_models_follow_the_curated_ones_once_and_filtered() {
        let curated = [named("b"), named("a")];
        let listed = ["z", "a", "embed-1", "c", "z"].map(str::to_owned);
        let merged = merge_models(&curated, &listed, |id| !id.starts_with("embed"));
        let ids: Vec<&str> = merged.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["b", "a", "c", "z"]);
        assert_eq!(merged[1].label, "A", "a curated model keeps its name");
        assert!(!merged[2].takes_effort && !merged[2].takes_images);
        assert_eq!(
            merge_models(&curated, &[], |_| true),
            curated.to_vec(),
            "an empty list keeps the curated ones"
        );
    }
}
