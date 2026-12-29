//! Which **agent, provider, model and effort** (PAME) run a conversation, and what the header
//! chip may offer for them (wiki: Agent protocol, "Which model runs an agent").
//!
//! The conversation's choice is the most specific step of "conversation › agent default ›
//! agent file › general default › launch default" ([`crate::agent_default`]). A change
//! is checked against [`ChoiceOptions`] (pure; the engine builds them from its providers), so a
//! conversation never names a provider that is not configured nor a model its provider does not
//! offer. Saved conversations may still name one that went away since (a provider no longer
//! configured): the turn then fails, it is not rewritten.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Papote's own agent, first in every list and the one a conversation runs when none is named.
pub const ASSISTANT: &str = "assistant";

/// How much work the model puts into an answer. Mapped per provider; a model that takes no
/// effort ignores it (its [`ModelOption::takes_effort`] is `false`). Absent on a conversation:
/// the provider's default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Effort {
    /// Fewest tokens.
    Low,
    /// Balanced.
    Medium,
    /// As many tokens as the task needs.
    High,
    /// No limit on spending.
    Max,
}

impl Effort {
    /// Its wire name (`low`).
    pub fn as_str(self) -> &'static str {
        match self {
            Effort::Low => "low",
            Effort::Medium => "medium",
            Effort::High => "high",
            Effort::Max => "max",
        }
    }
}

/// The approval level of a conversation (wiki: Permissions and approval levels › 4), by its id:
/// chosen per conversation in the PAME panel, saved with it, and taken at once by a turn
/// running then, from its next gate decision ([`crate::choice_switch`]). The id of a built-in level is the id of the fixed mode it replaces
/// (`ask-every`, `ask-large`, `important-only`, `never`), so a conversation saved before levels
/// reads as the same level. An id no level has any more (a deleted custom level) is read as the
/// default, [`ApprovalMode::ImportantOnly`], where the level is looked up
/// ([`crate::approval_levels`]).
///
/// The name stays that of the fixed modes it grew from: the four are the associated constants.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, TS)]
#[ts(export, type = "string")]
pub struct ApprovalMode(std::borrow::Cow<'static, str>);

impl Serialize for ApprovalMode {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

/// The most characters of a level's id.
pub const LEVEL_ID_MAX: usize = 64;

/// Why a text is not a level id.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0:?} is not a level id: lower case letters, digits, `-` and `_`, at most {LEVEL_ID_MAX}")]
pub struct LevelIdError(String);

#[allow(non_upper_case_globals)] // the names of the fixed modes these replace
impl ApprovalMode {
    /// Asks before everything.
    pub const AskEvery: Self = Self(std::borrow::Cow::Borrowed("ask-every"));
    /// Asks before a shell or an interpreter, and before the most important acts.
    pub const AskLarge: Self = Self(std::borrow::Cow::Borrowed("ask-large"));
    /// Asks only before the most important acts: adding a large permission to a plugin, adding
    /// a large tool and deleting a workspace (the locked rows), a host of a command no rule
    /// names, and the person's own cards. The default.
    pub const ImportantOnly: Self = Self(std::borrow::Cow::Borrowed("important-only"));
    /// Never asks: only a deny refuses.
    pub const Never: Self = Self(std::borrow::Cow::Borrowed("never"));

    /// The level with id `id`, which must be well formed (it may name no level).
    ///
    /// # Errors
    /// [`LevelIdError`] when it is empty, too long, or has a character other than a lower case
    /// letter, a digit, `-` or `_`.
    pub fn new(id: &str) -> Result<Self, LevelIdError> {
        let ok = !id.is_empty()
            && id.len() <= LEVEL_ID_MAX
            && id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'));
        if ok {
            Ok(Self(std::borrow::Cow::Owned(id.to_owned())))
        } else {
            Err(LevelIdError(id.to_owned()))
        }
    }

    /// The id as written.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for ApprovalMode {
    fn default() -> Self {
        Self::ImportantOnly
    }
}

impl std::fmt::Display for ApprovalMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for ApprovalMode {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::new(&text).map_err(serde::de::Error::custom)
    }
}

/// A model a provider offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
#[non_exhaustive]
pub struct ModelOption {
    /// Its id at the provider (`claude-sonnet-5-5`).
    pub id: String,
    /// Its display name (`Sonnet 5.5`); its id when the provider has none for it.
    pub label: String,
    /// Whether it takes an effort; when not, the chip greys the Effort section and a chosen
    /// effort is not sent.
    pub takes_effort: bool,
    /// Whether it reads images: when not, the composer refuses to attach one, and an image
    /// already in the history reaches it as a line of text saying it was not sent.
    pub takes_images: bool,
    /// The effort the model runs at when a conversation or agent sets none (`effort: null`),
    /// so the shell shows that level rather than "default". `null` only when the model takes
    /// no effort or its provider does not say what it uses. The provider's adapter is its one
    /// source: one that always sends an effort sends this one.
    #[serde(default)]
    pub default_effort: Option<Effort>,
}

/// What kind of provider runs a conversation, so the shell can say it (wiki: Claude Code
/// provider › What the person sees).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ProviderKind {
    /// A model API on Papote's own loop (Anthropic).
    #[default]
    Api,
    /// An outside agent that runs the whole turn (Claude Code): its costs are estimates, and
    /// Papote's compaction does not apply.
    OutsideAgent,
    /// The local stand-in: no model is called, it echoes.
    Demo,
}

