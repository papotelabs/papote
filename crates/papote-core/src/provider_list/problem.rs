//! Why a provider is not usable, as a reason the shell can choose its advice by ("Update it
//! with `claude update`" for a too-old `claude`) without reading the English `detail` line.

use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// Why a row is not configured: `ProviderStatus.problem`. Kebab-case on the wire.
/// Only for Anthropic, Claude Code and OpenAI: the demo and the unsupported rows never have one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ProviderProblem {
    /// No `claude` was found.
    NotFound,
    /// `claude` is older than the oldest version Papote accepts.
    TooOld,
    /// `claude auth status` does not say it is signed in.
    NotSignedIn,
    /// `claude --version` or `claude auth status` could not be started, failed, timed out,
    /// or printed no version.
    CheckFailed,
    /// The provider's variable (`ANTHROPIC_API_KEY`, `OPENAI_API_KEY`) is not set, or blank,
    /// and no key is saved.
    NoKey,
    /// The variable is not set and the secret store is locked (or cannot be read): a key
    /// saved there cannot be used until it is unlocked.
    KeyLocked,
}

/// What stopped the check of a `claude` that was found ([`super::ClaudeCheck::problem`]).
/// Its `Display` is the few words the page and the log say after the path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaudeProblem {
    /// Older than `minimum` (`2.1.319`), the oldest accepted.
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
