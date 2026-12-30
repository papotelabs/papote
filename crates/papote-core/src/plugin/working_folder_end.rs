//! The end actions of `conversation.workingFolder`: the core asks the plugin that made a
//! conversation's folder what ending it with one of its declared actions would do
//! (`<handler>.endPlan`, read-only) and then to do it (`<handler>.end`); the core alone then
//! ends the conversation (wiki: Core slot handlers, End actions).
//!
//! What a plugin answers is data, checked here against the bounds the wiki gives: a shape that
//! does not fit or a list over its bound is a failure; texts are cut. What the person sends as
//! `options` is checked too, before any plugin sees it.

use super::added::Found;
pub use super::end_link::EndLink;
use super::end_link::link_of;
use super::names::PluginId;
use super::slots::EndAction;
use super::working_folder::{Filler, cut, filler_of, reason_of};
use super::{PluginError, PluginHost};
use crate::ids::{ConversationId, WorkspaceSlug};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::time::Duration;
use ts_rs::TS;

/// How long `<handler>.end` may take: a merge or a push of a big branch is slow. `endPlan`
/// runs under the host's handler timeout (15 s).
pub const END_TIMEOUT: Duration = Duration::from_secs(120);

/// Longest `summary` of a plan, in characters; longer is cut.
const MAX_SUMMARY: usize = 4_000;
/// Most warnings of a plan or of an end.
pub(super) const MAX_WARNINGS: usize = 5;
/// Longest warning, in characters; longer is cut.
pub(super) const MAX_WARNING: usize = 300;
/// Most blockers of a plan.
const MAX_BLOCKERS: usize = 20;
/// Most option fields of a plan, and most values the person sends.
const MAX_OPTIONS: usize = 6;
/// Most choices of a `choice` field.
const MAX_CHOICES: usize = 20;
/// Longest title of an option or a choice, in characters; longer is cut.
const MAX_OPTION_TITLE: usize = 80;
/// Longest text value of an option, in characters: room for a commit message. Longer from a
/// plugin is cut; longer from the person is refused.
const MAX_OPTION_TEXT: usize = 20_000;
/// Longest `message` of an end or a blocker, in characters; longer is cut.
const MAX_MESSAGE: usize = 500;

/// What `<handler>.endPlan` answered: what ending with an action would do, for the dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EndPlan {
    /// Markdown, at most 4,000 characters: what will happen and what is lost. Drawn by the
    /// shell's own renderer, no raw HTML.
    pub summary: String,
    /// At most 5 lines of at most 300 characters.
    pub warnings: Vec<String>,
    /// At most 20. While there is one, the dialog's button is disabled.
    pub blockers: Vec<EndBlocker>,
    /// At most 6 fields the dialog draws, in order.
    pub options: Vec<EndOption>,
    /// Whether the action loses work (a commit no other ref holds, an uncommitted file). `false`
    /// shows the action's `safeTitle` without the danger tone; absent: unknown, its own title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub loses: Option<bool>,
}

/// Why an end action cannot run now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EndBlocker {
    /// `[a-z-]{1,32}`.
    pub reason: String,
    /// At most 500 characters.
    pub message: String,
}

/// A field of the end dialog, with its current value (the filler's default or what the person
/// set).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct EndOption {
    /// The key of its value in `options`: a letter, then letters, digits, `-` or `_`, at most 32.
    pub id: String,
    /// The field's label, one line.
    pub title: String,
    /// How it is drawn.
    pub kind: EndOptionKind,
    /// A string for `choice` (one of `choices`), `text` and `multiline`; a boolean for `check`.
    #[ts(type = "string | boolean")]
    pub value: Value,
    /// A `check` that must be ticked, or a text that may not be empty, before the button works.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub required: bool,
    /// The choices of a `choice` field (1 to 20); empty for the other kinds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<EndChoice>>", optional)]
    pub choices: Vec<EndChoice>,
}

/// How an [`EndOption`] is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum EndOptionKind {
    /// One of `choices`.
    Choice,
    /// One line of text.
    Text,
    /// Several lines of text (a commit message).
    Multiline,
    /// A tick ("I understand").
    Check,
}

