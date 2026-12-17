//! OpenAI's own API as a compatible provider: its address, its models and prices, its tiers.
//!
//! The models, prices and tiers are as known on 2026-12 (platform.openai.com pricing); they were
//! not checked live when written. A model OpenAI lists that is not here is still offered once
//! [`CompatProvider::refresh_models`] has run, priced at [`FALLBACK`] so the per-turn cost cap
//! never undercounts.

use crate::{CompatConfig, CompatProvider, Dialect, NetworkConfig};
use papote_core::agent_file::Tier;
use papote_core::choice::ModelOption;
use papote_core::provider::{ModelPrice, PriceTable, ProviderError};
use std::collections::BTreeMap;
use std::time::Duration;

/// The provider id, as in `openai/<model>`.
pub const PROVIDER: &str = "openai";

/// The provider's display name.
pub const LABEL: &str = "OpenAI";

/// The API's root; a release build sends the key only here.
pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";

/// The environment variable the key is read from.
pub const KEY_VARIABLE: &str = "OPENAI_API_KEY";

/// The model of new conversations on OpenAI when none is named: the balanced tier's.
pub const DEFAULT_MODEL: &str = "gpt-5.1";

/// OpenAI bills no cache writes; cached input is read at `cache_read`.
const fn price(input: f64, output: f64, cache_read: f64) -> ModelPrice {
    ModelPrice {
        input,
        output,
        cache_read,
        cache_write: input,
    }
}

/// The models offered, the one list: id, display name and price in US dollars per million
/// tokens. Every one takes an effort (`reasoning_effort`) and reads images.
const MODELS: &[(&str, &str, ModelPrice)] = &[
    ("gpt-5.2", "GPT-5.2", price(1.75, 14.0, 0.175)),
    ("gpt-5.1", "GPT-5.1", price(1.25, 10.0, 0.125)),
    ("gpt-5-mini", "GPT-5 mini", price(0.25, 2.0, 0.025)),
    ("gpt-5-nano", "GPT-5 nano", price(0.05, 0.40, 0.005)),
];

/// The price of a model not in [`MODELS`]: the dearest OpenAI lists for text (`gpt-5.2-pro`),
/// so a model the list adds is never under-priced.
pub const FALLBACK: ModelPrice = price(21.0, 168.0, 21.0);

/// Papote's default model of each tier.
const TIERS: [(Tier, &str); 3] = [
    (Tier::Fast, "gpt-5-mini"),
    (Tier::Balanced, DEFAULT_MODEL),
    (Tier::Best, "gpt-5.2"),
];

/// Prices of [`MODELS`], with [`FALLBACK`] for any other.
pub fn prices() -> PriceTable {
    PriceTable {
        models: MODELS
            .iter()
            .map(|(id, _, p)| ((*id).to_owned(), *p))
            .collect(),
        fallback: FALLBACK,
    }
}

/// The models offered before the list is read, with their display names.
pub fn models() -> Vec<ModelOption> {
    MODELS
        .iter()
        .map(|(id, label, _)| ModelOption {
            id: (*id).to_owned(),
            label: (*label).to_owned(),
            takes_effort: true,
            takes_images: true,
        })
        .collect()
}

/// Papote's default model of each tier on OpenAI.
pub fn tiers() -> BTreeMap<Tier, String> {
    TIERS
        .iter()
        .map(|(tier, model)| (*tier, (*model).to_owned()))
        .collect()
}

/// Whether an id of OpenAI's model list is a chat model Chat Completions serves: GPT and
/// o-series models, without the audio, realtime, speech, image, search, embedding and
/// Responses-only (`-pro`, `codex`, `deep-research`) ones.
pub fn is_chat_model(id: &str) -> bool {
    let family = id.starts_with("gpt-")
        || id.starts_with("chatgpt-")
        || (id.starts_with('o') && id[1..].starts_with(|c: char| c.is_ascii_digit()));
    const NOT_CHAT: [&str; 11] = [
        "audio",
        "realtime",
        "tts",
        "transcribe",
        "image",
        "search",
        "embedding",
        "instruct",
        "-pro",
        "codex",
        "deep-research",
    ];
    family && !NOT_CHAT.iter().any(|word| id.contains(word))
}

/// The OpenAI provider over HTTP, at `base_url` ([`DEFAULT_BASE_URL`] but in tests and debug
/// builds). Without a key every turn fails with `authentication`, saying to set
/// [`KEY_VARIABLE`].
pub fn provider(api_key: Option<String>, base_url: &str) -> Result<CompatProvider, ProviderError> {
    CompatProvider::new(config(api_key, base_url))
}

/// The configuration [`provider`] uses, for a caller that changes a part of it.
pub fn config(api_key: Option<String>, base_url: &str) -> CompatConfig {
    CompatConfig {
        id: PROVIDER.to_owned(),
        label: LABEL.to_owned(),
        network: NetworkConfig {
            base_url: base_url.to_owned(),
            api_key,
            // The server sets it to read a key saved in Papote when the variable is unset.
            stored_key: None,
            key_hint: Some(format!(
                "set {KEY_VARIABLE} before starting Papote, or save a key in Settings › \
                 Providers & models"
            )),
            max_retries: 2,
            first_backoff: Duration::from_secs(1),
        },
        dialect: Dialect::OPENAI,
        models: models(),
        prices: prices(),
        tiers: tiers(),
        list_filter: is_chat_model,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::provider::Provider;

    #[test]
    fn every_model_is_priced_offered_and_cheaper_than_the_fallback() -> Result<(), ProviderError> {
        let ids: Vec<String> = models().into_iter().map(|m| m.id).collect();
        let priced: Vec<String> = prices().models.into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, priced);
        for (id, _, p) in MODELS {
            assert!(
                p.input < FALLBACK.input && p.output < FALLBACK.output,
                "{id} is dearer than the fallback"
            );
        }
        for (_, model) in TIERS {
            assert!(ids.iter().any(|id| id == model), "{model} is not offered");
        }
        let p = provider(None, DEFAULT_BASE_URL)?;
        assert_eq!((p.name(), p.label()), ("openai", "OpenAI"));
        assert_eq!(p.price("gpt-9-unknown"), FALLBACK);
        assert_eq!(
            p.tier_defaults().get(&Tier::Balanced).map(String::as_str),
            Some(DEFAULT_MODEL)
        );
        assert_eq!(p.models().len(), MODELS.len());
        Ok(())
    }

    #[test]
    fn only_chat_models_of_the_list_are_kept() {
        for id in [
            "gpt-5.2",
            "gpt-5-mini",
            "gpt-4.1",
            "o3",
            "o4-mini",
            "chatgpt-4o-latest",
        ] {
            assert!(is_chat_model(id), "{id}");
        }
        for id in [
            "text-embedding-3-large",
            "whisper-1",
            "dall-e-3",
            "gpt-image-1",
            "gpt-4o-realtime-preview",
            "gpt-4o-mini-tts",
            "gpt-4o-transcribe",
            "gpt-4o-search-preview",
            "gpt-3.5-turbo-instruct",
            "gpt-5.2-pro",
            "o3-pro",
            "gpt-5-codex",
            "o3-deep-research",
            "omni-moderation-latest",
            "o",
            "",
        ] {
            assert!(!is_chat_model(id), "{id}");
        }
    }
}
