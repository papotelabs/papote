//! An agent's look in its file: the optional `icon` and `color` of its front matter, which the
//! shell draws the agent's avatar with. Without them the shell derives both from the agent's
//! name (`shell/src/ui/brand/agentLook.ts`), so either may be left out on its own.
//!
//! **Purely cosmetic, so a bad value never stops a file from loading.** It is dropped and
//! listed in [`super::AgentEntry::ignored_values`] with the field and the values accepted, as a
//! bare model id is in [`super::AgentEntry::ignored_model`]: the agent runs, and wears the look
//! derived from its name. A Claude Code file's own `color` (`blue`) is such a value.

use super::AgentProblem;
use crate::plugin::names::{MAX_ICON_NAME, is_lucide_name};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ts_rs::TS;

/// The colourings an agent file may name: a plugin mark's
/// ([`crate::workspace_avatar::AvatarColouring`]) but Papote's own, which only the Assistant
/// wears, and the neutral grey of an agent with no field. On the wire it is the word an agent
/// file writes (`sage`), a subset of the shell's `AgentColouring`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AgentColor {
    /// Fig.
    Fig,
    /// Lagoon.
    Lagoon,
    /// Sage.
    Sage,
    /// Iris.
    Iris,
    /// Honey.
    Honey,
    /// The grey of an agent with no field.
    Neutral,
}

/// Each colour by the word an agent file writes.
const COLORS: [(&str, AgentColor); 6] = [
    ("fig", AgentColor::Fig),
    ("lagoon", AgentColor::Lagoon),
    ("sage", AgentColor::Sage),
    ("iris", AgentColor::Iris),
    ("honey", AgentColor::Honey),
    ("neutral", AgentColor::Neutral),
];

/// The words a message lists as accepted.
const COLOR_WORDS: &str = "fig, lagoon, sage, iris, honey or neutral";

/// The `icon` and `color` a file sets, and the values of them it gave that were dropped.
#[derive(Debug, Default)]
pub(super) struct Look {
    /// A Lucide icon name of the right shape.
    pub icon: Option<String>,
    /// One of [`AgentColor`].
    pub color: Option<AgentColor>,
    /// One problem per field dropped, `icon` first.
    pub ignored: Vec<AgentProblem>,
}

/// Reads `icon` and `color` from a file's front matter. Absent, `null` or blank is none.
pub(super) fn look(fields: &Map<String, Value>) -> Look {
    let mut out = Look::default();
    match text(fields, "icon") {
        Ok(None) => {}
        Ok(Some(icon)) if is_lucide_name(icon) => out.icon = Some(icon.to_owned()),
        written => out.ignored.push(bad_icon(written.ok().flatten())),
    }
    match text(fields, "color") {
        Ok(None) => {}
        Ok(Some(word)) => match COLORS.iter().find(|(w, _)| *w == word) {
            Some((_, color)) => out.color = Some(*color),
            None => out.ignored.push(bad_color(Some(word))),
        },
        Err(()) => out.ignored.push(bad_color(None)),
    }
    out
}

/// The trimmed text of `field`: `None` when absent, `null` or blank, `Err` when not text.
fn text<'a>(fields: &'a Map<String, Value>, field: &str) -> Result<Option<&'a str>, ()> {
    match fields.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.trim()).filter(|s| !s.is_empty())),
        Some(_) => Err(()),
    }
}

/// Why `icon` was dropped; `written` is `None` when it was not text.
fn bad_icon(written: Option<&str>) -> AgentProblem {
    let what = written.map_or("“icon” is not text, so it".to_owned(), |w| {
        format!("“icon: {w}”")
    });
    AgentProblem::field(
        "icon",
        format!(
            "{what} is ignored: write a Lucide icon name, lowercase letters or digits in words joined by - (settings, layout-dashboard), at most {MAX_ICON_NAME} characters."
        ),
    )
}

/// Why `color` was dropped; `written` is `None` when it was not text.
fn bad_color(written: Option<&str>) -> AgentProblem {
    let message = match written {
        Some("papote") => format!(
            "“color: papote” is ignored: Papote's own colouring is the Assistant's. Write {COLOR_WORDS}."
        ),
        Some(w) => format!("“color: {w}” is ignored: write {COLOR_WORDS}."),
        None => format!("“color” is not text, so it is ignored: write {COLOR_WORDS}."),
    };
    AgentProblem::field("color", message)
}

/// Why the Assistant's `field` (`icon` or `color`), set by its override, was dropped.
pub(super) fn assistant_ignores(field: &str) -> AgentProblem {
    AgentProblem::field(
        field,
        format!("“{field}” is ignored: the Assistant always wears Papote's own mark."),
    )
}

#[cfg(test)]
#[path = "look_tests.rs"]
mod tests;
