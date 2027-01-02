//! `papote.request_tool` (wiki: Core tools and cards › `papote.request_tool`): an agent asks for
//! one more tool in **this conversation**, from its next step on. The call is the act
//! `tool.add:<tool>`, judged by the conversation's approval level with the act a call of the
//! tool is judged by ([`crate::tool_gate`]: `tool:<tool>` at the tool's size for a plugin's or
//! a link's tool, a core tool's own act): Allow adds it with no card, Ask holds the call on the
//! gate's card, Deny of either refuses it. What the engine checks before that (the tool exists, is not offered, is
//! within the caller's tools, was not removed by the person) is
//! [`crate::engine`]'s; the words are here and in [`crate::permission_outcome::ToolOutcome`].

use crate::confirm::{ACTION_MAX, ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::create_workspace::CREATE_WORKSPACE;
use crate::learn::{PROPOSE_LESSON, READ_INSTRUCTIONS};
use crate::permission_items::{Size, State};
use crate::request_restart::REQUEST_RESTART;
use crate::tool_gate::CallGate;
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the tool.
pub const REQUEST_TOOL: &str = "papote.request_tool";

/// The longest `reason`, in characters.
pub const REASON_MAX: usize = 500;

/// Description of `papote.request_tool`.
pub const REQUEST_TOOL_DESCRIPTION: &str = "Asks for one more tool in this conversation, \
available from your next step: when a tool you need exists in this workspace but you were not \
given it (a call of it answered that it exists but is not available to this conversation). \
`tool` is its dotted name (`papote.read_conversation`, `acme.tool`), never a pattern; `reason` \
says why, and is shown to the person. Your approval level decides: it may add the tool at once, \
ask the person on a card, or refuse. It is refused, with no card, for a tool already offered, \
one the person removed from this conversation, and, for an agent another one called, one its \
caller does not have: only the person adds those. A tool added here is for this conversation \
only; ask only for what the task needs. \
papote.list_prepared, papote.set_prepared and papote.delete_prepared exist for showing, adding, \
changing, splitting, hiding or deleting the person's prepared conversations.";

/// The tools that cannot be requested: they depend on where or how the conversation runs
/// (outside a workspace, the dev loop, a lesson run). `papote.read_conversation` is the one
/// teacher tool that can.
pub const NOT_REQUESTABLE: &[&str] = &[
    CREATE_WORKSPACE,
    REQUEST_RESTART,
    PROPOSE_LESSON,
    READ_INSTRUCTIONS,
];

/// The `inputSchema` of `papote.request_tool`.
pub fn request_tool_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "tool": {
                "type": "string",
                "description": "The tool's dotted name, as an agent file writes it: `papote.read_conversation`, `acme.tool`."
            },
            "reason": { "type": "string", "description": "Why you need it: shown to the person." }
        },
        "required": ["tool", "reason"],
        "additionalProperties": false
    })
}

/// A checked `papote.request_tool` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolRequest {
    /// The tool, dotted.
    pub tool: String,
    /// Why, trimmed, at most [`REASON_MAX`] characters.
    pub reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestInput {
    tool: String,
    reason: String,
}

/// Whether `name` is written as a tool: `<plugin>.<tool>`, lower-case letters, digits, `-` and
/// `_`, no glob.
fn is_tool_name(name: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
    };
    name.split_once('.')
        .is_some_and(|(plugin, tool)| part(plugin) && part(tool))
}

/// Check 1: the call's parameters.
///
/// # Errors
/// `invalid params: …` for another property, a name that is not a tool's (a glob among them)
/// and a reason empty or longer than [`REASON_MAX`].
pub fn parse_request(input: &Value) -> Result<ToolRequest, String> {
    let i: RequestInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let tool = crate::tools::dotted_name(i.tool.trim());
    if tool.contains('*') {
        return Err("invalid params: tool: name one tool, not a pattern".into());
    }
    if !is_tool_name(&tool) {
        return Err(format!(
            "invalid params: tool: {tool:?} is not a tool's name: write it `<plugin>.<tool>`"
        ));
    }
    let reason = i.reason.trim();
    if reason.is_empty() {
        return Err("invalid params: reason: say why you need it".into());
    }
    if reason.chars().count() > REASON_MAX {
        return Err(format!(
            "invalid params: reason: at most {REASON_MAX} characters"
        ));
    }
    Ok(ToolRequest {
        tool,
        reason: reason.to_owned(),
    })
}

/// What the card says of the tool being asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolAbout {
    /// Its description, as its owner wrote it.
    pub description: String,
    /// Whether that is a plugin's or a link's words (wrapped as such on the card).
    pub foreign: bool,
    /// Its size.
    pub size: Size,
    /// What the level does with each call of it ([`crate::engine`]'s `ToolStanding::call`).
    pub call: State,
    /// What judges each call of it.
    pub gate: CallGate,
    /// Whether the agent's file denies it (`disallowedTools`).
    pub denied_by_file: bool,
}