/// A configured provider and its models.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderOption {
    /// Its id (`anthropic`).
    pub id: String,
    /// Its display name (`Anthropic`).
    pub label: String,
    /// Its kind: the shell announces the demo and writes "est." beside an outside agent's cost.
    pub kind: ProviderKind,
    /// Why it is the default provider, as the app logged it (`ANTHROPIC_API_KEY is set`,
    /// `claude 2.1.319 at …, signed in (claude.ai)`); `null` on the others.
    pub reason: Option<String>,
    /// The model a conversation gets when it moves to this provider without naming one; one
    /// of `models`.
    pub default_model: String,
    /// Its models, never empty.
    pub models: Vec<ModelOption>,
    /// Papote's default model of each tier the provider names itself
    /// ([`crate::provider::Provider::tier_defaults`]), for one whose ids carry no `haiku`,
    /// `sonnet` or `opus` (Mistral's). Not sent to the shell: `providers.tiers` says each
    /// tier's default as `suggested`.
    #[serde(skip)]
    #[ts(skip)]
    pub tier_defaults: std::collections::BTreeMap<crate::agent_file::Tier, String>,
}

/// An agent that can run a conversation here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentOption {
    /// Its name, as stored on the conversation (`assistant`).
    pub name: String,
    /// Its display name, for the person only (`Assistant`, `TypeScript debugger` for
    /// `typescript.debugger`): an agent is addressed by its name. No two agents of one list
    /// share one: a colliding label gets its source or its name as a hint, "Rust debugger
    /// (workspace)".
    pub label: String,
}

/// What the chip's panel offers. The first provider is the default one, never absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ChoiceOptions {
    /// The agents available (outside a workspace: the Assistant only).
    pub agents: Vec<AgentOption>,
    /// The configured providers, the default first.
    pub providers: Vec<ProviderOption>,
}

/// The four values on a conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    /// The agent's name.
    pub agent: String,
    /// The provider's id.
    pub provider: String,
    /// The model at that provider.
    pub model: String,
    /// The effort; `None`: the provider's default.
    pub effort: Option<Effort>,
    /// When commands ask first (not part of PAME, but chosen in the same panel and applied
    /// the same way).
    pub approval_mode: ApprovalMode,
    /// Whether the person set the provider or model themselves (not resolved from a default,
    /// an agent file or the launch default). Switching agent then keeps them.
    pub model_chosen: bool,
    /// Whether the person set the effort themselves; same meaning as `model_chosen`.
    pub effort_chosen: bool,
}

impl Choice {
    /// Records which of the person's own `patch` names a provider, a model or an effort. Only
    /// a person's patch goes through it, never one derived from a default or an agent file:
    /// that is how a resolved value is told from a chosen one. An effort set back to `null`
    /// (the provider's default) is no longer a choice.
    pub fn mark_chosen(&mut self, patch: &ChoicePatch) {
        if patch.provider.is_some() || patch.model.is_some() {
            self.model_chosen = true;
        }
        if let Some(effort) = patch.effort {
            self.effort_chosen = effort.is_some();
        }
    }
}

/// A partial change of a conversation's [`Choice`]: absent fields keep their value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ChoicePatch {
    /// An agent of [`ChoiceOptions::agents`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub agent: Option<String>,
    /// A configured provider. Alone, it keeps the model if that provider offers it, else
    /// takes the provider's default model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub provider: Option<String>,
    /// A model of the provider (the new one when `provider` is given too).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
    /// The effort; `null` goes back to the provider's default.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        with = "crate::present"
    )]
    #[ts(optional, as = "Option<Option<Effort>>")]
    pub effort: Option<Option<Effort>>,
    /// The approval level, by its id: one of Papote's four (`ask-every`, `ask-large`,
    /// `important-only`, the default of a new conversation, `never`) or one of the person's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub approval_mode: Option<ApprovalMode>,
}

/// A change names something not available here. The text is for the person.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ChoiceError {
    /// No such agent here.
    #[error("unknown agent {agent:?}; available: {available}")]
    UnknownAgent {
        /// The name asked for.
        agent: String,
        /// The names available, comma-separated.
        available: String,
    },
    /// The provider is not configured.
    #[error("provider {provider:?} is not configured; configured: {available}")]
    UnknownProvider {
        /// The id asked for.
        provider: String,
        /// The ids configured, comma-separated.
        available: String,
    },
    /// A default names a model without its provider.
    #[error("a default model needs its provider")]
    ModelWithoutProvider,
    /// No provider is configured at all.
    #[error("no provider is configured")]
    NoProvider,
    /// The provider does not offer the model.
    #[error("provider {provider:?} has no model {model:?}; its models: {available}")]
    UnknownModel {
        /// The provider.
        provider: String,
        /// The model asked for.
        model: String,
        /// Its models, comma-separated.
        available: String,
    },
}

