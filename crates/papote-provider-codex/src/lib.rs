//! OpenAI's Codex CLI (`codex`) as a Papote provider: the person chats on their own Codex
//! sign-in (a ChatGPT plan or an API key), with no key given to Papote.
//!
//! Like Claude Code, the CLI runs the whole loop, so it is an **outside agent**
//! ([`papote_core::outside::OutsideAgent`]): each segment of a turn is one `codex exec --json`
//! process started through `papote-process` ([`segment`]), the prompt on its stdin, its JSONL
//! events read into Papote's events ([`parse`], [`steps`]), and Papote's tools served to it
//! over a loopback MCP endpoint so every call passes the engine's gates. The CLI
//! runs read-only, never asks, with its own tools off and the person's other MCP servers
//! replaced by Papote's ([`command`]): Papote's approval levels decide. [`detect`] says whether
//! a usable `codex` is installed and signed in.
//!
//! What runs a CLI is shared with the other CLI providers
//! ([`papote_provider_cli_common`]): [`Codex`] says what is Codex's own.
//!
//! What the CLI lacks, and Papote therefore does not offer on it: messages taken while a
//! segment runs, its own compaction, and token counts per model call (the run's counts come
//! once, at its end). Images are not sent yet.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod command;
pub mod detect;
pub mod parse;
mod segment;
mod steps;

use papote_core::choice::ModelOption;
use papote_core::outside::{SegmentRequest, SessionStart};
use papote_core::provider::{PriceTable, ProviderError};
use papote_provider_cli_common::Cli;
use papote_provider_cli_common::models::{ModelRow, price};
use papote_provider_cli_common::segment::Segment;
use papote_provider_cli_common::shared::Shared;
use std::future::Future;

pub use papote_provider_cli_common::{Config, DEFAULT_MODEL, PENDING};

/// The provider id, as in `codex/<model>`.
pub const PROVIDER: &str = "codex";

/// Its display name.
pub const LABEL: &str = "Codex CLI";

/// The Codex CLI provider.
pub type CodexProvider = papote_provider_cli_common::CliProvider<Codex>;

/// The Codex CLI, as the providers that run a CLI per segment know it.
pub struct Codex;

/// The models offered, with OpenAI's list prices in US dollars per million tokens as of 2026
/// (not checked against the live price page; a ChatGPT plan is not billed per token, but
/// Papote's caps count as if it were; OpenAI bills no cache write apart). Most expensive
/// first: it prices any model not listed (the CLI's own default, a newer one), so a cap never
/// undercounts.
const MODELS: &[ModelRow] = &[
    ("gpt-5.3-codex", "GPT-5.3-Codex", price(1.75, 14.0, 0.175)),
    ("gpt-5.2-codex", "GPT-5.2-Codex", price(1.75, 14.0, 0.175)),
    ("gpt-5.2", "GPT-5.2", price(1.75, 14.0, 0.175)),
    (
        "gpt-5.1-codex-max",
        "GPT-5.1-Codex-Max",
        price(1.25, 10.0, 0.125),
    ),
    (
        "gpt-5.1-codex-mini",
        "GPT-5.1-Codex-Mini",
        price(0.25, 2.0, 0.025),
    ),
];

/// Words of the CLI's complaint about a thread to resume that it does not have (lowercase).
const LOST_SESSION: &[&str] = &[
    "no rollout found",
    "no saved session",
    "session not found",
    "thread not found",
    "conversation not found",
    "could not find session",
];

impl Cli for Codex {
    const ID: &'static str = PROVIDER;
    const LABEL: &'static str = LABEL;
    const BIN: &'static str = "codex";
    const MODELS: &'static [ModelRow] = MODELS;
    const TAKES_EFFORT: bool = true;
    const LOST_SESSION: &'static [&'static str] = LOST_SESSION;

    type Parsed = parse::Parsed;
    type Parser = parse::Parser;
    type Steps = steps::Steps;

    fn resume_id(session: &SessionStart) -> Option<&str> {
        command::resume_id(session)
    }

    fn steps(request: &SegmentRequest) -> steps::Steps {
        steps::Steps::new(&request.model, command::resume_id(&request.session))
    }

    fn classify(words: &str) -> ProviderError {
        parse::classify(words)
    }

    fn start(
        shared: &Shared<Self>,
        request: SegmentRequest,
    ) -> impl Future<Output = Result<Segment<Self>, ProviderError>> + Send {
        segment::start(shared, request)
    }
}

/// Prices of the models offered; any other (the default's, which the CLI chooses) at the
/// dearest.
pub fn prices() -> PriceTable {
    papote_provider_cli_common::models::prices::<Codex>()
}

/// The models offered: the CLI's default, then the full ids. Each takes an effort (the CLI's
/// `model_reasoning_effort`, [`command::effort_value`]); none takes images yet.
pub fn models() -> Vec<ModelOption> {
    papote_provider_cli_common::models::models::<Codex>()
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::agent_file::Tier;
    use papote_core::choice::ProviderKind;
    use papote_core::outside::OutsideAgent;
    use papote_core::provider::{Provider, ProviderErrorKind};
    use papote_core::tiers::suggested_model;
    use std::path::PathBuf;

    #[test]
    fn it_offers_the_default_and_full_ids_as_an_outside_agent_with_real_tiers() {
        let p = CodexProvider::new(Config::new(None, PathBuf::from("data")));
        let models = p.models();
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "default",
                "gpt-5.3-codex",
                "gpt-5.2-codex",
                "gpt-5.2",
                "gpt-5.1-codex-max",
                "gpt-5.1-codex-mini",
            ]
        );
        assert!(models.iter().all(|m| m.takes_effort && !m.takes_images));
        assert_eq!(p.kind(), ProviderKind::OutsideAgent);
        assert!(p.outside().is_some());
        assert_eq!((p.name(), p.label()), ("codex", "Codex CLI"));
        let tier = |t| suggested_model(&models, t);
        assert_eq!(tier(Tier::Fast).as_deref(), Some("gpt-5.1-codex-mini"));
        assert_eq!(tier(Tier::Balanced).as_deref(), Some("gpt-5.3-codex"));
        assert_eq!(tier(Tier::Best).as_deref(), Some("gpt-5.1-codex-max"));
        assert_eq!(p.price("default"), p.price("gpt-5.3-codex"));
        assert!(p.price("gpt-5.1-codex-mini").output < p.price("gpt-5.2").output);
    }

    #[test]
    fn a_new_session_is_a_stand_in_until_the_cli_names_it() {
        let p = CodexProvider::new(Config::new(None, PathBuf::from("data")));
        let a = p.new_session_id();
        assert!(a.starts_with(PENDING) && a.len() > PENDING.len());
        assert_ne!(a, p.new_session_id());
    }

    #[tokio::test]
    async fn without_codex_a_turn_fails_saying_to_install_it() {
        let data = tempfile::tempdir().unwrap();
        let p = CodexProvider::new(Config::new(None, data.path().to_owned()));
        let session = SessionStart::New(p.new_session_id());
        let request = crate::command::tests::request(DEFAULT_MODEL, None, session);
        let Err(e) = p.start(request).await else {
            panic!("no codex, no segment");
        };
        assert_eq!(e.kind, ProviderErrorKind::Unavailable);
        assert!(e.message.contains("npm install -g @openai/codex"));
    }
}
