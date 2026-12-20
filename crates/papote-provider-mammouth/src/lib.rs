//! Mammouth (mammouth.ai) as a Papote provider: `https://api.mammouth.ai/v1`, an
//! OpenAI-compatible API in front of several vendors' models, on
//! [`papote_provider_openai_compat`]. This crate holds what is Mammouth's own: its address,
//! where its key comes from, the models offered for conversations (its image models left out),
//! their prices and the tier defaults.
//!
//! The key comes from the caller: `papote-server` reads [`KEY_VARIABLE`], else the Mammouth
//! plugin's secret [`KEY_SECRET`] in Papote's secret store. It is sent as `Authorization:
//! Bearer`, removed from any error text, never logged.
//!
//! Mammouth also answers `GET https://api.mammouth.ai/key/info` (the credits a key spent); it
//! is not read here.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

use papote_core::agent_file::Tier;
use papote_core::choice::ModelOption;
use papote_core::provider::{ModelPrice, PriceTable, ProviderError};
use papote_provider_openai_compat::{
    CompatConfig, CompatNetwork, CompatProvider, RemoteModel, provider as compat_provider,
};
use serde_json::Value;
use std::collections::BTreeMap;

/// The provider id, as in `mammouth/<model>`; also the id of the plugin whose secret holds the
/// key.
pub const PROVIDER: &str = "mammouth";

/// The provider's display name.
pub const LABEL: &str = "Mammouth";

/// The API's root (Mammouth's docs, checked 2026-12-17).
pub const DEFAULT_BASE_URL: &str = "https://api.mammouth.ai/v1";

/// The environment variable the key is read from first (the name Mammouth's docs use).
pub const KEY_VARIABLE: &str = "MAMMOUTH_API_KEY";

/// The id of the secret, declared by the Mammouth plugin, that holds the key otherwise:
/// `secret:mammouth/apiKey`.
pub const KEY_SECRET: &str = "apiKey";

/// The model of new conversations on Mammouth: its balanced tier.
pub const DEFAULT_MODEL: &str = "claude-sonnet-5-5";

