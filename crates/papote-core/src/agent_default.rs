//! Settings › Agents: each agent's default provider, model, effort and approval mode in one workspace (wiki:
//! Agent protocol, "Which model runs an agent" and "Settings › Agents").
//!
//! A new conversation's choice is resolved in the order **conversation › agent › file ›
//! general › launch**: the conversation's own choice ([`ChoicePatch`]), then the agent's
//! default for the workspace ([`AgentDefault`]), then its file's `model` and `effort`
//! ([`crate::agent_file::AgentEntry::file_choice`]; a tier is mapped on the provider the other
//! steps leave, [`crate::tiers`]), then the workspace's general default (the same
//! [`AgentDefault`], for every agent), then the launch default (`--provider`/
//! `--model`, the first provider and its default model). Each step overrides the next field by
//! field. Outside a workspace there are no defaults: the launch default applies. A file's
//! value or a default that names something not available (a provider not configured, a model
//! not offered) is skipped whole. The approval mode follows agent default › general default ›
//! `important-only`.
//!
//! A default is the person's own, kept in SQLite, never in workspace files. It is checked
//! against the [`ChoiceOptions`] when set; one that names something gone since (a provider no
//! longer configured) is skipped whole at resolution, never rewritten.

use crate::agent_file::{FileChoice, Tier};
use crate::choice::{ApprovalMode, Choice, ChoiceError, ChoiceOptions, ChoicePatch, Effort};
use crate::tiers::{TierTable, TierUse};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One agent's default in one workspace. Each field absent: that value comes from the next
/// step (the agent's file, the workspace's general default, then the launch default). Never
/// empty when stored: setting an empty one clears it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AgentDefault {
    /// A configured provider. Alone, the agent keeps the model the steps below chose when this
    /// provider offers it, else runs on the provider's default model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub provider: Option<String>,
    /// A model of `provider`, which must then be given too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
    /// The effort; absent: the provider's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub effort: Option<Effort>,
    /// When a new conversation's commands ask first; absent: `important-only`. Applied even when
    /// the provider or model it is stored with is no longer available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub approval_mode: Option<ApprovalMode>,
}

impl AgentDefault {
    /// Whether it sets nothing (then it is the same as no default).
    pub fn is_empty(&self) -> bool {
        self.provider.is_none()
            && self.model.is_none()
            && self.effort.is_none()
            && self.approval_mode.is_none()
    }

    /// The change it makes to the step below it.
    fn patch(&self) -> ChoicePatch {
        ChoicePatch {
            agent: None,
            provider: self.provider.clone(),
            model: self.model.clone(),
            effort: self.effort.map(Some),
            approval_mode: self.approval_mode.clone(),
        }
    }
}

/// What an agent runs on when a conversation starts without a choice of its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ResolvedChoice {
    /// The provider's id.
    pub provider: String,
    /// The model at that provider.
    pub model: String,
    /// The effort; `null`: the provider's default.
    pub effort: Option<Effort>,
}

/// One row of Settings › Agents for a workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AgentDefaultView {
    /// The agent's name (`assistant`).
    pub name: String,
    /// Its display name (`Assistant`).
    pub label: String,
    /// Its default in this workspace; `null`: none set.
    pub default: Option<AgentDefault>,
    /// What a new conversation of this agent here runs on now, without a choice of its own.
    pub resolved: ResolvedChoice,
    /// The default names a provider or model no longer available, so `resolved` skips it.
    pub default_unavailable: bool,
    /// How the agent file's tier was mapped for `resolved`, so the page can warn when it is
    /// unmapped on that provider (`used` is another tier, or none). Absent when the file
    /// names no tier, or a default's model replaces it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tier: Option<TierUse>,
    /// The tier the agent's file asks for, whatever `resolved` made of it: a new conversation
    /// moved to another provider without a model still runs it there
    /// ([`ChoiceOptions::resolve_new`]), a default naming a model notwithstanding. Absent when
    /// the file names none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub file_tier: Option<Tier>,
}