/// The gate's `confirmation` card of a request the level asks about.
pub fn confirmation(request: &ToolRequest, about: &ToolAbout) -> ConfirmationData {
    let action: String = format!("Add {} to this conversation", request.tool)
        .chars()
        .take(ACTION_MAX)
        .collect();
    let what = if about.foreign {
        let quoted: String = about
            .description
            .lines()
            .map(|l| format!("> {l}\n"))
            .collect();
        format!("Its owner describes it, in its own words:\n\n{quoted}")
    } else {
        format!("{}\n", about.description)
    };
    let calls = calls_line(about);
    let file = if about.denied_by_file {
        "\nThe agent's file denies this tool (`disallowedTools`).\n"
    } else {
        ""
    };
    let reason: String = request.reason.lines().map(|l| format!("> {l}\n")).collect();
    let details = format!(
        "`{}` ({} tool). {what}\n{calls}\n{file}\nThe agent gave \
         this reason, in its own words:\n\n{reason}\nIt is added to this conversation only.",
        request.tool, about.size
    );
    ConfirmationData {
        tool: Some(REQUEST_TOOL.to_owned()),
        ..ConfirmationData::of(
            ConfirmSource::Gate,
            action,
            details,
            ConfirmWhy::GrantsReach,
        )
    }
}

/// What the card says the level does with the tool's calls, by the check that runs on them
/// ([`CallGate`]).
fn calls_line(about: &ToolAbout) -> String {
    let at_level = |what: &str| format!("At your approval level {what}.");
    match (about.gate, about.call) {
        (CallGate::None, _) => "Your approval level does not judge its calls.".into(),
        // A level that never asks: no card shows.
        (CallGate::Card | CallGate::AskAct(_), State::Allow) => {
            at_level("each call runs without asking")
        }
        (CallGate::Card, State::Ask) => {
            "Each call asks you on its own card, at every approval level that asks at all.".into()
        }
        (_, State::Deny) => at_level("each call is refused"),
        (CallGate::AskAct(_), _) => {
            "Each call asks you on a card, unless your approval level refuses it.".into()
        }
        (CallGate::Act(_), _) => at_level(&format!(
            "each call is judged by what it does (`{}`)",
            about.gate.act_family().unwrap_or_default()
        )),
        (CallGate::Tool, State::Allow) => at_level("each call runs without asking"),
        (CallGate::Tool, State::Ask) => at_level("each call asks you first"),
    }
}

/// The result of an add.
pub fn added_text(tool: &str, asked: bool) -> String {
    let mut text = format!("Added: {tool}. It is available from your next step.");
    if !asked {
        text.push_str(" (Not asked: your approval level lets this through.)");
    }
    text
}

/// Check 2's answer for a tool already offered.
pub fn already_text(tool: &str) -> String {
    format!("already available: {tool} is offered to this conversation.")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    #[test]
    fn a_request_names_one_tool_and_gives_a_reason() {
        let ok =
            parse_request(&json!({ "tool": "papote__read_conversation", "reason": " check " }))
                .unwrap();
        assert_eq!(ok.tool, "papote.read_conversation");
        assert_eq!(ok.reason, "check");
        for bad in [
            json!({ "tool": "git.*", "reason": "x" }),
            json!({ "tool": "push", "reason": "x" }),
            json!({ "tool": "git.push", "reason": "  " }),
            json!({ "tool": "git.push", "reason": "x".repeat(501) }),
            json!({ "tool": "git.push", "reason": "x", "more": 1 }),
        ] {
            let e = parse_request(&bad).unwrap_err();
            assert!(e.starts_with("invalid params"), "{e}");
        }
    }

    #[test]
    fn the_card_quotes_the_reason_and_says_what_calls_do() {
        let request = ToolRequest {
            tool: "git.push".into(),
            reason: "to publish".into(),
        };
        let data = confirmation(
            &request,
            &ToolAbout {
                description: "Pushes.".into(),
                foreign: true,
                size: Size::Medium,
                call: State::Ask,
                gate: CallGate::Tool,
                denied_by_file: true,
            },
        );
        assert_eq!(data.action, "Add git.push to this conversation");
        assert_eq!(data.tool.as_deref(), Some(REQUEST_TOOL));
        for part in [
            "> Pushes.",
            "medium",
            "asks you first",
            "disallowedTools",
            "> to publish",
        ] {
            assert!(data.details.contains(part), "{part}: {}", data.details);
        }
    }

    #[test]
    fn the_card_says_what_judges_a_core_tools_calls() {
        let about = |gate, call| ToolAbout {
            description: "Does.".into(),
            foreign: false,
            size: Size::Large,
            call,
            gate,
            denied_by_file: false,
        };
        let line = |gate, call| calls_line(&about(gate, call));
        assert_eq!(
            line(CallGate::Act("settings.change:*"), State::Ask),
            "At your approval level each call is judged by what it does (`settings.change:…`)."
        );
        assert_eq!(
            line(CallGate::Act("settings.change:*"), State::Deny),
            "At your approval level each call is refused."
        );
        assert_eq!(
            line(CallGate::None, State::Allow),
            "Your approval level does not judge its calls."
        );
        assert!(line(CallGate::Card, State::Ask).contains("its own card"));
        // A security settings change: a card at every level but one that denies it.
        let security = CallGate::AskAct("settings.change:*");
        assert_eq!(
            line(security, State::Ask),
            "Each call asks you on a card, unless your approval level refuses it."
        );
        assert_eq!(
            line(security, State::Deny),
            "At your approval level each call is refused."
        );
        // A level that never asks: neither shows a card.
        for gate in [security, CallGate::Card] {
            assert_eq!(
                line(gate, State::Allow),
                "At your approval level each call runs without asking."
            );
        }
    }
}