/// The models offered before a Detect lists Mammouth's, or when it could not (Mammouth's docs,
/// checked 2026-12-17). Whether a model calls tools depends on its vendor, Mammouth says; the
/// ones listed here do.
const MODELS: &[(&str, &str)] = &[
    ("claude-opus-5-5", "Claude Opus 5.5"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5"),
    ("claude-haiku-5-5", "Claude Haiku 5.5"),
    ("gpt-6.2-sol", "GPT-6.2 Sol"),
    ("gpt-6-luna", "GPT-6 Luna"),
    ("mistral-large-4", "Mistral Large 4"),
    ("gemini-4-hydrogen", "Gemini 4 Hydrogen"),
    ("glm-5.3-flash", "GLM-5.3 Flash"),
    ("mammouth-recommended", "Mammouth recommended"),
];

/// The image models Mammouth's docs name, never offered for a conversation.
const IMAGE_MODELS: &[&str] = &["gpt-image-2", "gemini-nano-banana-2.1"];

/// Words of an id that mark a model which does not write text (images, video, speech,
/// embeddings), for the ones a listing adds after this release.
const NOT_CHAT_WORDS: &[&str] = &[
    "image",
    "imagen",
    "banana",
    "dall",
    "flux",
    "midjourney",
    "ideogram",
    "recraft",
    "sora",
    "veo",
    "embed",
    "embedding",
    "tts",
    "whisper",
    "transcribe",
    "moderation",
];

/// The tier defaults: Claude's families (`haiku`, `sonnet`, `opus` would find them too; named
/// here so a listing's other `opus` never takes the place).
const TIERS: [(Tier, &str); 3] = [
    (Tier::Fast, "claude-haiku-5-5"),
    (Tier::Balanced, "claude-sonnet-5-5"),
    (Tier::Best, "claude-opus-5-5"),
];

const fn price(input: f64, output: f64) -> ModelPrice {
    // Cache reads and writes, not in Mammouth's table, are priced as input.
    ModelPrice {
        input,
        output,
        cache_read: input,
        cache_write: input,
    }
}

/// Prices in US dollars per million tokens, input and output (Mammouth's docs, checked
/// 2026-12-17). The dearest comes first: it prices the models not listed.
const PRICES: &[(&str, ModelPrice)] = &[
    ("claude-opus-5-5", price(4.0, 20.0)),
    ("claude-sonnet-5-5", price(2.0, 10.0)),
    ("gpt-6.2-sol", price(2.0, 10.0)),
    ("gemini-4-hydrogen", price(1.50, 7.50)),
    ("mistral-large-4", price(1.36, 4.18)),
    ("claude-haiku-5-5", price(0.10, 0.50)),
    ("gpt-6-luna", price(0.10, 0.50)),
    ("glm-5.3-flash", price(0.15, 0.50)),
    // Priced as Mammouth's current pick behind it, `gpt-6-luna` (Mammouth's docs).
    ("mammouth-recommended", price(0.10, 0.50)),
];

/// The price table. A model not in it (one a listing adds after this release) is priced as
/// the dearest, so the per-turn cost cap never undercounts.
pub fn prices() -> PriceTable {
    PriceTable {
        models: PRICES
            .iter()
            .map(|(id, p)| ((*id).to_owned(), *p))
            .collect(),
        fallback: PRICES[0].1,
    }
}

/// The built-in models, with their display names. None takes an effort, and none is sent an
/// image (the engine sends text and tools only).
pub fn models() -> Vec<ModelOption> {
    MODELS.iter().map(|(id, label)| option(id, label)).collect()
}

fn option(id: &str, label: &str) -> ModelOption {
    ModelOption::new(id, label)
}

/// Whether a listed model writes text: not one of [`IMAGE_MODELS`], no word of
/// [`NOT_CHAT_WORDS`] in its id, and, when the entry says its output modalities, `text` among
/// them.
fn writes_text(model: &RemoteModel) -> bool {
    let id = model.id.to_ascii_lowercase();
    if IMAGE_MODELS.contains(&id.as_str())
        || id
            .split(|c: char| !c.is_ascii_alphanumeric())
            .any(|w| NOT_CHAT_WORDS.contains(&w))
    {
        return false;
    }
    let said = [
        &model.raw["output_modalities"],
        &model.raw["architecture"]["output_modalities"],
    ];
    said.into_iter()
        .filter_map(Value::as_array)
        .all(|outputs| outputs.iter().any(|o| o.as_str() == Some("text")))
}

/// The models of a `GET /models` answer that can run a conversation: those that write text
/// ([`writes_text`]), in Mammouth's order, each once. A built-in model keeps its display name;
/// another is named by its id.
pub fn conversation_models(listed: &[RemoteModel]) -> Vec<ModelOption> {
    let mut out: Vec<ModelOption> = Vec::new();
    for model in listed {
        if !writes_text(model) || out.iter().any(|m| m.id == model.id) {
            continue;
        }
        let label = MODELS
            .iter()
            .find(|(id, _)| *id == model.id)
            .map_or(model.id.as_str(), |(_, label)| label);
        out.push(option(&model.id, label));
    }
    out
}

/// Papote's default model of each tier: Claude Haiku, Sonnet and Opus 5.5. One the provider no
/// longer offers is passed over by the tiers, which then look for the families' names.
pub fn tier_defaults() -> BTreeMap<Tier, String> {
    TIERS
        .iter()
        .map(|(tier, id)| (*tier, (*id).to_owned()))
        .collect()
}

/// The network to Mammouth at `base_url` with `api_key`: the provider's, and the one Detect
/// lists models with.
pub fn network(api_key: Option<String>, base_url: &str) -> Result<CompatNetwork, ProviderError> {
    let mut config = CompatConfig::new(base_url, api_key);
    config.missing_key_message = format!(
        "no Mammouth API key: set {KEY_VARIABLE} before starting Papote, or the Mammouth plugin's API key, then press Detect in Settings › Providers & models"
    );
    CompatNetwork::new(config)
}

/// The Mammouth provider over HTTP, offering `models` (the built-in ones when empty).
pub fn provider(
    api_key: Option<String>,
    base_url: &str,
    models: Vec<ModelOption>,
) -> Result<CompatProvider, ProviderError> {
    let models = if models.is_empty() {
        self::models()
    } else {
        models
    };
    Ok(compat_provider(
        PROVIDER,
        LABEL,
        prices(),
        models,
        network(api_key, base_url)?,
    ))
}

#[cfg(test)]
mod tests;