/// One choice of a `choice` field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EndChoice {
    /// Its value.
    pub id: String,
    /// Its words.
    pub title: String,
}

/// What `<handler>.end` did when it succeeded.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EndDone {
    /// The folder is gone: the core clears the conversation's saved folder.
    pub removed: bool,
    /// For a toast, at most 500 characters.
    pub message: Option<String>,
    /// At most 5 lines of at most 300 characters.
    pub warnings: Vec<String>,
    /// A link to what the action made (a pull request), checked; one out of shape is dropped.
    pub link: Option<EndLink>,
}

/// Why `<handler>.end` did nothing the core can end on: the plugin refused, failed, timed out
/// or answered out of shape. The conversation is unchanged. `data` of the `-32002` error of
/// `conversation.end`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct EndRefusal {
    /// The plugin's `[a-z-]{1,32}` (`conflicts`, `remove-failed`…), or the core's `timeout` or
    /// `failed`.
    pub reason: String,
    /// At most 500 characters, shown as text.
    pub message: String,
}

/// The filler that made a folder (`plugin`, saved with the conversation) when it still fills
/// the slot and declares `action`; `None` otherwise.
pub fn end_filler(plugin: &PluginId, found: &Found, action: &str) -> Option<Filler> {
    let declared = found
        .get(plugin.as_str())?
        .contribute
        .working_folder
        .first()?
        .end
        .iter()
        .any(|a: &EndAction| a.id == action);
    declared.then(|| filler_of(plugin, found)).flatten()
}

/// The person's `options`, checked: absent or `null` is none; else an object of at most
/// [`MAX_OPTIONS`] values keyed by option ids, each a string of at most [`MAX_OPTION_TEXT`]
/// characters or a boolean.
pub fn check_options(options: Option<&Value>) -> Result<Map<String, Value>, String> {
    let map = match options {
        None | Some(Value::Null) => return Ok(Map::new()),
        Some(Value::Object(map)) => map,
        Some(_) => return Err("`options` must be an object".into()),
    };
    if map.len() > MAX_OPTIONS {
        return Err(format!("`options`: at most {MAX_OPTIONS} values"));
    }
    for (id, value) in map {
        if !is_option_id(id) {
            return Err(format!("`options`: {id:?} is not an option id"));
        }
        match value {
            Value::Bool(_) => {}
            Value::String(s) if s.chars().count() <= MAX_OPTION_TEXT => {}
            Value::String(_) => {
                return Err(format!(
                    "`options`: {id:?} is longer than {MAX_OPTION_TEXT} characters"
                ));
            }
            _ => return Err(format!("`options`: {id:?} must be a string or a boolean")),
        }
    }
    Ok(map.clone())
}

/// The call's params: the saved `path`, the action and the options.
fn params(
    conversation: &ConversationId,
    path: &str,
    action: &str,
    options: &Map<String, Value>,
) -> Value {
    json!({ "conversation": conversation, "path": path, "action": action, "options": options })
}

/// Asks `filler` what ending `conversation`, whose folder is `path`, with `action` would do.
/// Changes nothing. An answer out of shape is a [`PluginError::Protocol`].
pub async fn end_plan(
    host: &dyn PluginHost,
    workspace: &WorkspaceSlug,
    filler: &Filler,
    conversation: &ConversationId,
    path: &str,
    action: &str,
    options: &Map<String, Value>,
) -> Result<EndPlan, PluginError> {
    let answer = host
        .call_handler(
            workspace,
            filler.plugin.as_str(),
            &filler.method("endPlan"),
            params(conversation, path, action, options),
        )
        .await?;
    plan_of(&answer).map_err(|e| PluginError::Protocol(format!("{}: {e}", filler.plugin)))
}

/// Asks `filler` to end `conversation`, whose folder is `path`, with `action`, under
/// [`END_TIMEOUT`]. A refusal, a failure or an answer out of shape is an [`EndRefusal`].
pub async fn end(
    host: &dyn PluginHost,
    workspace: &WorkspaceSlug,
    filler: &Filler,
    conversation: &ConversationId,
    path: &str,
    action: &str,
    options: &Map<String, Value>,
) -> Result<EndDone, EndRefusal> {
    let answer = host
        .call_end_handler(
            conversation,
            workspace,
            filler.plugin.as_str(),
            &filler.method("end"),
            params(conversation, path, action, options),
            END_TIMEOUT,
        )
        .await
        .map_err(|e| failure_of(&e))?;
    done_of(&answer).map_err(|e| EndRefusal {
        reason: "failed".into(),
        message: cut(
            &format!("{} answered out of shape: {e}", filler.plugin),
            MAX_MESSAGE,
        ),
    })?
}

