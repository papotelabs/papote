//! The tools that control a conversation an agent started with `papote.call_agent` in mode
//! `start`: `papote.wait_conversation`, `papote.stop_conversation` and
//! `papote.close_conversation`. Each takes the id of a conversation **the caller started**, directly
//! or through the conversations it started (its descendants by [`crate::conversation::PreparedBy`]
//! with `started`), and refuses any other. Each is judged by its own act, `conversation.child:wait`,
//! `conversation.child:stop` and `conversation.child:close` (small): no card where the level
//! allows it, which the shipped levels but Ask every do, since the person allowed the start and
//! the conversation runs on the caller's approval level and budget pool.
//!
//! The tools are small to medium and offered wherever the agent may call `papote.call_agent`
//! ([`crate::tools::FOLLOW_CALL_AGENT`]), so an agent that may start a conversation has them.
//! The engine checks the target and acts (`engine/start_tools.rs`).

use crate::conversation::ConversationState;
use crate::ids::ConversationId;
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of `papote.wait_conversation`.
pub const WAIT_CONVERSATION: &str = "papote.wait_conversation";
/// Dotted name of `papote.stop_conversation`.
pub const STOP_CONVERSATION: &str = "papote.stop_conversation";
/// Dotted name of `papote.close_conversation`.
pub const CLOSE_CONVERSATION: &str = "papote.close_conversation";

/// The longest a wait lasts, in seconds.
pub const WAIT_MAX_SECONDS: u64 = 600;
/// How long a wait lasts when the call sets no `timeoutSeconds`.
pub const WAIT_DEFAULT_SECONDS: u64 = 120;
/// Most characters of the last message a wait gives back.
pub const LAST_MESSAGE_MAX: usize = 8_000;

/// Description of `papote.wait_conversation`.
pub const WAIT_CONVERSATION_DESCRIPTION: &str = "Waits for a conversation you started with \
papote__call_agent (mode `start`, or one it started) to stop working: its turn ends, or it \
needs the person's answer on a card. Returns its state and its last message, cut at 8000 \
characters; at `timeoutSeconds` (default 120, at most 600) it returns the state it is in then, \
still `working`. You are told anyway, in a message from Papote, when a conversation you started \
changes state (and woken if you are idle, unless someone else closed it), so do not poll with it and keep the timeout short \
unless you cannot go on without the answer; a call that waits on it is not told twice. Only for \
conversations you started: any other id is refused. Usually no card (the person's approval level \
may ask first, as `conversation.child:wait`).";

/// Description of `papote.stop_conversation`.
pub const STOP_CONVERSATION_DESCRIPTION: &str = "Stops the turn running in a conversation you \
started with papote__call_agent (mode `start`, or one it started), as the person's Stop does. \
The conversation stays open: you or the person can send it another message. You get no notice \
of your own stop. Only for conversations you started: any other id is refused. Usually no card (the person's approval level \
may ask first, as `conversation.child:stop`).";

/// Description of `papote.close_conversation`.
pub const CLOSE_CONVERSATION_DESCRIPTION: &str = "Closes a conversation you started with \
papote__call_agent (mode `start`, or one it started) once its turn is over, as papote__close \
closes your own: it is ended and takes no more messages until the person reopens it. You get \
no notice of your own close. Refused while its turn is running or waits on a card: stop it first. Only for conversations you started: \
any other id is refused (another conversation of this workspace is closed with \
papote__set_conversation_state, when your tools have it). Usually no card (the person's approval \
level may ask first, as `conversation.child:close`).";

fn id_schema() -> Value {
    json!({
        "type": "string",
        "description": "The id (c_...) of a conversation you started."
    })
}

/// The `inputSchema` of `papote.wait_conversation`.
pub fn wait_conversation_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "conversation": id_schema(),
            "timeoutSeconds": {
                "type": "integer",
                "minimum": 1,
                "maximum": WAIT_MAX_SECONDS,
                "description": "How long to wait at most; 120 if left out."
            }
        },
        "required": ["conversation"],
        "additionalProperties": false
    })
}

