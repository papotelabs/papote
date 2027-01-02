//! Settings › Providers & models: what Detect found, the order that picks the default of new
//! conversations, and the rows the page lists (wiki: Providers › Settings › Providers &
//! models). Pure: the server runs the checks and keeps the saved default; this orders the
//! answers and words them. No key is ever held here: only whether one is set.

mod codex;
mod decide;
mod problem;
mod view;

pub use codex::CodexCheck;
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
    /// (claude.ai)`, `claude 2.1.200 at <path>: is older than 2.1.358`, or `not found`.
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

/// Where Detect found the Anthropic API key, in the order the provider uses it: the secret
/// `secret:anthropic/apiKey` first, then `ANTHROPIC_API_KEY`. Never the key itself, and the
/// stored one is not decrypted to say so (only the store's names are read). Serialized
/// lowercase (`"stored"`, `"env"`, `"locked"`, `"missing"`): a plugin reads it in
/// `anthropic.status` ([`crate::plugin::anthropic_status`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum ApiKeyFound {
    /// Neither the secret nor the variable holds one.
    #[default]
    Missing,
    /// Saved in Papote's secret store.
    Stored,
    /// `ANTHROPIC_API_KEY` is set and not blank (and no secret is saved, or the store is
    /// locked: the variable is what a turn uses then).
    Env,
    /// The secret store is locked and the variable is not set: unknown until it is unlocked.
    Locked,
}

impl ApiKeyFound {
    /// A turn has a key to send (not checked with the provider).
    pub fn is_set(self) -> bool {
        matches!(self, Self::Stored | Self::Env)
    }
}

/// What a Detect learned of the Anthropic API key from the API itself (a models list, the
/// same call the Anthropic plugin's tab reads "Key refused" from).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ApiKeyCheck {
    /// Not asked: no key, or the call did not settle it (no network, a timeout, a `5xx`). The
    /// key counts as usable.
    #[default]
    NotChecked,
    /// The API answered the models list: the key works.
    Accepted,
    /// The API refused the key (`401`/`403`, or an error typed authentication or permission),
    /// in its words, which hold no key. The provider is then not usable.
    Refused(String),
}

/// What the check of `gemini` found: where it is and how it is signed in. Nothing is run:
/// the CLI has no command that says whether it is signed in, so the sign-in is read from
/// the environment and from the presence of its cached Google sign-in (never its content).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GeminiCheck {
    /// The `gemini` found; `None` when none was.
    pub path: Option<PathBuf>,
    /// How it is signed in (`GEMINI_API_KEY`, `Vertex AI`, `Google account`); `None` when
    /// nothing says it is.
    pub sign_in: Option<String>,
}

impl GeminiCheck {
    /// Papote can run a turn on it now.
    pub fn usable(&self) -> bool {
        self.path.is_some() && self.sign_in.is_some()
    }

    /// Why it is not usable, for the shell; `None` when it is.
    pub fn problem_kind(&self) -> Option<ProviderProblem> {
        match (&self.path, &self.sign_in) {
            (None, _) => Some(ProviderProblem::NotFound),
            (Some(_), None) => Some(ProviderProblem::NotSignedIn),
            (Some(_), Some(_)) => None,
        }
    }

    /// The one line the log and the page say: `gemini at <path>, signed in (Google
    /// account)`, `gemini at <path>: not signed in`, or `not found`.
    pub fn line(&self) -> String {
        match (&self.path, &self.sign_in) {
            (None, _) => "not found".to_owned(),
            (Some(path), Some(method)) => {
                format!("gemini at {}, signed in ({method})", path.display())
            }
            (Some(path), None) => format!("gemini at {}: not signed in", path.display()),
        }
    }
}

/// What one Detect found. Never a key: only whether each variable is set and not blank.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Detection {
    /// The check of `claude`.
    pub claude: ClaudeCheck,
    /// The check of `gemini`.
    pub gemini: GeminiCheck,
    /// Where the Anthropic API key is (the place only: [`Self::anthropic_check`] says whether the
    /// API accepts it).
    pub anthropic_key: ApiKeyFound,
    /// What the API said of that key at this Detect.
    pub anthropic_check: ApiKeyCheck,
    /// OpenAI's key and model list.
    pub openai: KeyedCheck,
    /// The model names Ollama reported at `127.0.0.1:11434`; `None` when nothing answered.
    pub ollama: Option<Vec<String>>,
    /// The check of `codex`.
    pub codex: CodexCheck,
    /// Mistral's key and model list.
    pub mistral: KeyedCheck,
    /// Mammouth's key and model list.
    pub mammouth: KeyedCheck,
}

impl Detection {
    /// The check of a key-based provider on an OpenAI-compatible API; `None` for the others.
    pub fn keyed(&self, provider: Picked) -> Option<&KeyedCheck> {
        match provider {
            Picked::OpenAi => Some(&self.openai),
            Picked::Mistral => Some(&self.mistral),
            Picked::Mammouth => Some(&self.mammouth),
            Picked::Anthropic
            | Picked::ClaudeCode
            | Picked::Codex
            | Picked::GeminiCli
            | Picked::Ollama
            | Picked::Demo => None,
        }
    }

