//! OpenAI's API as a Papote provider: `https://api.openai.com/v1`, chat completions with
//! function tools, on [`papote_provider_openai_compat`]. This crate holds what is OpenAI's own:
//! its address, where its key comes from, the models offered for conversations (the chat models
//! of its list), their prices, the tier defaults, and the two body fields its reasoning models
//! want (`max_completion_tokens`, `reasoning_effort`).
//!
//! The key comes from the caller: `papote-server` reads [`KEY_VARIABLE`], else the OpenAI
//! plugin's secret [`KEY_SECRET`] in Papote's secret store. It is sent as `Authorization:
//! Bearer`, removed from any error text, never logged.
//!
//! The models, prices and tiers are as known in 2026-12 (platform.openai.com); they were not
//! checked against the live API when written.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

use papote_core::agent_file::Tier;
use papote_core::choice::ModelOption;
use papote_core::provider::{ModelPrice, PriceTable, ProviderError};
use papote_provider_openai_compat::{
    CompatConfig, CompatNetwork, CompatProvider, RemoteModel, provider as compat_provider,
};
use std::collections::BTreeMap;

/// The provider id, as in `openai/<model>`; also the id of the plugin whose secret holds the
/// key.
pub const PROVIDER: &str = "openai";

/// The provider's display name.
pub const LABEL: &str = "OpenAI";

/// The API's root.
pub const DEFAULT_BASE_URL: &str = "https://api.openai.com/v1";

/// The environment variable the key is read from first (OpenAI's own name for it).
pub const KEY_VARIABLE: &str = "OPENAI_API_KEY";

/// The id of the secret, declared by the OpenAI plugin, that holds the key otherwise:
/// `secret:openai/apiKey`.
pub const KEY_SECRET: &str = "apiKey";

/// The model of new conversations on OpenAI: its balanced tier.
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

/// The models offered before a Detect lists OpenAI's, or when it could not: id, display name
/// and price in US dollars per million tokens (input, output, cached input). Every one takes
/// an effort (`reasoning_effort`) and reads images.
const MODELS: &[(&str, &str, ModelPrice)] = &[
    ("gpt-5.2", "GPT-5.2", price(1.75, 14.0, 0.175)),
    ("gpt-5.1", "GPT-5.1", price(1.25, 10.0, 0.125)),
    ("gpt-5-mini", "GPT-5 mini", price(0.25, 2.0, 0.025)),
    ("gpt-5-nano", "GPT-5 nano", price(0.05, 0.40, 0.005)),
];

/// The price of a model [`MODELS`] does not name (one a listing adds): the dearest OpenAI
/// lists for text (`gpt-5.2-pro`), so the per-turn cost cap never undercounts. An estimate,
/// not a price: `provider.status` says no price for such a model.
pub const FALLBACK: ModelPrice = price(21.0, 168.0, 21.0);

/// Papote's default model of each tier.
const TIERS: [(Tier, &str); 3] = [
    (Tier::Fast, "gpt-5-mini"),
    (Tier::Balanced, DEFAULT_MODEL),
    (Tier::Best, "gpt-5.2"),
];

/// Words of an id that mark a model Chat Completions does not serve as a conversation: audio,
/// realtime, speech, image, search and embedding models, and the Responses-only ones.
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

/// The `reasoning_effort` words for Papote's low, medium, high and max. `xhigh` exists on some
/// models only: `max` asks for `high`, which every reasoning model takes.
const EFFORTS: [&str; 4] = ["low", "medium", "high", "high"];

/// The price table: [`MODELS`] by id, [`FALLBACK`] for any other.
pub fn prices() -> PriceTable {
    PriceTable {
        models: MODELS
            .iter()
            .map(|(id, _, p)| ((*id).to_owned(), *p))
            .collect(),
        fallback: FALLBACK,
    }
}

/// The built-in models, with their display names. Each takes an effort and reads images.
pub fn models() -> Vec<ModelOption> {
    MODELS
        .iter()
        .map(|(id, label, _)| builtin(id, label))
        .collect()
}

fn builtin(id: &str, label: &str) -> ModelOption {
    ModelOption::new(id, label)
        .with_takes_effort(true)
        .with_takes_images(true)
}

/// Whether an id of OpenAI's model list is a chat model Chat Completions serves: the GPT and
/// o-series models, without those a word of [`NOT_CHAT`] marks.
pub fn is_chat_model(id: &str) -> bool {
    let o_series = id
        .strip_prefix('o')
        .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    let family = id.starts_with("gpt-") || id.starts_with("chatgpt-") || o_series;
    family && !NOT_CHAT.iter().any(|word| id.contains(word))
}

/// The models of a `GET /models` answer that can run a conversation: the built-in ones it
/// lists, in their own order, then its other chat models ([`is_chat_model`]) by id, each once.
/// OpenAI's list says nothing of what a model takes, so one that is not built in is named by
/// its id and said to take neither an effort nor images: a refused field would fail every turn.
pub fn conversation_models(listed: &[RemoteModel]) -> Vec<ModelOption> {
    let is_listed = |id: &str| listed.iter().any(|m| m.id == id);
    let mut out: Vec<ModelOption> = MODELS
        .iter()
        .filter(|(id, _, _)| is_listed(id))
        .map(|(id, label, _)| builtin(id, label))
        .collect();
    let mut others: Vec<&str> = listed
        .iter()
        .map(|m| m.id.as_str())
        .filter(|id| is_chat_model(id) && !MODELS.iter().any(|(known, _, _)| known == id))
        .collect();
    others.sort_unstable();
    others.dedup();
    out.extend(others.into_iter().map(|id| ModelOption::new(id, id)));
    out
}

/// Papote's default model of each tier among `offered`: `gpt-5-mini`, `gpt-5.1` and `gpt-5.2`.
/// A tier whose model is not offered is left out: the tiers then look for the families' names
/// (`mini`, `pro`).
pub fn tier_defaults(offered: &[ModelOption]) -> BTreeMap<Tier, String> {
    TIERS
        .iter()
        .filter(|(_, id)| offered.iter().any(|m| m.id == *id))
        .map(|(tier, id)| (*tier, (*id).to_owned()))
        .collect()
}

/// The network to OpenAI at `base_url` with `api_key`: the provider's, and the one Detect lists
/// models with. The output cap goes as `max_completion_tokens` (its reasoning models refuse
/// `max_tokens`) and the effort as `reasoning_effort`.
pub fn network(api_key: Option<String>, base_url: &str) -> Result<CompatNetwork, ProviderError> {
    let mut config = CompatConfig::new(base_url, api_key);
    config.max_tokens_field = "max_completion_tokens".to_owned();
    config.reasoning_efforts = Some(EFFORTS);
    config.missing_key_message = format!(
        "no OpenAI API key: set {KEY_VARIABLE} before starting Papote, or the OpenAI plugin's API key, then press Detect in Settings › Providers & models"
    );
    CompatNetwork::new(config)
}

/// The OpenAI provider over HTTP, offering `models` (the built-in ones when empty).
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