impl ModelOption {
    /// A model with its id and display name. It takes no effort, reads no image and has no
    /// default effort; the `with_*` setters change that. Build every `ModelOption` through this
    /// (the struct is `non_exhaustive`), so a new field never breaks a provider crate.
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            takes_effort: false,
            takes_images: false,
            default_effort: None,
        }
    }

    /// Sets whether the model takes an effort.
    #[must_use]
    pub fn with_takes_effort(mut self, takes_effort: bool) -> Self {
        self.takes_effort = takes_effort;
        self
    }

    /// Sets whether the model reads images.
    #[must_use]
    pub fn with_takes_images(mut self, takes_images: bool) -> Self {
        self.takes_images = takes_images;
        self
    }

    /// Sets the effort the model runs at when none is set.
    #[must_use]
    pub fn with_default_effort(mut self, default_effort: Option<Effort>) -> Self {
        self.default_effort = default_effort;
        self
    }

    /// A model with no display name of its own: its label is its id. It reads no image, and
    /// its default effort is unknown.
    pub fn unnamed(id: impl Into<String>, takes_effort: bool) -> Self {
        let id = id.into();
        Self {
            label: id.clone(),
            id,
            takes_effort,
            takes_images: false,
            default_effort: None,
        }
    }
}

impl ChoiceOptions {
    /// A provider by id.
    pub fn provider(&self, id: &str) -> Option<&ProviderOption> {
        self.providers.iter().find(|p| p.id == id)
    }

    /// Whether `model` at `provider` takes an effort; `false` for one not offered.
    pub fn takes_effort(&self, provider: &str, model: &str) -> bool {
        self.provider(provider)
            .and_then(|p| p.models.iter().find(|m| m.id == model))
            .is_some_and(|m| m.takes_effort)
    }

    /// Whether `model` at `provider` reads images; `false` for one not offered, so an image
    /// is never sent to a model nobody said could read it.
    pub fn takes_images(&self, provider: &str, model: &str) -> bool {
        self.provider(provider)
            .and_then(|p| p.models.iter().find(|m| m.id == model))
            .is_some_and(|m| m.takes_images)
    }

    /// The choice of a new conversation: the Assistant, the default provider and its default
    /// model, the provider's effort. `None` when no provider is configured.
    pub fn default_choice(&self) -> Option<Choice> {
        let p = self.providers.first()?;
        Some(Choice {
            agent: ASSISTANT.to_owned(),
            provider: p.id.clone(),
            model: p.default_model.clone(),
            effort: None,
            approval_mode: ApprovalMode::default(),
            model_chosen: false,
            effort_chosen: false,
        })
    }

    /// `current` changed by `patch`, every named value checked against these options.
    /// Values the patch leaves alone are not checked: a conversation keeps running on what it
    /// had even after it went away.
    pub fn apply(&self, current: &Choice, patch: &ChoicePatch) -> Result<Choice, ChoiceError> {
        let mut next = current.clone();
        if let Some(agent) = &patch.agent {
            if !self.agents.iter().any(|a| &a.name == agent) {
                return Err(ChoiceError::UnknownAgent {
                    agent: agent.clone(),
                    available: join(self.agents.iter().map(|a| a.name.as_str())),
                });
            }
            next.agent = agent.clone();
        }
        if let Some(id) = &patch.provider {
            let provider = self
                .provider(id)
                .ok_or_else(|| ChoiceError::UnknownProvider {
                    provider: id.clone(),
                    available: join(self.providers.iter().map(|p| p.id.as_str())),
                })?;
            if !provider.models.iter().any(|m| m.id == next.model) {
                next.model = provider.default_model.clone();
            }
            next.provider = id.clone();
        }
        if let Some(model) = &patch.model {
            let offered = self
                .provider(&next.provider)
                .map(|p| p.models.as_slice())
                .unwrap_or_default();
            if !offered.iter().any(|m| &m.id == model) {
                return Err(ChoiceError::UnknownModel {
                    provider: next.provider.clone(),
                    model: model.clone(),
                    available: join(offered.iter().map(|m| m.id.as_str())),
                });
            }
            next.model = model.clone();
        }
        if let Some(effort) = patch.effort {
            next.effort = effort;
        }
        if let Some(mode) = &patch.approval_mode {
            next.approval_mode = mode.clone();
        }
        Ok(next)
    }
}

fn join<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let list: Vec<&str> = names.collect();
    if list.is_empty() {
        "none".to_owned()
    } else {
        list.join(", ")
    }
}

#[cfg(test)]
#[path = "choice_tests.rs"]
mod tests;
