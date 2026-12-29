//! Why a provider is not usable, as a reason the shell can choose its advice by ("Update it
//! with `claude update`" for a too-old `claude`) without reading the English `detail` line.

use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Why a row is not configured: `ProviderStatus.problem`. Kebab-case on the wire.
/// Only for Anthropic, Claude Code, Codex, Gemini CLI, OpenAI, Mistral, Mammouth and Ollama: the
/// demo and the unsupported rows never have one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ProviderProblem {
    /// No `claude` (or `codex`, `gemini`) was found; for Ollama, nothing answered at
    /// `127.0.0.1:11434`.
    NotFound,
    /// Ollama answered at `127.0.0.1:11434` but lists no model: it runs, and the person pulls
    /// one (`ollama pull <model>`).
    NoModel,
    /// `claude` is older than the oldest version Papote accepts.
    TooOld,
    /// `claude auth status` (or `codex login status`) does not say it is signed in; for
    /// `gemini`, no key, no Vertex AI setup and no cached Google sign-in.
    NotSignedIn,
    /// `claude --version` or `claude auth status` (or `codex --version` or `codex login
    /// status`) could not be started, failed, timed out, or printed no version.
    CheckFailed,
    /// The provider's key is not set, or blank: for Anthropic, none saved in the secret store and
    /// `ANTHROPIC_API_KEY` not set; for OpenAI, Mistral and Mammouth, neither their variable
    /// (`OPENAI_API_KEY`, `MISTRAL_API_KEY`, `MAMMOUTH_API_KEY`) nor their plugin's secret
    /// `apiKey`. A locked store is [`Self::Locked`], never this.
    NoKey,
    /// The key's environment variable is not set and the secret store is locked, so whether a
    /// key is saved there is not known: unlocking the store may make the provider usable. For
    /// Anthropic, OpenAI, Mistral and Mammouth.
    Locked,
    /// A key was found but the provider's API refused it: for OpenAI, Mistral and Mammouth, their
    /// model listing at Detect answered `401`/`403` (or an authentication or permission
    /// error). Other listing failures (timeout, `5xx`, no network) leave the provider usable.
    BadKey,
}

/// What stopped the check of a `claude` that was found ([`super::ClaudeCheck::problem`]).
/// Its `Display` is the few words the page and the log say after the path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeProblem {
    /// Older than `minimum` (`2.1.358`), the oldest accepted.
    TooOld {
        /// The oldest version accepted, dotted.
        minimum: String,
    },
    /// `auth status` answered, but not that it is signed in.
    NotSignedIn,
    /// A run could not be started, failed, timed out or printed no version: the words say
    /// which (`--version timed out`).
    CheckFailed(String),
}

impl ClaudeProblem {
    /// The reason the shell reads.
    pub fn kind(&self) -> ProviderProblem {
        match self {
            Self::TooOld { .. } => ProviderProblem::TooOld,
            Self::NotSignedIn => ProviderProblem::NotSignedIn,
            Self::CheckFailed(_) => ProviderProblem::CheckFailed,
        }
    }
}

impl fmt::Display for ClaudeProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooOld { minimum } => write!(f, "is older than {minimum}"),
            Self::NotSignedIn => f.write_str("not signed in"),
            Self::CheckFailed(words) => f.write_str(words),
        }
    }
}
