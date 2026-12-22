//! Mistral's API as a Papote provider: `https://api.mistral.ai/v1`, OpenAI-style chat
//! completions with function tools, on [`papote_provider_openai_compat`]. This crate holds what
//! is Mistral's own: its address, where its key comes from, the models offered for
//! conversations (only those able to call tools), their prices and the tier defaults.
//!
//! The key comes from the caller: `papote-server` reads [`KEY_VARIABLE`], else the Mistral
//! plugin's secret [`KEY_SECRET`] in Papote's secret store. It is sent as `Authorization:
//! Bearer`, removed from any error text, never logged.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

use papote_core::agent_file::Tier;
use papote_core::choice::ModelOption;
use papote_core::provider::{ModelPrice, PriceTable, ProviderError};
use papote_provider_openai_compat::{
    CompatConfig, CompatNetwork, CompatProvider, RemoteModel, provider as compat_provider,
};
use std::collections::BTreeMap;

/// The provider id, as in `mistral/<model>`; also the id of the plugin whose secret holds the
/// key.
pub const PROVIDER: &str = "mistral";

/// The provider's display name.
pub const LABEL: &str = "Mistral";

/// The API's root (docs.mistral.ai, checked 2026-12-17).
pub const DEFAULT_BASE_URL: &str = "https://api.mistral.ai/v1";

/// The environment variable the key is read from first (Mistral's own name for it).
pub const KEY_VARIABLE: &str = "MISTRAL_API_KEY";

/// The id of the secret, declared by the Mistral plugin, that holds the key otherwise:
/// `secret:mistral/apiKey`.
pub const KEY_SECRET: &str = "apiKey";

/// The model of new conversations on Mistral: its balanced tier.
pub const DEFAULT_MODEL: &str = "mistral-medium-latest";

/// The models offered before a Detect lists Mistral's, or when it could not: the `-latest`
/// aliases of its general models, each able to call tools (docs.mistral.ai, checked
/// 2026-12-17). The first three are the tier defaults.
const MODELS: &[(&str, &str)] = &[
    ("mistral-large-latest", "Mistral Large"),
    ("mistral-medium-latest", "Mistral Medium"),
    ("mistral-small-latest", "Mistral Small"),
    ("codestral-latest", "Codestral"),
];

/// Each tier's default, and the word of the id that stands in when the listing lacks it.
const TIERS: [(Tier, &str, &str); 3] = [
    (Tier::Fast, "mistral-small-latest", "small"),
    (Tier::Balanced, "mistral-medium-latest", "medium"),
    (Tier::Best, "mistral-large-latest", "large"),
];

/// `input` and `output` in US dollars per million tokens; cache reads and writes, which
/// Mistral's catalogue does not price apart, at the input price.
const fn price(input: f64, output: f64) -> ModelPrice {
    ModelPrice {
        input,
        output,
        cache_read: input,
        cache_write: input,
    }
}

/// Mistral's prices in US dollars per million tokens, input / output, by API id: each line
/// lists the ids and aliases that share one price (docs.mistral.ai/models, read 2026-12-17).
/// Mistral Large 4 alone prices its cached input (0.07).
const PRICES: &[(&[&str], ModelPrice)] = &[
    (
        &[
            "mistral-large-4",
            "mistral-large-4-0",
            "mistral-large-latest",
        ],
        ModelPrice {
            cache_read: 0.07,
            ..price(0.7, 2.1)
        },
    ),
    (&["mistral-large-2512"], price(0.5, 1.5)),
    (&["mistral-large-2411"], price(2.0, 6.0)),
    (
        &["mistral-medium-3-5", "mistral-medium-latest"],
        price(1.5, 7.5),
    ),
    (
        &["mistral-medium-2505", "mistral-medium-2508"],
        price(0.4, 2.0),
    ),
    (
        &["mistral-small-2603", "mistral-small-latest"],
        price(0.15, 0.6),
    ),
    (
        &[
            "mistral-small-2506",
            "mistral-small-2503",
            "mistral-small-2501",
            "mistral-small-2409",
        ],
        price(0.1, 0.3),
    ),
    (
        &[
            "magistral-medium-2509",
            "magistral-medium-2507",
            "magistral-medium-2506",
            "magistral-medium-latest",
        ],
        price(2.0, 5.0),
    ),
    (
        &[
            "magistral-small-2509",
            "magistral-small-2507",
            "magistral-small-2506",
            "magistral-small-latest",
        ],
        price(0.5, 1.5),
    ),
    (
        &[
            "devstral-2512",
            "devstral-latest",
            "devstral-medium-latest",
            "devstral-medium-2507",
        ],
        price(0.4, 2.0),
    ),
    (
        &[
            "devstral-small-2507",
            "devstral-small-2505",
            "labs-devstral-small-2512",
            "devstral-small-latest",
        ],
        price(0.1, 0.3),
    ),
    (
        &["codestral-2508", "codestral-2501", "codestral-latest"],
        price(0.3, 0.9),
    ),
    (
        &["ministral-14b-2512", "ministral-14b-latest"],
        price(0.2, 0.2),
    ),
    (
        &["ministral-8b-2512", "ministral-8b-latest"],
        price(0.15, 0.15),
    ),
    (&["ministral-8b-2410"], price(0.1, 0.1)),
    (
        &["ministral-3b-2512", "ministral-3b-latest"],
        price(0.1, 0.1),
    ),
    (&["ministral-3b-2410"], price(0.04, 0.04)),
    (
        &["open-mistral-nemo", "open-mistral-nemo-2407"],
        price(0.15, 0.15),
    ),
    (
        &["pixtral-large-2411", "pixtral-large-latest"],
        price(2.0, 6.0),
    ),
    (&["pixtral-12b-2409"], price(0.15, 0.15)),
    (
        &[
            "zai-glm-5-3",
            "zai-glm-5",
            "zai-glm-latest",
            "zai-glm-5-2",
            "glm-5-2",
            "zai-glm-5-4",
        ],
        price(1.4, 4.4),
    ),
    (&["zai-glm-5-3-flash"], price(0.15, 0.5)),
    (&["deepseek-v4-1-flash-1017"], price(0.3, 1.2)),
];