/// A failed `end` call. After a timeout nothing is known: the call may never have started (queued
/// behind a busy plugin) or may have done part of the action.
fn failure_of(e: &PluginError) -> EndRefusal {
    match e {
        PluginError::Timeout(_) => EndRefusal {
            reason: "timeout".into(),
            message: format!(
                "The plugin did not answer within {} s; whether anything changed is unknown. Check the folder before trying again.",
                END_TIMEOUT.as_secs()
            ),
        },
        other => EndRefusal {
            reason: "failed".into(),
            message: reason_of(other),
        },
    }
}

/// The checked answer of `end`: `Ok(Ok(done))`, `Ok(Err(refusal))` for `ok: false`, or the
/// fault of a shape that does not fit.
fn done_of(answer: &Value) -> Result<Result<EndDone, EndRefusal>, String> {
    match answer.get("ok") {
        Some(Value::Bool(true)) => {
            let Some(Value::Bool(removed)) = answer.get("removed") else {
                return Err("`removed` must be a boolean".into());
            };
            Ok(Ok(EndDone {
                removed: *removed,
                message: optional_text(answer, "message", MAX_MESSAGE)?,
                warnings: warnings(answer)?,
                link: link_of(answer),
            }))
        }
        Some(Value::Bool(false)) => {
            let reason = text(answer, "reason")?;
            if !is_reason(&reason) {
                return Err(format!("{reason:?} is not a reason ([a-z-]{{1,32}})"));
            }
            Ok(Err(EndRefusal {
                reason,
                message: cut(&text(answer, "message")?, MAX_MESSAGE),
            }))
        }
        _ => Err("`ok` must be a boolean".into()),
    }
}

/// The checked answer of `endPlan`.
pub fn plan_of(answer: &Value) -> Result<EndPlan, String> {
    let blockers = list(answer, "blockers", MAX_BLOCKERS)?
        .iter()
        .map(|b| {
            let reason = text(b, "reason")?;
            if !is_reason(&reason) {
                return Err(format!(
                    "blocker {reason:?} is not a reason ([a-z-]{{1,32}})"
                ));
            }
            Ok(EndBlocker {
                reason,
                message: cut(&text(b, "message")?, MAX_MESSAGE),
            })
        })
        .collect::<Result<_, String>>()?;
    let options: Vec<EndOption> = list(answer, "options", MAX_OPTIONS)?
        .iter()
        .map(option_of)
        .collect::<Result<_, String>>()?;
    let mut ids = std::collections::BTreeSet::new();
    if let Some(twice) = options.iter().find(|o| !ids.insert(o.id.as_str())) {
        return Err(format!("option {:?} appears twice", twice.id));
    }
    Ok(EndPlan {
        summary: cut(&text(answer, "summary")?, MAX_SUMMARY),
        warnings: warnings(answer)?,
        blockers,
        options,
        loses: match answer.get("loses") {
            None | Some(Value::Null) => None,
            Some(Value::Bool(b)) => Some(*b),
            Some(_) => return Err("`loses` must be a boolean".into()),
        },
    })
}

/// The person's checked `options` against `plan`'s fields: each key is one of the plan's option
/// ids, a `check` takes a boolean, a `choice` one of its choices, `text` and `multiline` a
/// string.
pub fn check_against_plan(plan: &EndPlan, options: &Map<String, Value>) -> Result<(), String> {
    for (id, value) in options {
        let Some(field) = plan.options.iter().find(|o| &o.id == id) else {
            return Err(format!("`options`: {id:?} is not a field of the plan"));
        };
        let fits = match (field.kind, value) {
            (EndOptionKind::Check, Value::Bool(_)) => true,
            (EndOptionKind::Choice, Value::String(v)) => field.choices.iter().any(|c| &c.id == v),
            (EndOptionKind::Text | EndOptionKind::Multiline, Value::String(_)) => true,
            _ => false,
        };
        if !fits {
            return Err(format!("`options`: {id:?} does not fit its field"));
        }
    }
    Ok(())
}

