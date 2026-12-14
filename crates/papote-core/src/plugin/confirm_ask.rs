//! A plugin's own confirmation (wiki: Plugin runtime › Protocol, `confirm.ask`): during one of
//! its tool calls, a plugin asks the person for a go-ahead before an action it will not take
//! without them (dispatching a deploy, resolving a review thread), whatever the agent does and
//! whatever the approval level.
//!
//! - **Who may ask.** Only while the plugin serves a conversation's `tools/call`, which the host
//!   reads from its own table of messages in flight (never from the params), and once at a time
//!   per call: a second ask while one waits is refused ([`ConfirmRefusal::AlreadyAsking`]).
//! - **The card.** The engine raises a `confirmation` card of `source: "plugin"` in that
//!   conversation ([`card_data`]), made visible and cut as every confirmation card is
//!   ([`crate::card_text::shown`]). It is always shown: no approval level, rule or agent tool
//!   answers it. The turn shows *needs you* while it waits.
//! - **Choices.** A plugin may list 2 to 4 `choices` (`{ id, title, icon?, danger? }`): the card
//!   draws one button each in place of **Confirm**, and **Cancel** for **Decline**. A choice
//!   naming an end action of the plugin's working folder opens the end dialog, whose
//!   `conversation.end` answers the card with the pick and the dialog's options; the plugin's
//!   waiting tool then does the action itself, and the conversation ends when that turn
//!   completes (`engine/end.rs`).
//! - **The answer** is the person's: `{ decision: "confirmed" | "declined", choice?, options?,
//!   reason? }` ([`ConfirmAskAnswer`]). A card with `typeToConfirm` takes **Confirm** only with
//!   exactly that text typed. A Stop, or the call ending first, answers `declined` with the
//!   reason [`STOPPED`]; a cancelled end dialog, with [`CANCELLED`].
//! - **Time.** The host pauses the 120 s clock of that tool call while the question waits; the
//!   wait itself has no cap.
//!
//! The host and the engine meet on a [`ConfirmDesk`].

use super::call_desk::{CallDesk, DeskAnswer, DeskQuestion};
use super::names::PluginId;
use super::working_folder_end::{EndPlan, plan_of};
use crate::card_text::is_one_line;
use crate::confirm::{
    ACTION_MAX, ConfirmDecision, ConfirmPlugin, ConfirmSource, ConfirmWhy, ConfirmationData,
    ConfirmationOutcome, DETAILS_MAX, PluginChoice,
};
use crate::ids::{ConversationId, WorkspaceSlug};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The prefix of the `confirm.*` requests a plugin sends the core.
pub const CONFIRM_PREFIX: &str = "confirm.";
/// Asks the person: params [`ConfirmAskParams`], answer [`ConfirmAskAnswer`].
pub const CONFIRM_ASK: &str = "confirm.ask";
/// Most characters of `target`.
pub const TARGET_MAX: usize = 200;
/// Most `warnings`.
pub const WARNINGS_MAX: usize = 5;
/// Most characters of one warning.
pub const WARNING_MAX: usize = 300;
/// Most characters of `typeToConfirm`.
pub const TYPE_TO_CONFIRM_MAX: usize = 100;
/// The reason of the decline a plugin is answered when nobody answered: the turn was stopped,
/// or the tool call ended before the person did.
pub const STOPPED: &str = "stopped";
/// The reason of the decline the shell answers when the person cancels the end dialog a choice
/// opened, as **Cancel** on the card does.
pub const CANCELLED: &str = "cancelled";
/// Fewest `choices`, when there are any.
pub const CHOICES_MIN: usize = 2;
/// Most `choices`.
pub const CHOICES_MAX: usize = 4;
/// Most characters of a choice's `title`.
pub const CHOICE_TITLE_MAX: usize = 40;
/// Most characters of a choice's `id`.
pub const CHOICE_ID_MAX: usize = 32;

/// Where a plugin's `confirm.ask` waits for the turn whose tool call it serves.
pub type ConfirmDesk = CallDesk<PluginConfirmAsk, ConfirmAskAnswer>;