/// The price of a model [`PRICES`] does not name (one a listing adds after this release): the
/// dearest input and the dearest output above (2 in, Large 2411 and the others; 7.5 out,
/// Medium 3.5), so the per-turn cost cap never undercounts. An estimate, not a price:
/// `provider.status` says no price for such a model.
const FALLBACK: ModelPrice = price(2.0, 7.5);

/// The price table: [`PRICES`] by id, [`FALLBACK`] for any other.
pub fn prices() -> PriceTable {
    PriceTable {
        models: PRICES
            .iter()
            .flat_map(|(ids, p)| ids.iter().map(|id| ((*id).to_owned(), *p)))
            .collect(),
        fallback: FALLBACK,
    }
}

/// The built-in models, with their display names. None takes an effort, and none is sent an
/// image (the engine sends text and tools only).
pub fn models() -> Vec<ModelOption> {
    MODELS
        .iter()
        .map(|(id, label)| ModelOption::new(*id, *label))
        .collect()
}

/// The models of a `GET /models` answer that can run a conversation: those whose
/// `capabilities.function_calling` is `true` (a conversation always offers tools) and whose
/// `capabilities.completion_chat` is not `false`, in Mistral's order, each once. A built-in
/// model keeps its display name; another is named by its id.
pub fn conversation_models(listed: &[RemoteModel]) -> Vec<ModelOption> {
    let mut out: Vec<ModelOption> = Vec::new();
    for model in listed {
        let capabilities = &model.raw["capabilities"];
        let tools = capabilities["function_calling"].as_bool() == Some(true);
        let chat = capabilities["completion_chat"].as_bool() != Some(false);
        if !(tools && chat) || out.iter().any(|m| m.id == model.id) {
            continue;
        }
        let label = MODELS
            .iter()
            .find(|(id, _)| *id == model.id)
            .map_or_else(|| model.id.clone(), |(_, label)| (*label).to_owned());
        out.push(ModelOption::new(model.id.clone(), label));
    }
    out
}

/// Papote's default model of each tier among `offered`: `mistral-small-latest`, `-medium-` and
/// `-large-` when offered, else the first offered model whose id has `small`, `medium` or
/// `large` as a word (a `-latest` alias first). A tier with neither is left out.
pub fn tier_defaults(offered: &[ModelOption]) -> BTreeMap<Tier, String> {
    let has_word = |id: &str, word: &str| id.split(['-', '.', '_']).any(|w| w == word);
    TIERS
        .iter()
        .filter_map(|(tier, preferred, word)| {
            let named = offered.iter().find(|m| m.id == *preferred);
            let alias = || {
                offered
                    .iter()
                    .filter(|m| has_word(&m.id, word))
                    .find(|m| m.id.ends_with("-latest"))
            };
            let any = || offered.iter().find(|m| has_word(&m.id, word));
            named
                .or_else(alias)
                .or_else(any)
                .map(|m| (*tier, m.id.clone()))
        })
        .collect()
}

/// The network to Mistral at `base_url` with `api_key`: the provider's, and the one Detect lists
/// models with. `stream_options` is not sent (Mistral refuses fields it does not know); its
/// last streamed chunk carries the usage anyway. Tool-call ids are sent as nine letters and
/// digits, which Mistral requires: the ids other providers made are mapped to such ids.
pub fn network(api_key: Option<String>, base_url: &str) -> Result<CompatNetwork, ProviderError> {
    let mut config = CompatConfig::new(base_url, api_key);
    config.include_usage = false;
    config.short_tool_ids = true;
    config.missing_key_message = format!(
        "no Mistral API key: set {KEY_VARIABLE} before starting Papote, or the Mistral plugin's API key, then press Detect in Settings › Providers & models"
    );
    CompatNetwork::new(config)
}

/// The Mistral provider over HTTP, offering `models` (the built-in ones when empty).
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
