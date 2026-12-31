//! `papote.list_conversations`: the conversations of the caller's workspace, newest activity
//! first, as the workspace's list shows them: id, title, tags, state, dates and the working
//! folder a plugin made for one (the Git plugin's worktree, whose label names its branch).
//! Read-only, no card: titles and tags only, never a message (reading one is
//! `papote.read_conversation`'s, offered by name only). It gives the ids `papote.edit_conversation`
//! takes to retitle or tag another conversation, `papote.set_conversation_state` to reopen,
//! mark done or end one, and `papote.delete_conversation` to delete one. Filters and pages keep
//! the answer small.

use crate::conversation::Conversation;
use crate::housekeeping::normalize_tag;
use crate::ids::ConversationId;
use crate::time::format_rfc3339;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// Dotted name of the tool.
pub const LIST_CONVERSATIONS: &str = "papote.list_conversations";

/// Most conversations one answer holds when the call sets no `limit`.
pub const LIST_DEFAULT: usize = 50;
/// Most conversations one answer holds.
pub const LIST_MAX: usize = 200;

/// Description of `papote.list_conversations`.
pub const LIST_CONVERSATIONS_DESCRIPTION: &str = "The conversations of this workspace, newest \
activity first: each one's id (c_...), title, tags, state (your-turn, working, needs-you, interrupted: a restart cut its turn off, done: \
the person marked it done, ended: closed), when it was created and last active, and its \
workingFolder when it works in a folder of its own (a Git worktree: its label names the branch, \
to match a conversation with a branch or pull request). `this` marks the conversation calling. \
Filter by `tag` and by `query` (words of the title); `limit` (default 50, at most 200) and \
`offset` page through the rest, as `next` says. `startedByThis: true` keeps only the \
conversations you started with papote__call_agent (mode `start`), directly or through those; \
each conversation an agent started or prepared shows `startedBy` or `preparedBy`, the id of the \
conversation that did. Titles and tags only: no messages. To retitle or tag other \
conversations, list them here, then call papote.edit_conversation with each one's id as \
`conversation` (when your tools have it; papote.tag and papote.rename reach only this \
conversation and the ones it started). The same ids are what papote.set_conversation_state \
(reopen, mark done, end) and papote.delete_conversation take, when your tools have them.";

/// The `inputSchema` of `papote.list_conversations`.
pub fn list_conversations_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "tag": { "type": "string", "minLength": 1,
                "description": "Only the conversations with this tag (written as papote.tag \
    keeps it: lower case, spaces as '-')." },
            "query": { "type": "string", "minLength": 1,
                "description": "Only the conversations whose title holds this text, any case." },
            "limit": { "type": "integer", "minimum": 1, "maximum": LIST_MAX,
                "description": "Most conversations to answer; 50 if left out." },
            "offset": { "type": "integer", "minimum": 0,
                "description": "How many of the matching conversations to skip; 0 if left out." },
            "startedByThis": { "type": "boolean",
                "description": "true: only the conversations this one started with papote__call_agent mode `start`, directly or through those it started." }
        }
    })
}

/// The ids of the conversations of `all` started, directly or through the ones they started
/// (`prepared_by` with `started`), by `root`: its descendants in the spawn tree.
pub fn started_descendants(all: &[Conversation], root: &ConversationId) -> HashSet<ConversationId> {
    let mut found: HashSet<ConversationId> = HashSet::new();
    let mut frontier = vec![root.clone()];
    while let Some(parent) = frontier.pop() {
        for c in all {
            let child = c
                .prepared_by
                .as_ref()
                .is_some_and(|by| by.started && by.conversation == parent);
            if child && c.id != *root && found.insert(c.id.clone()) {
                frontier.push(c.id.clone());
            }
        }
    }
    found
}

