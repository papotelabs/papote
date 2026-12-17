//! Settings › Providers & models: what Detect found, the order that picks the default of new
//! conversations, and the rows the page lists (wiki: Providers › Settings › Providers &
//! models). Pure: the server runs the checks and keeps the saved default; this orders the
//! answers and words them. No key is ever held here: only whether one is set.

mod decide;
mod problem;
mod view;

pub use decide::{Decision, SAVED_REASON, can_be_default, decide};
pub use problem::{ClaudeProblem, ProviderProblem};
pub use view::{Listing, view};

use crate::agent_file::Tier;
use crate::choice::{ModelOption, ProviderKind};
use crate::provider_pick::Picked;
use crate::store::StoreError;
use crate::tiers::SavedTier;
use crate::time::Timestamp;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ts_rs::TS;

/// What the check of `claude` found, its parts kept apart so the page can name the path
/// even when `claude` is not usable. Usable when found, with a sign-in and no problem.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClaudeCheck {
    /// The `claude` found; `None` when none was.
    pub path: Option<PathBuf>,
    /// Its version (`2.1.319`), once `--version` answered with one.
    pub version: Option<String>,
    /// The sign-in method `auth status` reported (`claude.ai`), when signed in.
    pub sign_in: Option<String>,
    /// What stopped the check of the `claude` found (too old, not signed in, a run that
    /// failed); its words have no path. `None` when nothing is wrong, or none was found.
    pub problem: Option<ClaudeProblem>,
    /// The plan name, `subscriptionType` of `claude auth status` (`max`), when signed in and
    /// said (checked against `claude` 2.1 on 2026-12-10).
    pub subscription: Option<String>,
    /// The account signed in, `email` of `claude auth status`, when signed in and said;
    /// `None` when blank. Shown to the person only, never logged.
    pub email: Option<String>,
    /// The account's organization, `orgName` of `claude auth status`, when signed in and said;
    /// `None` when blank.
    pub org_name: Option<String>,
    /// `CLAUDE_CONFIG_DIR` of the sidecar's environment, which the provider's runs inherit;
    /// `None` when unset or blank. A plugin signing in compares it with the folder it writes.
    pub config_dir: Option<PathBuf>,
}

impl ClaudeCheck {
    /// No `claude` was found.
    pub fn not_found() -> Self {
        Self::default()
    }

    /// Papote can run a turn on it now.
    pub fn usable(&self) -> bool {
        self.path.is_some() && self.sign_in.is_some() && self.problem.is_none()
    }

    /// Why it is not usable, for the shell; `None` when it is. A `claude` found with no
    /// problem and no sign-in counts as not signed in, as [`Self::line`] says.
    pub fn problem_kind(&self) -> Option<ProviderProblem> {
        if self.usable() {
            return None;
        }
        Some(match (&self.path, &self.problem) {
            (None, _) => ProviderProblem::NotFound,
            (Some(_), Some(problem)) => problem.kind(),
            (Some(_), None) => ProviderProblem::NotSignedIn,
        })
    }

    /// The one line the log and the page say: `claude 2.1.319 at <path>, signed in
    /// (claude.ai)`, `claude 2.1.200 at <path>: is older than 2.1.319`, or `not found`.
    pub fn line(&self) -> String {
        let Some(path) = &self.path else {
            return "not found".to_owned();
        };
        let at = match &self.version {
            Some(v) => format!("claude {v} at {}", path.display()),
            None => path.display().to_string(),
        };
        match (&self.problem, &self.sign_in) {
            (None, Some(method)) => format!("{at}, signed in ({method})"),
            (Some(problem), _) => format!("{at}: {problem}"),
            (None, None) => format!("{at}: not signed in"),
        }
    }
}

/// Where an API provider's key would come from: its environment variable, which wins, else a
/// key the person saved in Papote's secret store (`providers.setKey`). Never the key itself,
/// and never checked with the provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct KeyCheck {
    /// The variable (`OPENAI_API_KEY`) is set and not blank: it is the key used.
    pub variable_set: bool,
    /// A key is saved in the secret store; `null` when the store is locked or cannot be read,
    /// so whether one is saved is not known.
    pub saved: Option<bool>,
}

impl KeyCheck {
    /// No variable, no key saved.
    pub const NONE: KeyCheck = KeyCheck {
        variable_set: false,
        saved: Some(false),
    };
    /// The variable is set, no key saved.
    pub const VARIABLE: KeyCheck = KeyCheck {
        variable_set: true,
        saved: Some(false),
    };
    /// No variable, a key saved.
    pub const SAVED: KeyCheck = KeyCheck {
        variable_set: false,
        saved: Some(true),
    };
    /// No variable, and the store is locked.
    pub const LOCKED: KeyCheck = KeyCheck {
        variable_set: false,
        saved: None,
    };

    /// A key is there to send: the variable's or the saved one.
    pub fn usable(self) -> bool {
        self.variable_set || self.saved == Some(true)
    }
}