/// The `inputSchema` of `papote.stop_conversation` and `papote.close_conversation`.
pub fn control_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "conversation": id_schema() },
        "required": ["conversation"],
        "additionalProperties": false
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WaitInput {
    conversation: ConversationId,
    #[serde(default, rename = "timeoutSeconds")]
    timeout_seconds: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ControlInput {
    conversation: ConversationId,
}

/// A checked `papote.wait_conversation` call: the conversation and the seconds to wait.
///
/// # Errors
/// `invalid params: …` for another property, a bad id, or a timeout outside 1 to
/// [`WAIT_MAX_SECONDS`].
pub fn parse_wait(input: &Value) -> Result<(ConversationId, u64), String> {
    let i: WaitInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let seconds = i.timeout_seconds.unwrap_or(WAIT_DEFAULT_SECONDS);
    if !(1..=WAIT_MAX_SECONDS).contains(&seconds) {
        return Err(format!(
            "invalid params: timeoutSeconds must be 1 to {WAIT_MAX_SECONDS}"
        ));
    }
    Ok((i.conversation, seconds))
}

/// The conversation a `papote.stop_conversation` or `papote.close_conversation` call names.
///
/// # Errors
/// `invalid params: …` for another property or a bad id.
pub fn parse_control(input: &Value) -> Result<ConversationId, String> {
    let i: ControlInput =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    Ok(i.conversation)
}

/// The refusal for a conversation the caller did not start: one text for an unknown id, one of
/// another workspace and one nobody started, so a call learns nothing of the others.
pub fn not_started_by_you(tool: &str, id: &ConversationId) -> String {
    format!(
        "refused: you did not start the conversation {id}. {tool} works only on conversations \
         started with papote__call_agent in mode `start` by this conversation, or by one it \
         started."
    )
}

/// The name a state has on the wire (`your-turn`).
fn state_name(state: ConversationState) -> String {
    serde_json::to_value(state)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The result of a wait: the state the conversation is in and its last message.
pub fn waited_text(
    id: &ConversationId,
    title: &str,
    state: ConversationState,
    timed_out: bool,
    last: Option<&str>,
) -> String {
    let head = if timed_out {
        format!(
            "Timed out: conversation \"{title}\" ({id}) is still {}.",
            state_name(state)
        )
    } else {
        let why = match state {
            ConversationState::NeedsYou => "it waits on a card for the person's answer",
            ConversationState::Interrupted => {
                "a restart cut its turn off, and it waits for the person to resume or stop it"
            }
            ConversationState::Ended => "it is closed",
            _ => "its turn ended",
        };
        format!(
            "Conversation \"{title}\" ({id}) is {}: {why}.",
            state_name(state)
        )
    };
    match last.map(str::trim).filter(|t| !t.is_empty()) {
        Some(text) => {
            let text = crate::card_text::cut(text, LAST_MESSAGE_MAX);
            format!("{head}\n\nLast message:\n\n{text}")
        }
        None => format!("{head}\n\nIt has no assistant message yet."),
    }
}

/// The result of a stop.
pub fn stopped_text(id: &ConversationId, title: &str, was_running: bool) -> String {
    if was_running {
        format!("Stopped the turn running in \"{title}\" ({id}).")
    } else {
        format!("No turn was running in \"{title}\" ({id}): nothing to stop.")
    }
}

/// The result of a close.
pub fn closed_text(id: &ConversationId, title: &str) -> String {
    format!("Closed the conversation \"{title}\" ({id}).")
}

/// The refusal for closing a conversation whose turn is not over.
pub fn still_working(id: &ConversationId) -> String {
    format!(
        "refused: the conversation {id} has a turn in progress. Stop it with \
         papote__stop_conversation, or wait for it, then close it."
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    const ONE: &str = "c_00000000000000000000000001";

    #[test]
    fn a_wait_takes_an_id_and_a_bounded_timeout() {
        let (id, s) = parse_wait(&json!({ "conversation": ONE })).unwrap();
        assert_eq!((id.as_str(), s), (ONE, WAIT_DEFAULT_SECONDS));
        let (_, s) = parse_wait(&json!({ "conversation": ONE, "timeoutSeconds": 5 })).unwrap();
        assert_eq!(s, 5);
        for bad in [
            json!({ "conversation": ONE, "timeoutSeconds": 0 }),
            json!({ "conversation": ONE, "timeoutSeconds": WAIT_MAX_SECONDS + 1 }),
            json!({ "conversation": "x" }),
            json!({ "conversation": ONE, "more": 1 }),
            json!({}),
        ] {
            assert!(parse_wait(&bad).unwrap_err().starts_with("invalid params"));
        }
        assert!(parse_control(&json!({ "conversation": ONE })).is_ok());
        assert!(parse_control(&json!({ "conversation": ONE, "x": 1 })).is_err());
    }

    #[test]
    fn a_wait_says_why_it_returned_and_cuts_the_last_message() {
        let id = ConversationId::parse(ONE).unwrap();
        let t = waited_text(
            &id,
            "Fix",
            ConversationState::YourTurn,
            false,
            Some(" Done. "),
        );
        assert!(
            t.contains("is your-turn: its turn ended") && t.ends_with("Done."),
            "{t}"
        );
        let t = waited_text(&id, "Fix", ConversationState::NeedsYou, false, None);
        assert!(t.contains("waits on a card"), "{t}");
        let t = waited_text(&id, "Fix", ConversationState::Interrupted, false, None);
        assert!(
            t.contains("is interrupted: a restart cut its turn off") && !t.contains("turn ended"),
            "{t}"
        );
        let t = waited_text(&id, "Fix", ConversationState::Working, true, None);
        assert!(t.starts_with("Timed out"), "{t}");
        let long = "x".repeat(LAST_MESSAGE_MAX * 2);
        let t = waited_text(&id, "Fix", ConversationState::YourTurn, false, Some(&long));
        assert!(t.chars().count() < LAST_MESSAGE_MAX + 200);
    }
}
