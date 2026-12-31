//! `papote.set_conversation_state`: an agent reopens, marks done or ends another conversation of
//! its workspace, by the id `papote.list_conversations` gives, as the person's
//! `conversation.setState` does and by the same rules ([`crate::engine::Engine::set_state`]).
//! Never the calling conversation: that one ends itself with `papote.close`. The tool is
//! **medium** and offered **by name only** ([`crate::tools::BY_NAME_ONLY`]), so changing the
//! state of conversations the caller did not start is a permission of its own
//! (`papote.close_conversation` covers the ones it started). Schema, checks and result text
//! here; the engine applies them (`engine/set_conversation_state.rs`).

use crate::conversation::ConversationState;
use crate::ids::ConversationId;
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the tool.
pub const SET_CONVERSATION_STATE: &str = "papote.set_conversation_state";

/// Description of `papote.set_conversation_state`.
pub const SET_CONVERSATION_STATE_DESCRIPTION: &str = "Change the state of another conversation \
of this workspace, by its id (find it with papote.list_conversations): `state` is `your-turn` \
(reopen one that is done or ended), `done` (mark it done, as the person does) or `ended` (close \
it: it takes no more messages until it is reopened). Refused while a turn runs there or a card \
waits for the person, and for this conversation itself (papote.close ends this one); an ended \
conversation is reopened, not marked done. Use it for a conversation this one did not start; \
papote.close_conversation covers the ones it started. The result is the conversation's title and \
its state now.";

/// The states the tool sets, as written on the wire.
const STATES: [&str; 3] = ["your-turn", "done", "ended"];

/// The refusal for the calling conversation's own id.
pub const SELF_REFUSED: &str = "refused: papote.set_conversation_state changes another \
conversation, never the one that calls it. papote.close ends this conversation when its turn \
ends.";

/// The `inputSchema` of `papote.set_conversation_state`.
pub fn set_conversation_state_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["conversation", "state"],
        "properties": {
            "conversation": { "type": "string",
                "description": "The conversation, by its id (c_...) as \
    papote.list_conversations gives it. Never this conversation." },
            "state": { "type": "string", "enum": STATES,
                "description": "your-turn: reopen it; done: mark it done; ended: close it." }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateInput {
    conversation: String,
    state: String,
}

/// A checked `papote.set_conversation_state` call.
#[derive(Debug, PartialEq, Eq)]
pub struct StateChange {
    /// The conversation to change.
    pub conversation: ConversationId,
    /// The state to give it: `your-turn`, `done` or `ended`, never one of the engine's own.
    pub state: ConversationState,
}

/// Checks a `papote.set_conversation_state` call: the id, and a state an agent may set.
///
/// # Errors
/// `invalid params: …` for another property, a bad id, or a state other than `your-turn`,
/// `done` and `ended`.
pub fn parse_state_change(input: &Value) -> Result<StateChange, String> {
    let StateInput {
        conversation,
        state,
    } = serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let conversation = parse_target(&conversation)?;
    let state = match state.trim() {
        "your-turn" => ConversationState::YourTurn,
        "done" => ConversationState::Done,
        "ended" => ConversationState::Ended,
        other => {
            return Err(format!(
                "invalid params: state must be your-turn, done or ended: {other:?}"
            ));
        }
    };
    Ok(StateChange {
        conversation,
        state,
    })
}

/// The conversation id a call names as `conversation`, trimmed.
///
/// # Errors
/// `invalid params: …` when it is not a conversation id.
pub(crate) fn parse_target(conversation: &str) -> Result<ConversationId, String> {
    ConversationId::parse(conversation.trim()).map_err(|_| {
        format!("invalid params: conversation must be a conversation id (c_...): {conversation:?}")
    })
}

/// The name a state has on the wire (`your-turn`).
fn state_name(state: ConversationState) -> &'static str {
    match state {
        ConversationState::YourTurn => "your-turn",
        ConversationState::Working => "working",
        ConversationState::NeedsYou => "needs-you",
        ConversationState::Interrupted => "interrupted",
        ConversationState::Done => "done",
        ConversationState::Ended => "ended",
    }
}

/// The result of a call on conversation `id`: its title and its state now.
pub fn state_set(id: &ConversationId, title: &str, state: ConversationState) -> String {
    format!("{id}: title: {title}; state: {}", state_name(state))
}

/// The refusal while another action holds conversation `id`: a turn is being driven there, or
/// the person is acting on it.
pub fn busy(id: &ConversationId) -> String {
    format!(
        "refused: the conversation {id} has a turn running or another action in progress. Its \
         state can be changed once that is over (papote.list_conversations shows its state)."
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    const ID: &str = "c_01JD3X9A2KZZZZZZZZZZZZZZZZ";

    #[test]
    fn a_call_needs_an_id_and_one_of_the_three_states() {
        let parse = |v: Value| parse_state_change(&v);
        for (state, expected) in [
            ("your-turn", ConversationState::YourTurn),
            ("done", ConversationState::Done),
            (" ended ", ConversationState::Ended),
        ] {
            let change = parse(json!({ "conversation": format!(" {ID} "), "state": state }));
            let change = change.unwrap();
            assert_eq!(change.conversation.as_str(), ID);
            assert_eq!(change.state, expected, "{state}");
        }
        for bad in [
            json!({ "conversation": ID }),
            json!({ "state": "done" }),
            json!({ "conversation": "nope", "state": "done" }),
            // The engine's own states are never set.
            json!({ "conversation": ID, "state": "working" }),
            json!({ "conversation": ID, "state": "needs-you" }),
            json!({ "conversation": ID, "state": "archived" }),
            json!({ "conversation": ID, "state": "done", "more": 1 }),
        ] {
            let e = parse(bad.clone()).unwrap_err();
            assert!(e.starts_with("invalid params"), "{bad}: {e}");
        }
    }

    #[test]
    fn the_schema_offers_the_states_the_parser_takes() {
        let schema = set_conversation_state_schema();
        for state in schema["properties"]["state"]["enum"].as_array().unwrap() {
            let state = state.as_str().unwrap();
            let change = parse_state_change(&json!({ "conversation": ID, "state": state }));
            let change = change.unwrap();
            // The wire name the result gives is the one the call took.
            assert_eq!(state_name(change.state), state);
            assert_eq!(serde_json::to_value(change.state).unwrap(), json!(state));
        }
    }

    #[test]
    fn the_result_names_the_conversation_its_title_and_state() {
        let id = ConversationId::parse(ID).unwrap();
        assert_eq!(
            state_set(&id, "Fix the runner", ConversationState::Done),
            format!("{ID}: title: Fix the runner; state: done")
        );
        assert!(busy(&id).contains(ID));
    }
}