impl Default for KeyCheck {
    fn default() -> Self {
        Self::NONE
    }
}

/// What one Detect found. Never a key: only whether each variable is set and not blank, and
/// whether a key is saved.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Detection {
    /// The check of `claude`.
    pub claude: ClaudeCheck,
    /// Anthropic's key: `ANTHROPIC_API_KEY` or a key saved.
    pub anthropic_key: KeyCheck,
    /// OpenAI's key: `OPENAI_API_KEY` or a key saved.
    pub openai_key: KeyCheck,
    /// The model names Ollama reported at `127.0.0.1:11434`; `None` when nothing answered.
    pub ollama: Option<Vec<String>>,
    /// The `codex` found (not run); no adapter yet.
    pub codex: Option<PathBuf>,
}

/// What forces the default provider, so the page can say why it cannot choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum ForcedBy {
    /// The environment variable, which the app passes on as `--provider`.
    #[serde(rename = "PAPOTE_PROVIDER")]
    PapoteProvider,
    /// The sidecar's flag, given without the variable (tests and dev).
    #[serde(rename = "--provider")]
    ProviderFlag,
}

/// A forced default: no availability check, and the saved default does not apply.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Force {
    /// The provider forced.
    pub provider: Picked,
    /// What forced it.
    pub by: ForcedBy,
    /// Why, when the caller said (`--provider-reason`); else the force is named.
    pub reason: Option<String>,
}

/// A row's status, in the words the person reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ProviderState {
    /// Papote can run a turn on it now.
    Available,
    /// Papote runs it, but something is missing (no key, `claude` not found, not signed in,
    /// too old).
    NotConfigured,
    /// Found, but Papote has no adapter for it; never selectable.
    NotSupportedYet,
}

/// One provider of the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderStatus {
    /// Its id (`claude-code`), as conversations and `providers.setDefault` name it.
    pub id: String,
    /// Its name on the page (`Claude Code`).
    pub label: String,
    /// API, outside agent or demo.
    pub kind: ProviderKind,
    /// Available, not configured, or detected but not supported yet.
    pub state: ProviderState,
    /// How it was found, one line; never a key, not even part of one.
    pub detail: String,
    /// The chip's models, when the engine offers it; else empty.
    pub models: Vec<ModelOption>,
    /// The names an unsupported provider reported (Ollama's models), as plain text.
    pub detected_models: Vec<String>,
    /// It runs new conversations.
    pub is_default: bool,
    /// Why it is the default ([`crate::choice::ProviderOption::reason`]); on the default only.
    pub default_reason: Option<String>,
    /// Why it is not usable, so the shell can pick its advice without reading `detail`;
    /// `null` when available, and always for the demo and the unsupported rows.
    pub problem: Option<ProviderProblem>,
    /// For a provider that takes an API key (Anthropic, OpenAI): where it comes from, so the
    /// page can offer to save one (`providers.setKey`) or remove the one saved; `null` for the
    /// others.
    pub key: Option<ProviderKeyStatus>,
}

/// The key of an API provider's row: never the key, only where it would come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderKeyStatus {
    /// The environment variable read first (`OPENAI_API_KEY`).
    pub variable: String,
    /// What was found.
    #[serde(flatten)]
    pub check: KeyCheck,
}

/// Settings › Providers & models: the result of `providers.list`, `providers.detect` and
/// `providers.setDefault`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProvidersView {
    /// The rows, the default first.
    pub providers: Vec<ProviderStatus>,
    /// When the last detection ended; `None` until the first one has.
    pub detected_at: Option<Timestamp>,
    /// What forces the default, when something does: **Make default** is then refused.
    pub forced_by: Option<ForcedBy>,
    /// The person's saved default, kept even while it is not available; `None`: automatic.
    pub saved_default: Option<String>,
}

/// Where the person's provider settings are kept: the default provider and the tier mapping
/// ([`crate::tiers`]). Per computer, never in a workspace folder (SQLite in
/// `papote-store-sqlite`). Ids are kept as given, so a provider or model that goes away
/// applies again when it returns.
#[async_trait]
pub trait ProviderDefaultStore: Send + Sync {
    /// The saved default; `None`: automatic.
    async fn provider_default(&self) -> Result<Option<String>, StoreError>;

    /// Saves `provider` as the default; `None` clears it (automatic).
    async fn set_provider_default(&self, provider: Option<String>) -> Result<(), StoreError>;

    /// Every tier the person mapped, on any provider, in no particular order.
    async fn tier_models(&self) -> Result<Vec<SavedTier>, StoreError>;

    /// Maps `tier` to `model` on `provider`; `None` removes the person's choice (Papote's
    /// default applies again).
    async fn set_tier_model(
        &self,
        provider: &str,
        tier: Tier,
        model: Option<String>,
    ) -> Result<(), StoreError>;
}

#[cfg(test)]
mod tests;
