//! The models a CLI offers and what they cost.

use crate::cli::Cli;
use papote_core::choice::ModelOption;
use papote_core::provider::{ModelPrice, PriceTable};

/// The model of new conversations: the CLI's own choice (no `--model`).
pub const DEFAULT_MODEL: &str = "default";

/// The start of the session id Papote saves before a conversation's first segment. The CLI
/// names its sessions itself and says the name in its first line, which replaces this one; a
/// segment never resumes an id that starts so (its first segment ended before that line).
pub const PENDING: &str = "pending-";

/// A model offered: its id, its label and its price.
pub type ModelRow = (&'static str, &'static str, ModelPrice);

/// A price in US dollars per million tokens. The CLIs bill no cache write apart: it costs as
/// much as input.
pub const fn price(input: f64, output: f64, cache_read: f64) -> ModelPrice {
    ModelPrice {
        input,
        output,
        cache_read,
        cache_write: input,
    }
}

/// Prices of the models `C` offers; any other (the default's, which the CLI chooses) at the
/// first, which is the dearest.
pub fn prices<C: Cli>() -> PriceTable {
    PriceTable {
        models: C::MODELS
            .iter()
            .map(|(id, _, p)| ((*id).to_owned(), *p))
            .collect(),
        fallback: C::MODELS[0].2,
    }
}

/// The models `C` offers: the CLI's default, then the full ids.
pub fn models<C: Cli>() -> Vec<ModelOption> {
    std::iter::once((DEFAULT_MODEL, "Default"))
        .chain(C::MODELS.iter().map(|(id, label, _)| (*id, *label)))
        .map(|(id, label)| ModelOption::new(id, label).with_takes_effort(C::TAKES_EFFORT))
        .collect()
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;
