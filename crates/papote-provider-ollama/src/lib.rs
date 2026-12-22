//! Ollama (a local model server) as a Papote provider: its OpenAI-compatible API at
//! `http://127.0.0.1:11434/v1`, on [`papote_provider_openai_compat`]. This crate holds what is
//! Ollama's own: its address, that it takes no key, the models offered (the names Ollama says
//! it has pulled; none is invented), and that running them costs nothing.
//!
//! There is no default model and no tier default: the person picks among the models they
//! pulled.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

use papote_core::choice::ModelOption;
use papote_core::provider::{ModelPrice, PriceTable, ProviderError};
use papote_provider_openai_compat::{
    CompatConfig, CompatNetwork, CompatProvider, provider as compat_provider,
};

/// The provider id, as in `ollama/<model>`.
pub const PROVIDER: &str = "ollama";

/// The provider's display name.
pub const LABEL: &str = "Ollama";

/// The OpenAI-compatible API's root, on Ollama's default address.
pub const DEFAULT_BASE_URL: &str = "http://127.0.0.1:11434/v1";

/// A model that runs on the person's machine costs nothing.
const FREE: ModelPrice = ModelPrice {
    input: 0.0,
    output: 0.0,
    cache_read: 0.0,
    cache_write: 0.0,
};

/// Every model at no cost, the unknown ones too.
pub fn prices() -> PriceTable {
    PriceTable {
        models: Vec::new(),
        fallback: FREE,
    }
}

/// The models to offer for the `names` Ollama lists (`/api/tags`), in its order, each once and
/// named by its id. Blank names are dropped.
pub fn models_from_names(names: &[String]) -> Vec<ModelOption> {
    let mut out: Vec<ModelOption> = Vec::new();
    for name in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        if !out.iter().any(|m| m.id == name) {
            out.push(ModelOption::new(name, name));
        }
    }
    out
}

/// The network to Ollama at `base_url`: no key is needed, so none is sent.
pub fn network(base_url: &str) -> Result<CompatNetwork, ProviderError> {
    let mut config = CompatConfig::new(base_url, None);
    config.key_required = false;
    CompatNetwork::new(config)
}

/// The Ollama provider over HTTP, offering `models`.
pub fn provider(base_url: &str, models: Vec<ModelOption>) -> Result<CompatProvider, ProviderError> {
    Ok(compat_provider(
        PROVIDER,
        LABEL,
        prices(),
        models,
        network(base_url)?,
    ))
}

#[cfg(test)]
mod tests;
