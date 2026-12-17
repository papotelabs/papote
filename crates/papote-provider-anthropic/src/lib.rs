//! Anthropic's Messages API as a Papote provider, built from the three agent-run layers:
//! [`AnthropicPresentation`], [`AnthropicNetwork`] and [`AnthropicParsing`], with the models
//! the API lists ([`AnthropicProvider`]).
//!
//! The key is read at each call ([`key::KeySource`]): the secret `secret:anthropic/apiKey`
//! first (declared by the `anthropic` plugin), then `ANTHROPIC_API_KEY`. It is sent in a
//! header, removed from any error text, never logged.

mod errors;
pub mod key;
pub mod models;
mod network;
mod parsing;
mod presentation;
mod provider;
mod retry;
mod sse;

pub use key::KeySource;
pub use network::{ANTHROPIC_VERSION, AnthropicNetwork, NetworkConfig};
pub use parsing::{AnthropicParser, AnthropicParsing};
pub use presentation::AnthropicPresentation;
pub use provider::AnthropicProvider;

use papote_core::choice::ModelOption;
use papote_core::provider::{PriceTable, ProviderError};
use std::time::Duration;

/// The provider id, as in `anthropic/<model>`.
pub const PROVIDER: &str = "anthropic";

/// The API's address.
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";

/// The provider's display name.
pub const LABEL: &str = "Anthropic";

/// Prices of Papote's own list ([`models::BUILTIN`]). Models not listed are priced as the most
/// expensive one, so the per-turn cost cap never undercounts.
pub fn prices() -> PriceTable {
    let builtin = models::BUILTIN;
    PriceTable {
        models: builtin.iter().map(|b| (b.id.to_owned(), b.price)).collect(),
        // The dearest comes first in the list.
        fallback: builtin[0].price,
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
        let priced: Vec<String> = prices().models.into_iter().map(|(id, _)| id).collect();
        assert_eq!(
            priced,
            labels.iter().map(|(id, _)| id.clone()).collect::<Vec<_>>()
        );
        assert_eq!(
            prices().fallback,
            models::BUILTIN[0].price,
            "the dearest prices the unknown"
        );
        assert_eq!(prices().fallback.output, 40.0);
        let p = provider(KeySource::env_only(None), DEFAULT_BASE_URL)?;
        assert_eq!(p.label(), "Anthropic");
        assert_eq!(p.name(), "anthropic");
        Ok(())
    }
}
