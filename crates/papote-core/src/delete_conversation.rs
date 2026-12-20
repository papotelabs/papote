//! `papote.delete_conversation`: an agent deletes another conversation of its workspace, by the
//! id `papote.list_conversations` gives, as the person's `conversation.delete` does
//! ([`crate::engine::Engine::delete`]): hidden at once, purged once the undo window has passed.
//! Never the calling conversation. The tool is **large** and offered **by name only**
//! ([`crate::tools::BY_NAME_ONLY`]): deleting conversations is a permission of its own, which
//! the person gives on a card at every level that asks at all. Schema, checks and result texts
//! here; the engine applies them (`engine/delete_conversation.rs`).

use crate::ids::ConversationId;
use crate::set_conversation_state::parse_target;
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the tool.
pub const DELETE_CONVERSATION: &str = "papote.delete_conversation";

/// Description of `papote.delete_conversation`.
pub const DELETE_CONVERSATION_DESCRIPTION: &str = "Delete another conversation of this \
workspace, with its messages, by its id (find it with papote.list_conversations). It leaves the \
list at once and is removed for good a few seconds later: no tool brings it back, so delete only \
what the person asked to delete, one call per conversation. Refused while a turn runs there (it \
must be stopped first), and for this conversation itself. To close a conversation and keep it, \
use papote.set_conversation_state with `ended`; papote.close_conversation covers the ones this \
conversation started.";

/// The refusal for the calling conversation's own id.
pub const SELF_REFUSED: &str = "refused: papote.delete_conversation deletes another \
conversation, never the one that calls it. papote.close ends this conversation; only the person \
deletes it.";

/// The `inputSchema` of `papote.delete_conversation`.
pub fn delete_conversation_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["conversation"],
        "properties": {
            "conversation": { "type": "string",
                "description": "The conversation to delete, by its id (c_...) as \
    papote.list_conversations gives it. Never this conversation." }
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DeleteInput {
    conversation: String,
}

/// The conversation a `papote.delete_conversation` call names.
///
/// # Errors
/// `invalid params: …` for another property or a bad id.
pub fn parse_delete(input: &Value) -> Result<ConversationId, String> {
    let DeleteInput { conversation } =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    parse_target(&conversation)
}

/// The result of a deletion of conversation `id`, titled `title`. It says plainly that the
/// conversation is gone: the undo window ([`crate::engine::Engine::undo_window_ms`]) is the
/// person's, and nothing offers them an Undo for a deletion an agent made.
pub fn deleted(id: &ConversationId, title: &str) -> String {
    format!(
        "Deleted the conversation \"{title}\" ({id}): it is gone from this workspace's list, \
         with its messages, and no tool brings it back."
    )
}

/// The refusal while a turn runs in conversation `id`, or another action holds it.
pub fn busy(id: &ConversationId) -> String {
    format!(
        "refused: the conversation {id} has a turn running or another action in progress. It can \
         be deleted once that is over (papote.list_conversations shows its state)."
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    const ID: &str = "c_01JD3X9A2KZZZZZZZZZZZZZZZZ";

    #[test]
    fn a_call_takes_one_conversation_id_and_nothing_else() {
        let id = parse_delete(&json!({ "conversation": format!(" {ID} ") })).unwrap();
        assert_eq!(id.as_str(), ID);
        for bad in [
            json!({}),
            json!({ "conversation": "nope" }),
            json!({ "conversation": [ID] }),
            json!({ "conversation": ID, "force": true }),
        ] {
            let e = parse_delete(&bad).unwrap_err();
            assert!(e.starts_with("invalid params"), "{bad}: {e}");
        }
        let schema = delete_conversation_schema();
        assert_eq!(schema["required"], json!(["conversation"]));
    }

    #[test]
    fn the_result_names_the_conversation_and_says_it_is_gone() {
        let id = ConversationId::parse(ID).unwrap();
        let text = deleted(&id, "Old notes");
        assert!(
            text.starts_with(&format!("Deleted the conversation \"Old notes\" ({ID})")),
            "{text}"
        );
        assert!(busy(&id).contains(ID));
        assert!(SELF_REFUSED.contains("papote.close"));
    }
}
