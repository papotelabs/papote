//! Google's Gemini CLI (`gemini`) as a Papote provider: the person chats on their own Gemini
//! sign-in (a Google account, `GEMINI_API_KEY` or Vertex AI).
//!
//! Like Claude Code, the CLI runs the whole loop, so it is an **outside agent**
//! ([`papote_core::outside::OutsideAgent`]): each segment of a turn is one `gemini` process
//! started through `papote-process` ([`segment`]), the prompt on its stdin, its
//! `--output-format stream-json` read into Papote's events ([`parse`], [`steps`]), and
//! Papote's tools served to it over a loopback MCP endpoint so every call passes the
//! engine's gates. Every built-in tool of the CLI is off and it runs in its `default` approval
//! mode, Papote's server trusted: the CLI neither asks nor runs anything on its own
//! ([`command`]). It always runs in its scratch folder, never the conversation's working
//! folder, whose files would otherwise configure it ([`Gemini`]'s `RUNS_IN_WORKING_FOLDER`).
//! [`detect`] says whether a usable `gemini` is installed.
//!
//! What runs a CLI is shared with the other CLI providers
//! ([`papote_provider_cli_common`]): [`Gemini`] says what is Gemini's own.
//!
//! What the CLI lacks, and Papote therefore does not offer on it: images with the prompt, an
//! effort, messages taken while a segment runs, its own compaction, and token counts per model
//! call (the run's counts come once, at its end).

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

/// The provider id, as in `gemini-cli/<model>`.
pub const PROVIDER: &str = "gemini-cli";

/// Its display name.
pub const LABEL: &str = "Gemini CLI";

/// The Gemini CLI provider.
pub type GeminiCliProvider = papote_provider_cli_common::CliProvider<Gemini>;

/// The Gemini CLI, as the providers that run a CLI per segment know it.
pub struct Gemini;

/// The models offered, with their prices in US dollars per million tokens: Google's list
/// prices as of 2026 (not checked against the live price page). A Pro model is priced at its
/// rate for prompts over 200k tokens, so a cap never undercounts. The CLI writes no cache of
/// its own that is billed apart. Most expensive first: it prices any model not listed (the
/// CLI's own default, a newer one).
const MODELS: &[ModelRow] = &[
    (
        "gemini-3-pro-preview",
        "Gemini 3 Pro (preview)",
        price(4.0, 18.0, 0.40),
    ),
    ("gemini-2.5-pro", "Gemini 2.5 Pro", price(2.5, 15.0, 0.25)),
    (
        "gemini-3-flash-preview",
        "Gemini 3 Flash (preview)",
        price(0.5, 3.0, 0.05),
    ),
    (
        "gemini-2.5-flash",
        "Gemini 2.5 Flash",
        price(0.3, 2.5, 0.03),
    ),
    (
        "gemini-2.5-flash-lite",
        "Gemini 2.5 Flash-Lite",
        price(0.1, 0.4, 0.01),
    ),
];

/// Words of the CLI's complaint about a session to resume that it does not have (lowercase).
const LOST_SESSION: &[&str] = &[
    "invalid session identifier",
    "no previous sessions found",
    "session not found",
    "could not find session",
];

impl Cli for Gemini {
    const ID: &'static str = PROVIDER;
    const LABEL: &'static str = LABEL;
    const BIN: &'static str = "gemini";
    const MODELS: &'static [ModelRow] = MODELS;
    // The CLI has no effort flag, and its prompt is the text of stdin (no image).
    const TAKES_EFFORT: bool = false;
    const LOST_SESSION: &'static [&'static str] = LOST_SESSION;
    // The CLI reads files of the folder it runs in that the system settings do not override
    // (a `.env`, the project's `.gemini/settings.json`): a working folder, maybe a cloned
    // repository, must not configure it. It needs nothing there: its own tools are off, and
    // Papote's act on the working folder from Papote's process.
    const RUNS_IN_WORKING_FOLDER: bool = false;

    type Parsed = parse::Parsed;
    type Parser = parse::Parser;
    type Steps = steps::Steps;

    fn resume_id(session: &SessionStart) -> Option<&str> {
        command::resume_id(session)
    }

    fn steps(_: &SegmentRequest) -> steps::Steps {
        steps::Steps::default()
    }

    fn classify(words: &str) -> ProviderError {
        parse::classify(None, words)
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
    papote_provider_cli_common::models::prices::<Gemini>()
}

/// The models offered: the CLI's default, then the full ids. None takes an effort (the CLI
/// has no such flag) nor images (its prompt is the text of stdin).
pub fn models() -> Vec<ModelOption> {
    papote_provider_cli_common::models::models::<Gemini>()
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
        let p = GeminiCliProvider::new(Config::new(None, PathBuf::from("data")));
        let models = p.models();
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "default",
                "gemini-3-pro-preview",
                "gemini-2.5-pro",
                "gemini-3-flash-preview",
                "gemini-2.5-flash",
                "gemini-2.5-flash-lite",
            ]
        );
        assert!(models.iter().all(|m| !m.takes_effort && !m.takes_images));
        assert_eq!(p.kind(), ProviderKind::OutsideAgent);
        assert!(p.outside().is_some());
        assert_eq!((p.name(), p.label()), ("gemini-cli", "Gemini CLI"));
        let tier = |t| suggested_model(&models, t);
        assert_eq!(tier(Tier::Fast).as_deref(), Some("gemini-2.5-flash-lite"));
        assert_eq!(
            tier(Tier::Balanced).as_deref(),
            Some("gemini-3-flash-preview")
        );
        assert_eq!(tier(Tier::Best).as_deref(), Some("gemini-3-pro-preview"));
        assert_eq!(p.price("default"), p.price("gemini-3-pro-preview"));
        assert!(p.price("gemini-2.5-flash").output < p.price("gemini-2.5-pro").output);
    }

    #[test]
    fn a_new_session_is_a_stand_in_until_the_cli_names_it() {
        let p = GeminiCliProvider::new(Config::new(None, PathBuf::from("data")));
        let a = p.new_session_id();
        assert!(a.starts_with(PENDING) && a.len() > PENDING.len());
        assert_ne!(a, p.new_session_id());
    }

    #[tokio::test]
    async fn without_gemini_a_turn_fails_saying_to_install_it() {
        let data = tempfile::tempdir().unwrap();
        let p = GeminiCliProvider::new(Config::new(None, data.path().to_owned()));
        let session = SessionStart::New(p.new_session_id());
        let request = crate::command::tests::request(session, DEFAULT_MODEL);
        let Err(e) = p.start(request).await else {
            panic!("no gemini, no segment");
        };
        assert_eq!(e.kind, ProviderErrorKind::Unavailable);
        assert!(e.message.contains("npm install -g @google/gemini-cli"));
    }
}
