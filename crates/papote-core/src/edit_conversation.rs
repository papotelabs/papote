//! `papote.edit_conversation`: an agent changes the title and the tags of another conversation
//! of its workspace (or its own), by the id `papote.list_conversations` gives. It is the way to
//! change a conversation the caller did not start: `papote.tag` and `papote.rename` reach only
//! the calling conversation and the ones it started. The tool is **medium** and offered **by
//! name only** ([`crate::tools::BY_NAME_ONLY`]), so changing others' labels is a permission of
//! its own. Schema, checks and result text here; the engine applies them
//! (`engine/edit_conversation.rs`).

use crate::housekeeping::{TAG_MAX, TITLE_MAX};
use crate::ids::ConversationId;
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the tool.
pub const EDIT_CONVERSATION: &str = "papote.edit_conversation";

/// Description of `papote.edit_conversation`.
pub const EDIT_CONVERSATION_DESCRIPTION: &str = "Change the title and/or the tags of another \
conversation of this workspace, by its id (find it with papote.list_conversations): `title` \
renames it, `add` and `remove` change its tags. Give at least one. Use it for a conversation \
this one did not start; papote.tag and papote.rename cover this conversation and the ones it \
started. Titles are a few words, at most 60 characters, no quotes, no final full stop; tags are \
lower case, spaces become '-', at most 12 per conversation. The result is the title and tags now.";

/// The `inputSchema` of `papote.edit_conversation`.
pub fn edit_conversation_schema() -> Value {
    let tags = json!({ "type": "array",
        "items": { "type": "string", "minLength": 1, "maxLength": TAG_MAX } });
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["conversation"],
        "properties": {
            "conversation": { "type": "string",
                "description": "The conversation, by its id (c_...) as \
    papote.list_conversations gives it." },
            "title": { "type": "string", "minLength": 1, "maxLength": TITLE_MAX },
            "add": tags,
            "remove": tags
        }
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditInput {
    conversation: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    add: Vec<String>,
    #[serde(default)]
    remove: Vec<String>,
}

/// A checked `papote.edit_conversation` call.
#[derive(Debug, PartialEq)]
pub struct Edit {
    /// The conversation to change.
    pub conversation: ConversationId,
    /// Its new title, by the rules of `papote.rename`; `None` to keep it.
    pub title: Option<String>,
    /// The tag changes as a `papote.tag` call's params (`add`, `remove`), for
    /// [`crate::housekeeping::apply_tags`] and [`crate::housekeeping::tag_ops`]; `None` when the
    /// call changes no tag.
    pub tags: Option<Value>,
}

/// Checks a `papote.edit_conversation` call: the id, the title and the tags by the rules of
/// `papote.rename` and `papote.tag`, and that it changes something.
pub fn parse_edit(input: &Value) -> Result<Edit, String> {
    let EditInput {
        conversation,
        title,
        add,
        remove,
    } = serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let conversation = ConversationId::parse(conversation.trim()).map_err(|_| {
        format!("invalid params: conversation must be a conversation id (c_...): {conversation:?}")
    })?;
    // An agent's title is shown as plain text: its Markdown marks go.
    let title = title
        .map(|t| crate::title_marks::plain_title(&t))
        .transpose()?;
    let tags =
        (!add.is_empty() || !remove.is_empty()).then(|| json!({ "add": add, "remove": remove }));
    if title.is_none() && tags.is_none() {
        return Err("invalid params: give a `title`, or tags to `add` or `remove`".to_owned());
    }
    if let Some(params) = &tags {
        crate::housekeeping::tag_ops(params)?;
    }
    Ok(Edit {
        conversation,
        title,
        tags,
    })
}

/// The result of a call that changed conversation `id`: its title and tags now.
pub fn edited(id: &ConversationId, title: &str, tags: &[String]) -> String {
    let tags = if tags.is_empty() {
        "no tags".to_owned()
    } else {
        tags.join(", ")
    };
    format!("{id}: title: {title}; tags: {tags}")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    const ID: &str = "c_01JD3X9A2KZZZZZZZZZZZZZZZZ";

    #[test]
    fn a_call_needs_an_id_and_a_change() {
        let edit = |v: Value| parse_edit(&v);
        assert!(edit(json!({ "title": "x" })).is_err());
        assert!(edit(json!({ "conversation": "nope", "title": "x" })).is_err());
        let none = edit(json!({ "conversation": ID })).unwrap_err();
        assert!(none.contains("give a `title`"), "{none}");
        assert!(edit(json!({ "conversation": ID, "add": [], "remove": [] })).is_err());
        assert!(edit(json!({ "conversation": ID, "title": "\"q\"" })).is_err());
        assert!(edit(json!({ "conversation": ID, "add": [" "] })).is_err());
        let both = edit(json!({ "conversation": ID, "title": " T ", "add": ["A b"] })).unwrap();
        assert_eq!(both.title.as_deref(), Some("T"));
        assert!(both.tags.is_some());
        let title = edit(json!({ "conversation": ID, "title": "T" })).unwrap();
        assert_eq!(title.tags, None);
    }

    #[test]
    fn the_result_names_the_conversation_title_and_tags() {
        let id = ConversationId::parse(ID).unwrap();
        assert_eq!(
            edited(&id, "T", &["a".into(), "b".into()]),
            format!("{ID}: title: T; tags: a, b")
        );
        assert_eq!(
            edited(&id, "T", &[]),
            format!("{ID}: title: T; tags: no tags")
        );
    }
}
