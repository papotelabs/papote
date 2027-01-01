//! Ollama (a local model server) as a Papote provider, on its native API at
//! `http://127.0.0.1:11434`: `POST /api/chat`, streamed as one JSON object per line. This crate
//! holds what is Ollama's own: its address, that it takes no key, the models offered (the
//! names Ollama says it has pulled; none is invented), that running them costs nothing, and
//! the context size each call is given.
//!
//! Not its OpenAI-compatible `/v1`: that API takes no context size, so Ollama runs every call
//! at its default (4,096 tokens on a 16 GB GPU) and silently cuts the start of a longer
//! prompt, which made the model forget earlier turns. Here each call names `num_ctx`
//! ([`window`]) and `truncate: false`, so a prompt that cannot fit is refused, as
//! `context full`, never cut.
//!
//! There is no default model and no tier default: the person picks among the models they
//! pulled.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod errors;
mod network;
mod parsing;
mod presentation;
mod stream;
mod window;

pub use network::OllamaNetwork;
pub use parsing::{OllamaParser, OllamaParsing};
pub use presentation::OllamaPresentation;

use papote_core::choice::ModelOption;
use papote_core::provider::{LayeredProvider, ModelPrice, PriceTable, ProviderError};

/// The provider id, as in `ollama/<model>`.
pub const PROVIDER: &str = "ollama";

/// The provider's display name.
pub const LABEL: &str = "Ollama";

/// Ollama's default address. An address ending in `/v1` (its OpenAI-compatible API, which an
/// older Papote called) is read as the server's.
pub const DEFAULT_BASE_URL: &str = "http://127.0.0.1:11434";

/// A provider on Ollama's native API.
pub type OllamaProvider = LayeredProvider<OllamaPresentation, OllamaNetwork, OllamaParsing>;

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

/// The server's root for a configured address: trailing `/` and a last `/v1` removed.
pub fn server_root(base_url: &str) -> &str {
    let url = base_url.trim_end_matches('/');
    url.strip_suffix("/v1")
        .map_or(url, |u| u.trim_end_matches('/'))
}

/// The network to Ollama at `base_url`: no key is needed, so none is sent.
pub fn network(base_url: &str) -> Result<OllamaNetwork, ProviderError> {
    OllamaNetwork::new(server_root(base_url))
}

/// The Ollama provider over HTTP, offering `models`.
pub fn provider(base_url: &str, models: Vec<ModelOption>) -> Result<OllamaProvider, ProviderError> {
    let p = LayeredProvider::new(
        PROVIDER,
        prices(),
        OllamaPresentation,
        network(base_url)?,
        OllamaParsing,
    )
    .with_label(LABEL);
    Ok(p.with_models(models))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod live_tests;