    /// Papote can run a turn on the Anthropic API: a key was found and the API did not refuse it
    /// (a key not checked, or whose check failed otherwise, counts as usable).
    pub fn anthropic_usable(&self) -> bool {
        self.anthropic_key.is_set() && !matches!(self.anthropic_check, ApiKeyCheck::Refused(_))
    }

    /// Papote can run a turn on Ollama: it answered with at least one model.
    pub fn ollama_usable(&self) -> bool {
        self.ollama
            .as_ref()
            .is_some_and(|models| !models.is_empty())
    }

    /// This detection with what `fresh` found of `provider` alone, every other provider as it
    /// was: a check of one provider, applied over the last whole Detect. The demo has nothing to
    /// check, so it changes nothing.
    pub fn with_one(&self, provider: Picked, fresh: &Detection) -> Detection {
        let mut out = self.clone();
        match provider {
            Picked::Anthropic => {
                out.anthropic_key = fresh.anthropic_key;
                out.anthropic_check = fresh.anthropic_check.clone();
            }
            Picked::ClaudeCode => out.claude = fresh.claude.clone(),
            Picked::Codex => out.codex = fresh.codex.clone(),
            Picked::GeminiCli => out.gemini = fresh.gemini.clone(),
            Picked::OpenAi => out.openai = fresh.openai.clone(),
            Picked::Mistral => out.mistral = fresh.mistral.clone(),
            Picked::Mammouth => out.mammouth = fresh.mammouth.clone(),
            Picked::Ollama => out.ollama = fresh.ollama.clone(),
            Picked::Demo => {}
        }
        out
    }
}

/// Sent to every window after the provider list changed (a Detect, a provider checked again
/// alone, a default chosen), with the whole [`ProvidersView`] after the change: each window
/// lists its model choices again, and Settings › Providers shows the new rows, with no reload.
pub const PROVIDERS_CHANGED: &str = "providers.changed";

/// Where a key-based provider's key was found at a Detect: its environment variable first,
/// then its plugin's secret in Papote's secret store. Never the key itself. Kebab-case on the
/// wire (`provider.status`'s `key.found`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum KeyFound {
    /// Neither in its environment variable nor in its plugin's secret.
    #[default]
    None,
    /// In its environment variable, set and not blank.
    Env,
    /// In its plugin's secret (`secret:<provider id>/apiKey`).
    Secret,
    /// Not in its environment variable, and the secret store is locked: whether a key is saved
    /// there is not known until the person unlocks it and presses Detect.
    Locked,
}

impl KeyFound {
    /// A key was found: the provider can run a turn (the key is not checked).
    pub fn is_set(self) -> bool {
        matches!(self, KeyFound::Env | KeyFound::Secret)
    }
}

/// What a Detect found of one key-based provider (OpenAI, Mistral, Mammouth).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeyedCheck {
    /// Where its key was found.
    pub key: KeyFound,
    /// The models its API listed that can run a conversation (its own filter applied), when a
    /// key was found and the list came; `None` otherwise, and its built-in list is offered.
    pub listed: Option<Vec<ModelOption>>,
    /// Why its model list could not be read, in words that hold no key; `None` when it was
    /// read, or not asked (no key).
    pub list_failed: Option<String>,
    /// Its API refused the key found when listing the models (`401`/`403`, or an error it
    /// types as authentication or permission); `list_failed` holds its words. The provider is
    /// then not usable ([`Self::usable`]) and its row says [`ProviderProblem::BadKey`]. Any other
    /// listing failure leaves this `false`.
    pub key_refused: bool,
}

impl KeyedCheck {
    /// Papote can run a turn on it: a key was found and its API did not refuse it (a key whose
    /// listing failed otherwise, or was not checked, counts as usable).
    pub fn usable(&self) -> bool {
        self.key.is_set() && !self.key_refused
    }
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
    /// Papote runs it, but something is missing (no key, a key its API refused, `claude` not
    /// found, not signed in, too old).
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
    /// The names a provider that is found but not supported yet reported, as plain text. Empty
    /// now: Ollama's models are in `models`.
    pub detected_models: Vec<String>,
    /// It runs new conversations.
    pub is_default: bool,
    /// Why it is the default ([`crate::choice::ProviderOption::reason`]); on the default only.
    pub default_reason: Option<String>,
    /// Why it is not usable, so the shell can pick its advice without reading `detail`;
    /// `null` when available, and always for the demo and the unsupported rows.
    pub problem: Option<ProviderProblem>,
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

#[cfg(test)]
mod keyed_tests;

#[cfg(test)]
mod ollama_tests;

#[cfg(test)]
mod with_one_tests;