/// A workspace's general agent default as `settings.generalAgentDefault` answers it: the four
/// fields of an [`AgentDefault`] (each absent when not set), and whether it is skipped.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct GeneralAgentDefaultView {
    /// The default as saved, at the top level of the view (an empty one when none is).
    #[serde(flatten)]
    pub default: AgentDefault,
    /// It names a provider or model no longer available, so new conversations skip it (its
    /// approval mode still applies).
    pub unavailable: bool,
}

/// What [`ChoiceOptions::resolve_default`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    /// What the agent runs on.
    pub choice: Choice,
    /// The Settings default was skipped: it names a provider or model no longer available.
    pub default_unavailable: bool,
    /// The workspace's general default was skipped: it names a provider or model no longer
    /// available.
    pub general_unavailable: bool,
    /// How the file's tier was mapped, when it applied.
    pub tier: Option<TierUse>,
    /// The file names an exact provider or model that is not available here, so it was skipped
    /// whole (and no Settings default replaced it anyway).
    pub file_skipped: bool,
}

impl ChoiceOptions {
    /// `default` checked for `agent`: the agent must be available, the provider configured, a
    /// model offered by that provider (and given only with it).
    pub fn check_default(&self, agent: &str, default: &AgentDefault) -> Result<(), ChoiceError> {
        if default.model.is_some() && default.provider.is_none() {
            return Err(ChoiceError::ModelWithoutProvider);
        }
        let base = self.launch_choice(agent).ok_or(ChoiceError::NoProvider)?;
        let agent_patch = ChoicePatch {
            agent: Some(agent.to_owned()),
            ..Default::default()
        };
        self.apply(&base, &agent_patch)?;
        self.apply(&base, &default.patch()).map(|_| ())
    }

    /// `default` checked as a workspace's general default: the provider configured, a model
    /// offered by it (and given only with it). It names no agent.
    pub fn check_general_default(&self, default: &AgentDefault) -> Result<(), ChoiceError> {
        if default.model.is_some() && default.provider.is_none() {
            return Err(ChoiceError::ModelWithoutProvider);
        }
        let base = self
            .launch_choice(crate::choice::ASSISTANT)
            .ok_or(ChoiceError::NoProvider)?;
        self.apply(&base, &default.patch()).map(|_| ())
    }

    /// What `agent` runs on with `default` over its file over the launch default, whether
    /// `default` had to be skipped because it names something no longer available, and how the
    /// file's tier was applied. `None` when no provider is configured. `agent` is taken as
    /// given (not checked). `file`'s exact model is skipped whole when not available here; its
    /// tier is mapped on the provider the steps leave, through `tiers`, unless the default
    /// names a model (wiki: Providers › Tiers).
    ///
    /// `general` is the workspace's general default, between the file and the launch default:
    /// it is applied first (on the launch default), so the file and `default` override it field
    /// by field. One that names something not available is skipped whole
    /// ([`Resolved::general_unavailable`]); its approval mode still holds.
    pub fn resolve_default(
        &self,
        agent: &str,
        file: &FileChoice,
        default: Option<&AgentDefault>,
        general: Option<&AgentDefault>,
        tiers: &TierTable,
    ) -> Option<Resolved> {
        let launch = self.launch_choice(agent)?;
        let (launch, general_unavailable) = match general {
            None => (launch, false),
            Some(g) if g.model.is_some() && g.provider.is_none() => (launch, true),
            Some(g) => match self.apply(&launch, &g.patch()) {
                Ok(choice) => (choice, false),
                Err(_) => (launch, true),
            },
        };
        let applied = self.apply(&launch, &file.patch);
        let file_skipped =
            applied.is_err() && (file.patch.model.is_some() || file.patch.provider.is_some());
        let base = applied.unwrap_or(launch);
        let (mut choice, default_unavailable, default_model) = match default {
            None => (base, false, false),
            Some(d) if d.model.is_some() && d.provider.is_none() => (base, true, false),
            Some(d) => match self.apply(&base, &d.patch()) {
                Ok(choice) => (choice, false, d.model.is_some()),
                Err(_) => (base, true, false),
            },
        };
        let tier = file
            .tier
            .filter(|_| !default_model)
            .map(|asked| self.apply_tier(&mut choice, asked, tiers));
        // The approval mode names nothing that can go away: it holds even when the rest is skipped.
        // The agent's default first, then the general one, then `important-only`.
        if let Some(mode) = default
            .and_then(|d| d.approval_mode.clone())
            .or_else(|| general.and_then(|g| g.approval_mode.clone()))
        {
            choice.approval_mode = mode;
        }
        Some(Resolved {
            choice,
            default_unavailable,
            general_unavailable,
            tier,
            // A Settings default that names a model replaces the file's on purpose.
            file_skipped: file_skipped && !default_model,
        })
    }