/// One checked option field: its value fits its kind, a choice's value is one of its choices.
fn option_of(o: &Value) -> Result<EndOption, String> {
    let id = text(o, "id")?;
    if !is_option_id(&id) {
        return Err(format!("{id:?} is not an option id"));
    }
    let kind: EndOptionKind = serde_json::from_value(o.get("kind").cloned().unwrap_or_default())
        .map_err(|_| format!("option {id:?}: `kind` is not choice, text, multiline or check"))?;
    let title = one_line(&text(o, "title")?, MAX_OPTION_TITLE);
    let required = match o.get("required") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(format!("option {id:?}: `required` must be a boolean")),
    };
    let choices: Vec<EndChoice> = match kind {
        EndOptionKind::Choice => {
            let list = list(o, "choices", MAX_CHOICES)?;
            if list.is_empty() {
                return Err(format!("option {id:?}: a choice needs `choices`"));
            }
            list.iter()
                .map(|c| {
                    Ok(EndChoice {
                        id: text(c, "id")?,
                        title: one_line(&text(c, "title")?, MAX_OPTION_TITLE),
                    })
                })
                .collect::<Result<_, String>>()?
        }
        _ => Vec::new(),
    };
    let value = match (kind, o.get("value")) {
        (EndOptionKind::Check, Some(Value::Bool(b))) => Value::Bool(*b),
        (EndOptionKind::Choice, Some(Value::String(v))) if choices.iter().any(|c| &c.id == v) => {
            Value::String(v.clone())
        }
        (EndOptionKind::Text | EndOptionKind::Multiline, Some(Value::String(v))) => {
            Value::String(cut(v, MAX_OPTION_TEXT))
        }
        _ => return Err(format!("option {id:?}: `value` does not fit its kind")),
    };
    Ok(EndOption {
        id,
        title,
        kind,
        value,
        required,
        choices,
    })
}

/// `warnings`, absent or a list of at most [`MAX_WARNINGS`] texts, each cut.
fn warnings(answer: &Value) -> Result<Vec<String>, String> {
    list(answer, "warnings", MAX_WARNINGS)?
        .iter()
        .map(|w| match w {
            Value::String(s) => Ok(cut(s, MAX_WARNING)),
            _ => Err("a warning is not text".to_owned()),
        })
        .collect()
}

/// The list at `key`: absent or `null` is empty; more than `max` is refused.
fn list<'a>(v: &'a Value, key: &str, max: usize) -> Result<&'a [Value], String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(&[]),
        Some(Value::Array(items)) if items.len() <= max => Ok(items),
        Some(Value::Array(_)) => Err(format!("`{key}`: at most {max}")),
        Some(_) => Err(format!("`{key}` must be a list")),
    }
}

fn text(v: &Value, key: &str) -> Result<String, String> {
    match v.get(key) {
        Some(Value::String(s)) => Ok(s.clone()),
        _ => Err(format!("`{key}` must be text")),
    }
}

fn optional_text(v: &Value, key: &str, max: usize) -> Result<Option<String>, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Value::String(s)) => Ok(Some(cut(s, max))),
        Some(_) => Err(format!("`{key}` must be text")),
    }
}

/// `text`'s first line, trimmed and cut.
fn one_line(text: &str, max: usize) -> String {
    cut(text.lines().next().unwrap_or("").trim(), max)
}

/// `[a-z-]{1,32}`: a refusal's or a blocker's reason.
fn is_reason(reason: &str) -> bool {
    (1..=32).contains(&reason.len()) && reason.chars().all(|c| c.is_ascii_lowercase() || c == '-')
}

/// A letter, then letters, digits, `-` or `_`, at most 32: an option's id.
fn is_option_id(id: &str) -> bool {
    let mut chars = id.chars();
    id.len() <= 32
        && chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[cfg(test)]
#[path = "working_folder_end_tests.rs"]
mod tests;