/// Why a `confirm.ask` was not put to the person.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfirmRefusal {
    /// The params are not the request's (`-32602`).
    #[error("{0}")]
    Invalid(String),
    /// Not asked while serving a conversation's tool call: a view's handler call, a timer, an
    /// id that is not a tool call in flight (`-32001`).
    #[error(
        "no conversation is calling: confirm.ask is answered only while the plugin serves a \
         conversation's tool call"
    )]
    NoCaller,
    /// Another `confirm.ask` of the same tool call still waits for the person (`-32001`).
    #[error(
        "confirm.ask already waits for the person during this tool call: ask again once it is \
         answered"
    )]
    AlreadyAsking,
    /// The core could not ask (no engine listens, the server stopping) (`-32001`).
    #[error("{0}")]
    Unavailable(String),
    /// The tool call is an unattended run's: nobody is there to answer (`-32001`). The plugin
    /// decides what its tool then does.
    #[error("nobody can answer in an unattended run")]
    Unattended,
}

impl ConfirmRefusal {
    /// Whether it is the params' fault: answered `-32602` rather than `-32001`.
    pub fn is_invalid(&self) -> bool {
        matches!(self, Self::Invalid(_))
    }
}

/// The params of [`CONFIRM_ASK`], as the plugin sends them (a native backend's `serving` taken
/// out by the host first).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConfirmAskParams {
    /// What will be done, one line of 1 to [`ACTION_MAX`] visible characters.
    pub action: String,
    /// What it acts on, one line of at most [`TARGET_MAX`] visible characters.
    #[serde(default)]
    pub target: Option<String>,
    /// Markdown, not empty, at most [`DETAILS_MAX`] characters.
    pub details: String,
    /// At most [`WARNINGS_MAX`], each one line of 1 to [`WARNING_MAX`] visible characters.
    #[serde(default)]
    pub warnings: Vec<String>,
    /// The text the person must type before **Confirm**: 1 to [`TYPE_TO_CONFIRM_MAX`] visible
    /// characters, no white space at either end.
    #[serde(default)]
    pub type_to_confirm: Option<String>,
    /// [`CHOICES_MIN`] to [`CHOICES_MAX`] buttons in place of **Confirm**: unique ids
    /// `[a-z][a-z0-9-]{0,31}`, titles one line of 1 to [`CHOICE_TITLE_MAX`] visible
    /// characters, icons as a manifest's. Not with `typeToConfirm`.
    #[serde(default)]
    pub choices: Option<Vec<PluginChoice>>,
    /// With `choices` only: the end plan of a choice naming an end action, by choice id, each
    /// checked and cut as the filler's `endPlan` answer is. Every key is one of the choices.
    #[serde(default, deserialize_with = "de_plans")]
    pub plans: Option<BTreeMap<String, EndPlan>>,
}

/// `plans` read, each plan checked as the filler's `endPlan` answer is.
fn de_plans<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<BTreeMap<String, EndPlan>>, D::Error> {
    let raw = Option::<BTreeMap<String, Value>>::deserialize(d)?;
    raw.map(|plans| {
        plans
            .into_iter()
            .map(|(id, plan)| {
                plan_of(&plan)
                    .map(|p| (id.clone(), p))
                    .map_err(|e| serde::de::Error::custom(format!("plans.{id}: {e}")))
            })
            .collect()
    })
    .transpose()
}

fn invalid(text: String) -> ConfirmRefusal {
    ConfirmRefusal::Invalid(format!("{CONFIRM_ASK}: {text}"))
}

/// `text` trimmed, checked as one line of 1 to `max` visible characters.
fn one_line(name: &str, text: &str, max: usize) -> Result<String, ConfirmRefusal> {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > max || !is_one_line(text) {
        return Err(invalid(format!(
            "{name} must be one line of 1 to {max} visible characters"
        )));
    }
    Ok(text.to_owned())
}