    /// The choice of a new conversation: `patch` over `agent_default` over `file` over the
    /// workspace's `general` default over the launch default. `agent` is the agent `patch` names, or the Assistant; `agent_default` is
    /// that agent's default in the conversation's workspace (none outside one), `file` its
    /// file's model and effort. The patch is checked; a default or file value gone stale is
    /// skipped. A patch that moves to another provider without naming a model gets the file's
    /// tier mapped there, when it is.
    pub fn resolve_new(
        &self,
        file: &FileChoice,
        agent_default: Option<&AgentDefault>,
        general: Option<&AgentDefault>,
        patch: &ChoicePatch,
        tiers: &TierTable,
    ) -> Result<Choice, ChoiceError> {
        let agent = patch.agent.as_deref().unwrap_or(crate::choice::ASSISTANT);
        let base = self
            .resolve_default(agent, file, agent_default, general, tiers)
            .ok_or(ChoiceError::NoProvider)?
            .choice;
        let mut applied = patch.clone();
        if let (Some(tier), Some(provider), None) = (file.tier, &patch.provider, &patch.model)
            && *provider != base.provider
        {
            // A mapping that names a model the provider no longer offers is left out, as
            // `apply_tier` does: the provider's own model runs rather than the call failing.
            applied.model = tiers
                .provider(provider)
                .resolve(tier)
                .filter(|(_, model)| self.offers(provider, model))
                .map(|(_, model)| model.to_owned());
        }
        let mut choice = self.apply(&base, &applied)?;
        choice.mark_chosen(patch);
        Ok(choice)
    }

    /// Sets `choice`'s model to what `asked` maps to on its provider, the nearest mapped tier
    /// standing in; leaves it when none is mapped there (or the model is no longer offered).
    fn apply_tier(&self, choice: &mut Choice, asked: Tier, tiers: &TierTable) -> TierUse {
        let map = tiers.provider(&choice.provider);
        let used = match map.resolve(asked) {
            Some((used, model)) if self.offers(&choice.provider, model) => {
                choice.model = model.to_owned();
                Some(used)
            }
            _ => None,
        };
        TierUse {
            asked,
            provider: choice.provider.clone(),
            used,
        }
    }

    /// Whether `provider` is configured and offers `model`.
    fn offers(&self, provider: &str, model: &str) -> bool {
        self.provider(provider)
            .is_some_and(|p| p.models.iter().any(|m| m.id == model))
    }

    /// The launch default (first provider, its default model, its effort) for `agent`.
    fn launch_choice(&self, agent: &str) -> Option<Choice> {
        let mut choice = self.default_choice()?;
        choice.agent = agent.to_owned();
        Some(choice)
    }
}

impl From<Choice> for ResolvedChoice {
    fn from(c: Choice) -> Self {
        Self {
            provider: c.provider,
            model: c.model,
            effort: c.effort,
        }
    }
}

#[cfg(test)]
#[path = "agent_default_tests.rs"]
mod tests;
