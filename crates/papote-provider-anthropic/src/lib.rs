//! Anthropic's Messages API as a Papote provider, built from the three agent-run layers:
//! [`AnthropicPresentation`], [`AnthropicNetwork`] and [`AnthropicParsing`].
//!
//! The key comes from the caller (`papote-server` reads `ANTHROPIC_API_KEY` from its environment
//! when it starts). It is sent in a header, removed from any error text, never logged.

mod errors;
mod network;
mod parsing;
mod presentation;
mod sse;

pub use network::{ANTHROPIC_VERSION, AnthropicNetwork, NetworkConfig};
pub use parsing::{AnthropicParser, AnthropicParsing};
pub use presentation::AnthropicPresentation;

use papote_core::choice::{Effort, ModelOption};
use papote_core::provider::{LayeredProvider, ModelPrice, PriceTable, ProviderError};
use std::time::Duration;

/// The provider id, as in `anthropic/<model>`.
pub const PROVIDER: &str = "anthropic";

/// The API's address.
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";

/// The Anthropic provider type.
pub type AnthropicProvider =
    LayeredProvider<AnthropicPresentation, AnthropicNetwork, AnthropicParsing>;

const fn price(input: f64, output: f64, cache_read_share: f64) -> ModelPrice {
    ModelPrice {
        input,
        output,
        cache_read: input * cache_read_share,
        cache_write: input * 1.25,
    }
}

/// The provider's display name.
pub const LABEL: &str = "Anthropic";

/// The models offered, the one list: id, display name and price in US dollars per million
/// tokens (platform.claude.com, checked 2026-11). The most expensive comes first: it prices the
/// models not listed.
const MODELS: &[(&str, &str, ModelPrice)] = &[
    ("claude-fable-5-2", "Fable 5.2", price(8.0, 40.0, 0.025)),
    ("claude-opus-5-5", "Opus 5.5", price(4.0, 20.0, 0.05)),
    ("claude-sonnet-5-5", "Sonnet 5.5", price(2.0, 10.0, 0.05)),
];

/// Prices of [`MODELS`]. Models not listed are priced as the most expensive one, so the
/// per-turn cost cap never undercounts.
pub fn prices() -> PriceTable {
    PriceTable {
        models: MODELS
            .iter()
            .map(|(id, _, p)| ((*id).to_owned(), *p))
            .collect(),
        fallback: MODELS[0].2,
    }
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

/// The models offered, with their display names, each taking an effort
/// (`output_config.effort`; every one listed supports `low` to `max`, platform.claude.com,
/// checked 2026-11).
pub fn models() -> Vec<ModelOption> {
    MODELS
        .iter()
        .map(|(id, label, _)| ModelOption {
            id: (*id).to_owned(),
            label: (*label).to_owned(),
            takes_effort: true,
            // Every model listed reads images (vision documentation, read 2026-11-19).
            takes_images: true,
            default_effort: Some(default_effort(id)),
        })
        .collect()
}

/// The Anthropic provider over HTTP.
pub fn provider(
    api_key: Option<String>,
    base_url: &str,
) -> Result<AnthropicProvider, ProviderError> {
    let network = AnthropicNetwork::new(NetworkConfig {
        base_url: base_url.to_owned(),
        api_key,
        max_retries: 2,
        first_backoff: Duration::from_secs(1),
    })?;
    Ok(LayeredProvider::new(
        PROVIDER,
        prices(),
        AnthropicPresentation,
        network,
        AnthropicParsing,
    )
    .with_label(LABEL)
    .with_models(models()))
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
            price(8.0, 40.0, 0.025),
            "the dearest prices the unknown"
        );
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
        let p = provider(None, DEFAULT_BASE_URL)?;
        assert_eq!(p.label(), "Anthropic");
        Ok(())
    }
}