impl ConfirmAskParams {
    /// Reads and checks `params`.
    ///
    /// # Errors
    /// [`ConfirmRefusal::Invalid`] saying which field is wrong.
    pub fn parse(params: &Value) -> Result<Self, ConfirmRefusal> {
        let raw: Self =
            serde_json::from_value(params.clone()).map_err(|e| invalid(e.to_string()))?;
        let action = one_line("action", &raw.action, ACTION_MAX)?;
        let target = match &raw.target {
            Some(t) => Some(one_line("target", t, TARGET_MAX)?),
            None => None,
        };
        if raw.details.trim().is_empty() {
            return Err(invalid("details is empty".into()));
        }
        if raw.details.chars().count() > DETAILS_MAX {
            return Err(invalid(format!("details is over {DETAILS_MAX} characters")));
        }
        if raw.warnings.len() > WARNINGS_MAX {
            return Err(invalid(format!("at most {WARNINGS_MAX} warnings")));
        }
        let warnings = raw
            .warnings
            .iter()
            .map(|w| one_line("each warning", w, WARNING_MAX))
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(typed) = &raw.type_to_confirm
            && (typed.trim() != typed
                || typed.is_empty()
                || typed.chars().count() > TYPE_TO_CONFIRM_MAX
                || !is_one_line(typed))
        {
            return Err(invalid(format!(
                "typeToConfirm must be 1 to {TYPE_TO_CONFIRM_MAX} visible characters, with no \
                 white space at either end"
            )));
        }
        let choices = match &raw.choices {
            None => None,
            Some(_) if raw.type_to_confirm.is_some() => {
                return Err(invalid(
                    "typeToConfirm and choices do not go together".into(),
                ));
            }
            Some(choices) => Some(check_choices(choices)?),
        };
        if let Some(plans) = &raw.plans {
            let Some(choices) = &choices else {
                return Err(invalid("plans needs choices".into()));
            };
            if let Some(id) = plans
                .keys()
                .find(|id| !choices.iter().any(|c| &c.id == *id))
            {
                return Err(invalid(format!("plans.{id} is not one of the choices")));
            }
        }
        Ok(Self {
            action,
            target,
            details: raw.details,
            warnings,
            type_to_confirm: raw.type_to_confirm,
            choices,
            plans: raw.plans,
        })
    }

    /// The ids of its `choices`, none without.
    pub fn choice_ids(&self) -> impl Iterator<Item = &str> {
        self.choices.iter().flatten().map(|c| c.id.as_str())
    }
}

/// `choices` checked: their number, unique well-formed ids, titles trimmed, icons.
fn check_choices(choices: &[PluginChoice]) -> Result<Vec<PluginChoice>, ConfirmRefusal> {
    if !(CHOICES_MIN..=CHOICES_MAX).contains(&choices.len()) {
        return Err(invalid(format!(
            "choices must list {CHOICES_MIN} to {CHOICES_MAX} choices"
        )));
    }
    let mut checked: Vec<PluginChoice> = Vec::with_capacity(choices.len());
    for choice in choices {
        if !is_choice_id(&choice.id) {
            return Err(invalid(format!(
                "choice id {:?} must be [a-z][a-z0-9-]{{0,{}}}",
                choice.id,
                CHOICE_ID_MAX - 1
            )));
        }
        if checked.iter().any(|c| c.id == choice.id) {
            return Err(invalid(format!(
                "choice id {:?} is listed twice",
                choice.id
            )));
        }
        let title = one_line("a choice's title", &choice.title, CHOICE_TITLE_MAX)?;
        if let Some(icon) = &choice.icon
            && !is_lucide_name(icon)
        {
            return Err(invalid(format!(
                "icon {icon:?} must be a Lucide icon name (a-z, 0-9 and -)"
            )));
        }
        checked.push(PluginChoice {
            title,
            ..choice.clone()
        });
    }
    Ok(checked)
}

/// Whether `icon` is a Lucide name: 1 to 64 of `a-z`, `0-9` and `-`. A plugin's own `.svg` is
/// not taken: the card is the core's, drawn without the plugin's files.
fn is_lucide_name(icon: &str) -> bool {
    (1..=64).contains(&icon.len())
        && icon
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Whether `id` is `[a-z][a-z0-9-]{0,31}`.
fn is_choice_id(id: &str) -> bool {
    let mut chars = id.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && id.len() <= CHOICE_ID_MAX
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A plugin's `confirm.ask`, as the host passes it to the engine: who asks, for which
/// conversation, and what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginConfirmAsk {
    /// The plugin's workspace.
    pub workspace: WorkspaceSlug,
    /// The plugin.
    pub plugin: PluginId,
    /// Its name, from its manifest, for the card.
    pub plugin_name: String,
    /// The conversation whose tool call the plugin serves, as the host read it.
    pub conversation: ConversationId,
    /// What it asks.
    pub params: ConfirmAskParams,
}

impl DeskQuestion for PluginConfirmAsk {
    fn conversation(&self) -> &ConversationId {
        &self.conversation
    }

    fn plugin(&self) -> &PluginId {
        &self.plugin
    }
}

/// What the person decided, as the plugin is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConfirmAskDecision {
    /// Go ahead.
    Confirmed,
    /// Do not.
    Declined,
}

