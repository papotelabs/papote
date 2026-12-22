//! [`AnthropicProvider`]: the three layers, plus the model list the API gives
//! ([`crate::models::Catalog`]), asked in the background when it is due.

use crate::models::{Ask, Catalog};
use crate::network::AnthropicNetwork;
use crate::parsing::AnthropicParsing;
use crate::presentation::AnthropicPresentation;
use crate::{LABEL, PROVIDER, prices};
use async_trait::async_trait;
use papote_core::choice::ModelOption;
use papote_core::provider::{
    EventStream, LayeredProvider, ModelPrice, ModelRequest, Network, Provider, ProviderError,
    RawStream,
};
use serde_json::Value;
use std::sync::Arc;
use std::time::Instant;

/// The network shared by the layered provider and the model list's asks.
struct SharedNetwork(Arc<AnthropicNetwork>);

#[async_trait]
impl Network for SharedNetwork {
    async fn open(&self, body: Value) -> Result<Box<dyn RawStream>, ProviderError> {
        self.0.open(body).await
    }
}

/// Anthropic's Messages API as a provider. Its models are those the API lists for the key
/// (`GET /v1/models`), asked again every hour (every five minutes after a failure), and
/// Papote's own list until the first answer. Models the price table does not know are priced
/// as the dearest one, so a cost cap never undercounts.
pub struct AnthropicProvider {
    layers: LayeredProvider<AnthropicPresentation, SharedNetwork, AnthropicParsing>,
    network: Arc<AnthropicNetwork>,
    catalog: Arc<Catalog>,
}

impl AnthropicProvider {
    /// The provider over `network`.
    pub fn new(network: AnthropicNetwork) -> Self {
        let network = Arc::new(network);
        let catalog = Arc::new(Catalog::default());
        let layers = LayeredProvider::new(
            PROVIDER,
            prices(),
            AnthropicPresentation::new(catalog.clone()),
            SharedNetwork(network.clone()),
            AnthropicParsing,
        )
        .with_label(LABEL);
        Self {
            layers,
            network,
            catalog,
        }
    }

    /// Asks the API for the models now and offers them; on failure the list offered is
    /// kept. Answers how many models are offered.
    ///
    /// Cancel-safe: when the future is dropped mid-ask, the ask ends as a failed one and the
    /// list offered is left as it was.
    pub async fn refresh_models(&self) -> Result<usize, ProviderError> {
        let Some(ask) = self.catalog.begin() else {
            return Ok(self.catalog.models().len());
        };
        refresh(&self.network, ask, &self.catalog).await
    }

    /// Asks for the models in the background when the list is due and a runtime runs; one
    /// ask at a time. A failure is logged, without the key (the network scrubs it).
    fn refresh_when_due(&self) {
        if !self.catalog.stale(Instant::now()) {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let Some(ask) = self.catalog.begin() else {
            return;
        };
        let (network, catalog) = (self.network.clone(), self.catalog.clone());
        runtime.spawn(async move {
            if let Err(e) = refresh(&network, ask, &catalog).await {
                eprintln!("papote-server: anthropic: the model list was not read ({e})");
            }
        });
    }
}

/// One ask, begun by the caller ([`Catalog::begin`]); its [`Ask`] ends it, or the drop of this
/// future does.
async fn refresh(
    network: &AnthropicNetwork,
    ask: Ask,
    catalog: &Catalog,
) -> Result<usize, ProviderError> {
    let answer = network.list_models().await;
    ask.end(Instant::now(), &answer);
    answer.map(|_| catalog.models().len())
}

#[async_trait]
impl Provider for AnthropicProvider {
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
        self.refresh_when_due();
        self.catalog
            .models()
            .into_iter()
            .map(|m| m.option)
            .collect()
    }

    /// One call; it never asks for the model list itself, so a call sends exactly one request
    /// (the list is asked for when the chip or Settings reads [`Provider::models`]).
    async fn stream(&self, request: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        self.layers.stream(request).await
    }
}
