//! `papote.set_conversation_level`: an agent changes which approval level the conversation it
//! works in runs on, so "stop asking me" takes one card and no trip to the PAME panel.
//!
//! The conversation is the one the call belongs to: a called agent (nested) and an agent
//! handed the turn run in the person's conversation, so it is always the one the person sees.
//! The change goes through [`crate::engine::Engine::choose`], as the panel's does: it applies
//! at once, the running turn's next tool call, program, host or grant judged by the new level.
//!
//! The call is judged by the turn's level as [`LEVEL_ACT`] (always large): a Deny refuses it, an
//! Ask holds it on the gate's card, and an Allow applies it at once, unless the new level lets
//! through something the old one asked about ([`LevelMove::widens`]): that asks on every level
//! but one that never asks, so no level that asks at all lets an agent loosen its own
//! conversation's without the person. Planned before anything is shown: an unknown level is
//! refused with the valid ones and shows no card.

use crate::card_text::cut;
use crate::choice::ApprovalMode;
use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData};
pub use crate::level_change::LEVEL_ACT;
use crate::level_change::LevelMove;
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the tool.
pub const SET_CONVERSATION_LEVEL: &str = "papote.set_conversation_level";

/// What the answer says of when the change applies.
pub const EFFECTIVE_FROM: &str = "next act";

/// Description of `papote.set_conversation_level`.
pub const SET_CONVERSATION_LEVEL_DESCRIPTION: &str = "Changes the approval level of the \
person's conversation, the one this call belongs to (a called agent's call changes its \
caller's): `level`, a level's id (`ask-every`, `ask-large`, `important-only`, `never`, or one \
of the person's own, as papote__get_security_settings lists them). It applies at once: this \
turn's next tool call, program, host or grant is judged by the new level. The person confirms on a \
card unless the conversation's level lets the change through; a level that lets more through \
asks, unless the conversation's level never asks. The answer gives `before` and `after` (id and \
name), `effectiveFrom`, `stopsAsking`, `startsAsking`, `nowRefused` and `stillAsks` (what asks \
whatever the new level's rules say, and the new level's own), in plain words; a decline is an error with the person's reason. Use it only \
when the person asked for a level change; for the level new conversations start with, use \
papote__set_agent_defaults.";

/// The `inputSchema` of `papote.set_conversation_level`.
pub fn set_conversation_level_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "level": {
                "type": "string", "minLength": 1,
                "description": "The level's id: ask-every, ask-large, important-only, never, or \
                    one of the person's own."
            }
        },
        "required": ["level"],
        "additionalProperties": false
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    level: String,
}

/// Checks the shape of a call: a well-formed level id. Whether the level exists is the
/// engine's to say ([`crate::engine::Engine::ensure_level`]).
pub fn parse_set(input: &Value) -> Result<ApprovalMode, String> {
    let input: Input =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    ApprovalMode::new(input.level.trim()).map_err(|e| format!("invalid params: {e}"))
}

/// The refusal of a level id no level has, with the valid ones (`id (name)`).
pub fn unknown_level(level: &ApprovalMode, levels: &[(String, String)]) -> String {
    let valid: Vec<String> = levels
        .iter()
        .map(|(id, name)| format!("{id} ({name})"))
        .collect();
    format!(
        "unknown approval level {:?}; the levels: {}",
        level.as_str(),
        valid.join(", ")
    )
}

/// The answer of a call that names the level the conversation already runs on.
pub fn unchanged_text(change: &LevelMove) -> String {
    format!(
        "Nothing to change: this conversation is already on {} ({}).",
        change.after.name, change.after.id
    )
}

/// The line every card and answer ends on: the running turn takes the level at once.
fn turn_line(change: &LevelMove) -> String {
    format!(
        "It applies at once: this turn's next tool call, program, host or grant is judged by \
         {}, not {}.",
        change.after.name, change.before.name
    )
}

/// The gate card's data: the level before → after, then what stops asking, what starts, what
/// still asks, and when it applies.
pub fn confirmation(change: &LevelMove) -> ConfirmationData {
    let mut details = format!(
        "This conversation's approval level: **{}** → **{}**.\n",
        change.before.name, change.after.name
    );
    details.push_str(&change.card_sections());
    details.push_str(&format!("\n{}", turn_line(change)));
    let action = format!(
        "Change this conversation's approval level to {}",
        change.after.name
    );
    let why = if change.widens {
        ConfirmWhy::GrantsReach
    } else {
        ConfirmWhy::ChangesWorkspace
    };
    let mut data =
        ConfirmationData::of(ConfirmSource::Gate, cut(&action, ACTION_MAX), details, why);
    data.tool = Some(SET_CONVERSATION_LEVEL.into());
    data
}

/// The answer of an applied change; `asked`: the person confirmed it on the card.
pub fn changed_text(change: &LevelMove, asked: bool) -> String {
    let mut out = change.json();
    if let Some(map) = out.as_object_mut() {
        map.insert("effectiveFrom".into(), EFFECTIVE_FROM.into());
        map.insert("runningTurn".into(), turn_line(change).into());
        map.insert("asked".into(), asked.into());
    }
    serde_json::to_string_pretty(&out).unwrap_or_default()
}

#[cfg(test)]
#[path = "conversation_level_tool_tests.rs"]
mod tests;
