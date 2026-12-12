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
//! - **The answer** is the person's: `{ decision: "confirmed" | "declined", reason? }`
//!   ([`ConfirmAskAnswer`]). A card with `typeToConfirm` takes **Confirm** only with exactly
//!   that text typed. A Stop, or the call ending first, answers `declined` with the reason
//!   [`STOPPED`].
//! - **Time.** The host pauses the 120 s clock of that tool call while the question waits; the
//!   wait itself has no cap.
//!
//! The host and the engine meet on a [`ConfirmDesk`].

use super::call_desk::{CallDesk, DeskAnswer, DeskQuestion};
use super::names::PluginId;
use crate::card_text::is_one_line;
use crate::confirm::{
    ACTION_MAX, ConfirmDecision, ConfirmPlugin, ConfirmSource, ConfirmWhy, ConfirmationData,
    ConfirmationOutcome, DETAILS_MAX,
};
use crate::ids::{ConversationId, WorkspaceSlug};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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
        Ok(Self {
            action,
            target,
            details: raw.details,
            warnings,
            type_to_confirm: raw.type_to_confirm,
        })
    }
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

/// The answer to a [`CONFIRM_ASK`]: `{ decision, reason? }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmAskAnswer {
    /// What the person decided.
    pub decision: ConfirmAskDecision,
    /// The person's reason for a decline, or [`STOPPED`] when nobody answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl ConfirmAskAnswer {
    /// Declined for `reason`.
    pub fn declined(reason: &str) -> Self {
        Self {
            decision: ConfirmAskDecision::Declined,
            reason: Some(reason.to_owned()),
        }
    }

    /// The answer the card's `outcome` gives.
    pub fn of(outcome: &ConfirmationOutcome) -> Self {
        match outcome.decision {
            ConfirmDecision::Confirmed | ConfirmDecision::AlwaysAllowed => Self {
                decision: ConfirmAskDecision::Confirmed,
                reason: None,
            },
            ConfirmDecision::Declined => Self {
                decision: ConfirmAskDecision::Declined,
                reason: outcome.reason.clone(),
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
