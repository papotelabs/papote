//! Anthropic's Messages API as a Papote provider, built from the three agent-run layers:
//! [`AnthropicPresentation`], [`AnthropicNetwork`] and [`AnthropicParsing`], with the models
//! the API lists ([`AnthropicProvider`]).
//!
//! The key is read at each call ([`key::KeySource`]): the secret `secret:anthropic/apiKey`
//! first (declared by the `anthropic` plugin), then `ANTHROPIC_API_KEY`. It is sent in a
//! header, removed from any error text, never logged.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod errors;
pub mod key;
pub mod models;
mod network;
mod parsing;
mod presentation;
pub mod prices;
mod provider;

pub use key::KeySource;
pub use network::{ANTHROPIC_VERSION, AnthropicNetwork, NetworkConfig};
pub use parsing::{AnthropicParser, AnthropicParsing};
pub use presentation::AnthropicPresentation;
pub use provider::AnthropicProvider;

use papote_core::choice::{Effort, ModelOption};
use papote_core::provider::{ModelPrice, PriceTable, ProviderError};
use std::time::Duration;

/// The provider id, as in `anthropic/<model>`.
pub const PROVIDER: &str = "anthropic";

/// The API's address.
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";

/// The provider's display name.
pub const LABEL: &str = "Anthropic";

/// Prices of Papote's own list ([`models::BUILTIN`]) and of the other models the API may list
/// or Claude Code may run ([`prices::OTHERS`]: the Haiku, Sonnet, Opus and Fable families). A
/// model in neither is priced at the highest of every rate known ([`prices::dearest`]), so the
/// per-turn cost cap never undercounts it.
pub fn prices() -> PriceTable {
    let models: Vec<(String, ModelPrice)> = models::BUILTIN
        .iter()
        .map(|b| (b.id, b.price))
        .chain(prices::OTHERS.iter().copied())
        .map(|(id, price)| (id.to_owned(), price))
        .collect();
    let fallback = prices::dearest(models.iter().map(|(_, p)| *p));
    PriceTable { models, fallback }
}

/// The effort the Messages API runs a model at when a request has no `output_config.effort`,
/// which is what Papote sends when a conversation sets none: `high`, except `medium` for
/// `claude-opus-5-5` (platform.claude.com, effort documentation).
pub fn default_effort(model: &str) -> Effort {
    if model == "claude-opus-5-5" {
        Effort::Medium
    } else {
        Effort::High
    }
}

/// Papote's own list, before the API answered.
pub fn models() -> Vec<ModelOption> {
    models::Catalog::default()
        .models()
        .into_iter()
        .map(|m| m.option)
        .collect()
}

/// The Anthropic provider over HTTP, its key read from `key` at each call. Two tries more on
/// a rate limit, overload or server error before the answer streams.
pub fn provider(key: KeySource, base_url: &str) -> Result<AnthropicProvider, ProviderError> {
    let network = AnthropicNetwork::new(NetworkConfig {
        base_url: base_url.to_owned(),
        key,
        max_retries: 2,
        first_backoff: Duration::from_secs(1),
    })?;
    Ok(AnthropicProvider::new(network))
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::provider::Provider;

    #[test]
    fn every_model_priced_is_offered_with_its_display_name() -> Result<(), ProviderError> {
        let labels: Vec<(String, String)> = models().into_iter().map(|m| (m.id, m.label)).collect();
        assert_eq!(
            labels,
            [
                ("claude-fable-5-2", "Fable 5.2"),
                ("claude-opus-5-5", "Opus 5.5"),
                ("claude-sonnet-5-5", "Sonnet 5.5"),
            ]
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
        );
        let table = prices();
        for (id, _) in &labels {
            assert!(table.models.iter().any(|(m, _)| m == id), "{id} unpriced");
        }
        // Each family at its own rate, not the fallback's.
        assert_eq!(table.price("claude-haiku-5-5").output, 0.5);
        assert_eq!(table.price("claude-haiku-4-5-20251001").input, 1.0);
        assert_eq!(table.price("claude-haiku-4-5").cache_read, 0.1);
        assert_eq!(table.price("claude-sonnet-4-5").output, 15.0);
        assert_eq!(table.price("claude-opus-4-6").input, 5.0);
        assert_eq!(table.price("claude-fable-5-2").output, 40.0);
        // Only a model known nowhere gets the dearest rates.
        assert_eq!(table.price("claude-mystery-9"), table.fallback);
        assert_eq!((table.fallback.input, table.fallback.output), (15.0, 75.0));
        assert!(
            models().iter().all(|m| {
                let want = if m.id == "claude-opus-5-5" {
                    Effort::Medium
                } else {
                    Effort::High
                };
                m.default_effort == Some(want)
            }),
            "no effort sent: the API's own, medium for Opus 5.5, high for the others"
        );
        let p = provider(KeySource::env_only(None), DEFAULT_BASE_URL)?;
        assert_eq!(p.label(), "Anthropic");
        assert_eq!(p.name(), "anthropic");
        Ok(())
    }
}