/// A `papote.list_conversations` call, checked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ListQuery {
    /// Only conversations with this tag, normalized as `papote.tag` keeps tags.
    pub tag: Option<String>,
    /// Only conversations whose title holds this text, lower case.
    pub query: Option<String>,
    /// Most conversations answered: 1 to [`LIST_MAX`].
    pub limit: usize,
    /// Matching conversations skipped first.
    pub offset: usize,
    /// Only the conversations the calling one started ([`started_descendants`]).
    pub started_by_this: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ListInput {
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    query: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
    #[serde(default)]
    offset: Option<usize>,
    #[serde(default, rename = "startedByThis")]
    started_by_this: Option<bool>,
}

/// Reads a call: `null` or `{}` lists the first [`LIST_DEFAULT`]; an empty filter, once
/// trimmed, filters nothing; a `limit` of 0 or over [`LIST_MAX`] is an error.
pub fn parse_list(input: &Value) -> Result<ListQuery, String> {
    let input = if input.is_null() { &json!({}) } else { input };
    let ListInput {
        tag,
        query,
        limit,
        offset,
        started_by_this,
    } = serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    let limit = limit.unwrap_or(LIST_DEFAULT);
    if !(1..=LIST_MAX).contains(&limit) {
        return Err(format!("invalid params: limit must be 1 to {LIST_MAX}"));
    }
    Ok(ListQuery {
        tag: tag.map(|t| normalize_tag(&t)).filter(|t| !t.is_empty()),
        query: query
            .map(|q| q.trim().to_lowercase())
            .filter(|q| !q.is_empty()),
        limit,
        offset: offset.unwrap_or(0),
        started_by_this: started_by_this.unwrap_or(false),
    })
}

/// The result: `{ total, offset, conversations, next? }`, `total` counting every match,
/// `next` the offset of the page after when there is one. `all` is the workspace's
/// conversations as the store lists them (no hidden run, none pending deletion); `me` is the
/// calling conversation, marked `this`.
pub fn listed(mut all: Vec<Conversation>, q: &ListQuery, me: &ConversationId) -> String {
    if q.started_by_this {
        let mine = started_descendants(&all, me);
        all.retain(|c| mine.contains(&c.id));
    }
    all.retain(|c| matches(c, q));
    all.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.id.as_str().cmp(a.id.as_str()))
    });
    let total = all.len();
    let rows: Vec<Value> = all
        .iter()
        .skip(q.offset)
        .take(q.limit)
        .map(|c| row(c, me))
        .collect();
    let end = q.offset.saturating_add(rows.len());
    let mut o = Map::new();
    o.insert("total".into(), total.into());
    o.insert("offset".into(), q.offset.into());
    o.insert("conversations".into(), rows.into());
    if end < total {
        o.insert("next".into(), end.into());
    }
    serde_json::to_string_pretty(&Value::Object(o)).unwrap_or_default()
}

fn matches(c: &Conversation, q: &ListQuery) -> bool {
    q.tag.as_ref().is_none_or(|tag| c.tags.contains(tag))
        && q.query
            .as_ref()
            .is_none_or(|text| c.title.to_lowercase().contains(text))
}

fn row(c: &Conversation, me: &ConversationId) -> Value {
    let mut o = Map::new();
    o.insert("id".into(), c.id.as_str().into());
    o.insert("title".into(), c.title.clone().into());
    o.insert("tags".into(), c.tags.clone().into());
    o.insert(
        "state".into(),
        serde_json::to_value(c.state).unwrap_or(Value::Null),
    );
    o.insert("created".into(), format_rfc3339(c.created_at.0).into());
    o.insert("lastActivity".into(), format_rfc3339(c.updated_at.0).into());
    if let Some(folder) = &c.working_folder {
        o.insert(
            "workingFolder".into(),
            json!({ "path": folder.path, "label": folder.label }),
        );
    }
    // The spawn tree: the conversation that started it, or only prepared it.
    if let Some(by) = &c.prepared_by {
        let key = if by.started {
            "startedBy"
        } else {
            "preparedBy"
        };
        o.insert(key.into(), by.conversation.as_str().into());
    }
    if &c.id == me {
        o.insert("this".into(), true.into());
    }
    Value::Object(o)
}

#[cfg(test)]
#[path = "list_conversations_tests.rs"]
mod tests;
