//! The order that picks the default provider: a force › the saved default, if available now ›
//! an Anthropic API key (saved in Papote, or `ANTHROPIC_API_KEY`) › a usable `claude` › a
//! usable `codex` › a signed-in `gemini` › the demo. Made at the sidecar's start, after each
//! Detect and after each change of the saved default.

use super::{ApiKeyFound, Detection, Force, ForcedBy};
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
    /// The providers to offer, the default first, then Anthropic, Claude Code, Codex, Gemini
    /// CLI, the demo.
    pub offered: Vec<Picked>,
}

/// Whether `provider` can run a turn now. The demo can, wherever it is offered (`debug_demo`:
/// a debug build offers it whatever the default).
pub fn can_be_default(provider: Picked, detection: &Detection, debug_demo: bool) -> bool {
    match provider {
        Picked::Anthropic => detection.anthropic_key.is_set(),
        Picked::ClaudeCode => detection.claude.usable(),
        Picked::Codex => detection.codex.usable(),
        Picked::GeminiCli => detection.gemini.usable(),
        Picked::Demo => debug_demo,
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
    let (default, reason) = if let Some(force) = force {
        let named = match force.by {
            ForcedBy::PapoteProvider => format!("PAPOTE_PROVIDER={}", force.provider),
            ForcedBy::ProviderFlag => format!("--provider {}", force.provider),
        };
        (force.provider, force.reason.clone().unwrap_or(named))
    } else if let Some(saved) = saved.filter(|p| can_be_default(*p, detection, debug_demo)) {
        (saved, SAVED_REASON.to_owned())
    } else if detection.anthropic_key == ApiKeyFound::Stored {
        (
            Picked::Anthropic,
            "an Anthropic API key is saved in Papote".to_owned(),
        )
    } else if detection.anthropic_key == ApiKeyFound::Env {
        (Picked::Anthropic, "ANTHROPIC_API_KEY is set".to_owned())
    } else if detection.claude.usable() {
        (Picked::ClaudeCode, detection.claude.line())
    } else if detection.codex.usable() {
        (Picked::Codex, detection.codex.line())
    } else if detection.gemini.usable() {
        (Picked::GeminiCli, detection.gemini.line())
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