/// The answer to a [`CONFIRM_ASK`]: `{ decision, choice?, options?, reason? }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmAskAnswer {
    /// What the person decided.
    pub decision: ConfirmAskDecision,
    /// Confirmed on a card with `choices`: the `id` of the choice picked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<String>,
    /// With `choice`, when the person picked it through a dialog (the end dialog of an end
    /// action): the dialog's values by option id, strings or booleans, checked as
    /// `conversation.end` checks them. Absent when none were sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<Map<String, Value>>,
    /// The person's reason for a decline ([`CANCELLED`] for a cancelled end dialog), or
    /// [`STOPPED`] when nobody answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Nobody could be asked: the call is an unattended run's. Never on the wire: the host
    /// refuses the request instead of answering it ([`ConfirmRefusal::Unattended`]).
    #[serde(skip)]
    pub unattended: bool,
}

impl ConfirmAskAnswer {
    /// Declined for `reason`.
    pub fn declined(reason: &str) -> Self {
        Self {
            decision: ConfirmAskDecision::Declined,
            choice: None,
            options: None,
            reason: Some(reason.to_owned()),
            unattended: false,
        }
    }

    /// Not asked: the plugin serves an unattended run, where nobody can answer.
    pub fn unattended() -> Self {
        Self {
            unattended: true,
            ..Self::declined(crate::automation::unattended::NOBODY_ANSWERS)
        }
    }

    /// The answer the card's `outcome` gives, with the dialog's `options` on a confirm.
    pub fn of(outcome: &ConfirmationOutcome, options: Option<Map<String, Value>>) -> Self {
        match outcome.decision {
            ConfirmDecision::Confirmed | ConfirmDecision::AlwaysAllowed => Self {
                decision: ConfirmAskDecision::Confirmed,
                choice: outcome.pick.clone(),
                options,
                reason: None,
                unattended: false,
            },
            ConfirmDecision::Declined => Self {
                decision: ConfirmAskDecision::Declined,
                choice: None,
                options: None,
                reason: outcome.reason.clone(),
                unattended: false,
            },
        }
    }
}

impl DeskAnswer for ConfirmAskAnswer {
    /// Nobody answered: the turn was stopped, or the call ended first.
    fn abandoned() -> Self {
        Self::declined(STOPPED)
    }
}

/// The `confirmation` card a [`PluginConfirmAsk`] raises: `source: "plugin"`, the plugin named,
/// `why: hard-to-undo` (the careful tone: a plugin asks only for what it will not do without
/// the person).
pub fn card_data(ask: &PluginConfirmAsk) -> ConfirmationData {
    let p = &ask.params;
    ConfirmationData {
        plugin: Some(ConfirmPlugin {
            id: ask.plugin.to_string(),
            name: ask.plugin_name.clone(),
        }),
        target: p.target.clone(),
        warnings: p.warnings.clone(),
        type_to_confirm: p.type_to_confirm.clone(),
        choices: p.choices.clone().unwrap_or_default(),
        plans: p.plans.clone(),
        ..ConfirmationData::of(
            ConfirmSource::Plugin,
            p.action.clone(),
            p.details.clone(),
            ConfirmWhy::HardToUndo,
        )
    }
}

/// The card's plain text: `Confirmation asked by <plugin name>: <action> (<target>)`.
pub fn fallback(ask: &PluginConfirmAsk) -> String {
    let p = &ask.params;
    let target = p
        .target
        .as_deref()
        .map(|t| format!(" ({t})"))
        .unwrap_or_default();
    format!(
        "Confirmation asked by {}: {}{target}",
        ask.plugin_name, p.action
    )
}

/// Whether a **Confirm** of a card asking `type_to_confirm` carries the text typed exactly.
pub fn typed_matches(type_to_confirm: Option<&str>, typed: Option<&str>) -> bool {
    match type_to_confirm {
        None => true,
        Some(wanted) => typed == Some(wanted),
    }
}

#[cfg(test)]
#[path = "confirm_ask_tests.rs"]
mod tests;
