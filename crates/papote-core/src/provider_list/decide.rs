//! The order that picks the default provider: a force › the saved default, if available now ›
//! an Anthropic API key (saved in Papote, or `ANTHROPIC_API_KEY`) › a usable `claude` › a
//! usable `codex` › a signed-in `gemini` › an OpenAI key › a Mistral key › a Mammouth key › an
//! Ollama that answered with a model › the demo. Made at the sidecar's start, after each Detect
//! and after each change of the saved default.

use super::{ApiKeyFound, Detection, Force, ForcedBy, KeyFound};
use crate::provider_pick::Picked;

/// The reason given when the person's saved default is the default.
pub const SAVED_REASON: &str = "your default in Settings › Providers & models";

/// The default provider, why, and the providers the engine offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    /// The default of new conversations.
    pub default: Picked,
    /// Why, in the words of the log line; no secret in it.
    pub reason: String,
    /// The providers to offer, the default first, then in [`Picked::ALL`]'s order.
    pub offered: Vec<Picked>,
}

/// Whether `provider` can run a turn now. The demo can, wherever it is offered (`debug_demo`:
/// a debug build offers it whatever the default).
pub fn can_be_default(provider: Picked, detection: &Detection, debug_demo: bool) -> bool {
    match provider {
        Picked::Anthropic => detection.anthropic_usable(),
        Picked::ClaudeCode => detection.claude.usable(),
        Picked::Codex => detection.codex.usable(),
        Picked::GeminiCli => detection.gemini.usable(),
        Picked::OpenAi => detection.openai.usable(),
        Picked::Mistral => detection.mistral.usable(),
        Picked::Mammouth => detection.mammouth.usable(),
        Picked::Ollama => detection.ollama_usable(),
        Picked::Demo => debug_demo,
    }
}

/// The variable a key-based provider on an OpenAI-compatible API reads its key from, and the
/// name of its plugin, whose secret `apiKey` holds the key otherwise.
pub(super) fn key_names(provider: Picked) -> Option<(&'static str, &'static str)> {
    match provider {
        Picked::OpenAi => Some(("OPENAI_API_KEY", "OpenAI")),
        Picked::Mistral => Some(("MISTRAL_API_KEY", "Mistral")),
        Picked::Mammouth => Some(("MAMMOUTH_API_KEY", "Mammouth")),
        Picked::Anthropic
        | Picked::ClaudeCode
        | Picked::Codex
        | Picked::GeminiCli
        | Picked::Ollama
        | Picked::Demo => None,
    }
}

/// The row line of Ollama: what answered on loopback, in words that are not an error.
pub(super) fn ollama_line(detection: &Detection) -> String {
    match &detection.ollama {
        None => "Ollama is not running: nothing answered at 127.0.0.1:11434".to_owned(),
        Some(models) if models.is_empty() => {
            "127.0.0.1:11434 answered, but no model is pulled yet".to_owned()
        }
        Some(models) => format!("127.0.0.1:11434 answered; {} models pulled", models.len()),
    }
}

/// Where `provider`'s key was found, in a few words: `MISTRAL_API_KEY is set`, `the Mistral
/// plugin's API key is set`. `None` when none was, or its API refused it.
pub(super) fn key_reason(provider: Picked, detection: &Detection) -> Option<String> {
    let (variable, plugin) = key_names(provider)?;
    let check = detection.keyed(provider)?;
    if check.key_refused {
        return None;
    }
    match check.key {
        KeyFound::Env => Some(format!("{variable} is set")),
        KeyFound::Secret => Some(format!("the {plugin} plugin's API key is set")),
        KeyFound::None | KeyFound::Locked => None,
    }
}

/// Picks the default and the providers offered. A force is taken with no availability
/// check (a turn then fails with a card saying why); a saved default that is not available
/// now is skipped, not forgotten.
pub fn decide(
    force: Option<&Force>,
    saved: Option<Picked>,
    detection: &Detection,
    debug_demo: bool,
) -> Decision {
    let keyed = |p: Picked| key_reason(p, detection).map(|why| (p, why));
    let (default, reason) = if let Some(force) = force {
        let named = match force.by {
            ForcedBy::PapoteProvider => format!("PAPOTE_PROVIDER={}", force.provider),
            ForcedBy::ProviderFlag => format!("--provider {}", force.provider),
        };
        (force.provider, force.reason.clone().unwrap_or(named))
    } else if let Some(saved) = saved.filter(|p| can_be_default(*p, detection, debug_demo)) {
        (saved, SAVED_REASON.to_owned())
    } else if detection.anthropic_usable() && detection.anthropic_key == ApiKeyFound::Stored {
        (
            Picked::Anthropic,
            "an Anthropic API key is saved in Papote".to_owned(),
        )
    } else if detection.anthropic_usable() && detection.anthropic_key == ApiKeyFound::Env {
        (Picked::Anthropic, "ANTHROPIC_API_KEY is set".to_owned())
    } else if detection.claude.usable() {
        (Picked::ClaudeCode, detection.claude.line())
    } else if detection.codex.usable() {
        (Picked::Codex, detection.codex.line())
    } else if detection.gemini.usable() {
        (Picked::GeminiCli, detection.gemini.line())
    } else if let Some(found) = keyed(Picked::OpenAi)
        .or_else(|| keyed(Picked::Mistral))
        .or_else(|| keyed(Picked::Mammouth))
    {
        found
    } else if detection.ollama_usable() {
        (Picked::Ollama, ollama_line(detection))
    } else {
        (
            Picked::Demo,
            format!(
                "no Anthropic API key, no usable claude ({}), no usable codex ({}) and no usable gemini ({})",
                detection.claude.line(),
                detection.codex.line(),
                detection.gemini.line()
            ),
        )
    };
    let mut offered = vec![default];
    for other in Picked::ALL {
        if other != default && can_be_default(other, detection, debug_demo) {
            offered.push(other);
        }
    }
    Decision {
        default,
        reason,
        offered,
    }
}
