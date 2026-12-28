//! OpenAI-compatible chat-completions APIs as Papote providers: one engine that each such
//! service's provider configures with a [`CompatConfig`] (its address, key, headers and the
//! optional fields it accepts), built from the three agent-run layers [`CompatPresentation`],
//! [`CompatNetwork`] and [`CompatParsing`], plus [`CompatNetwork::list_models`] and
//! [`key_state`] for the Settings page.
//!
//! A service's provider does, in short:
//!
//! ```no_run
//! # fn main() -> Result<(), papote_core::provider::ProviderError> {
//! use papote_core::provider::{ModelPrice, PriceTable};
//! use papote_provider_openai_compat::{CompatConfig, CompatNetwork, provider};
//! let key = std::env::var("EXAMPLE_API_KEY").ok();
//! let mut config = CompatConfig::new("https://api.example.com/v1", key);
//! config.missing_key_message = "no key: set EXAMPLE_API_KEY before starting Papote".into();
//! let network = CompatNetwork::new(config)?;
//! let lister = network.clone(); // for `lister.list_models().await`
//! let price = ModelPrice { input: 1.0, output: 3.0, cache_read: 0.1, cache_write: 1.0 };
//! let prices = PriceTable { models: vec![("model-a".into(), price)], fallback: price };
//! let p = provider("example", "Example", prices, Vec::new(), network);
//! # let _ = (p, lister);
//! # Ok(())
//! # }
//! ```
//!
//! The key is sent as `Authorization: Bearer <key>`, removed from any error text, never logged.
//! Cancelling a call is dropping its stream: the connection closes with it.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod config;
mod errors;
mod estimate;
mod models;
mod network;
mod parsing;
mod presentation;
mod state;

pub use config::CompatConfig;
pub use models::RemoteModel;
pub use network::CompatNetwork;
pub use parsing::{CompatParser, CompatParsing};
pub use presentation::CompatPresentation;
pub use state::{KeyState, key_state};

use papote_core::choice::ModelOption;
use papote_core::provider::{LayeredProvider, PriceTable};

/// A provider on an OpenAI-compatible service.
pub type CompatProvider = LayeredProvider<CompatPresentation, CompatNetwork, CompatParsing>;

/// The provider `id` (as in `<id>/<model>`), shown as `label`, over `network`. `models` are the
/// chip's models; empty, they are those of `prices`, taking no effort. The body follows
/// `network`'s config (usage asked for, the output cap's field).
pub fn provider(
    id: &str,
    label: &str,
    prices: PriceTable,
    models: Vec<ModelOption>,
    network: CompatNetwork,
) -> CompatProvider {
    let presentation = CompatPresentation::new(network.config());
    let p =
        LayeredProvider::new(id, prices, presentation, network, CompatParsing).with_label(label);
    if models.is_empty() {
        p
    } else {
        p.with_models(models)
    }
}

/// [`provider`] offering `models`, or what `builtin_models` gives when `models` is empty.
pub fn provider_offering_builtin_when_empty(
    id: &str,
    label: &str,
    prices: PriceTable,
    models: Vec<ModelOption>,
    builtin_models: fn() -> Vec<ModelOption>,
    network: CompatNetwork,
) -> CompatProvider {
    let models = if models.is_empty() {
        builtin_models()
    } else {
        models
    };
    provider(id, label, prices, models, network)
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::provider::{ModelPrice, Provider};

    fn prices() -> PriceTable {
        let price = ModelPrice {
            input: 1.0,
            output: 1.0,
            cache_read: 0.0,
            cache_write: 0.0,
        };
        PriceTable {
            models: Vec::new(),
            fallback: price,
        }
    }

    fn network() -> CompatNetwork {
        CompatNetwork::new(CompatConfig::new("http://127.0.0.1:1/v1", None))
            .expect("a plain config builds a network")
    }

    fn built_in() -> Vec<ModelOption> {
        vec![ModelOption::new("built-in", "Built-in")]
    }

    #[test]
    fn no_models_given_offers_the_built_in_ones() {
        let p = provider_offering_builtin_when_empty(
            "x",
            "X",
            prices(),
            Vec::new(),
            built_in,
            network(),
        );
        assert_eq!(p.models(), built_in());
    }

    #[test]
    fn models_given_are_offered_instead_of_the_built_in_ones() {
        let given = vec![ModelOption::new("given", "Given")];
        let p = provider_offering_builtin_when_empty(
            "x",
            "X",
            prices(),
            given.clone(),
            built_in,
            network(),
        );
        assert_eq!(p.models(), given);
    }
}
