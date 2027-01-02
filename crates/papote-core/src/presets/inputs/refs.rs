//! The two inputs that name something of the workspace rather than hold text (wiki: Prepared
//! conversations, A preset): a `file` input's path, checked and normalised but never read, and
//! a `conversation` input's line naming it by title and id, never its messages. The core does
//! no IO: the caller resolves the titles from its store and passes them in
//! ([`ConversationTitles`]), as it does the `papote.*` and env values.

use super::{InputKind, PresetInput};
use crate::ids::ConversationId;
use serde_json::Value;
use std::collections::BTreeMap;

/// The titles of the conversations a start's `conversation` inputs name, by id: only those of
/// the start's workspace that exist and are not deleted. An id absent from it is refused with
/// the same message whatever the reason (unknown, deleted, of another workspace), so a start
/// never tells that another workspace's conversation exists.
pub type ConversationTitles = BTreeMap<ConversationId, String>;

/// `path` as a `file` input holds it: relative to the workspace folder, `\` made `/`. Refused,
/// saying why: a UNC path, an absolute path, a drive, a `..` segment, a control character (a
/// path on one line). Empty stays empty. Never checks that the file exists, never reads it.
pub fn file_path(path: &str) -> Result<String, String> {
    let p = path.replace('\\', "/");
    let fix = "give a path relative to the workspace folder";
    if p.chars().any(char::is_control) {
        return Err(format!(
            "the path holds a line break or another control character: {fix}"
        ));
    }
    if p.starts_with("//") {
        return Err(format!("{p:?} is a network (UNC) path: {fix}"));
    }
    if p.starts_with('/') {
        return Err(format!("{p:?} is an absolute path: {fix}"));
    }
    let mut chars = p.chars();
    if let (Some(drive), Some(':')) = (chars.next(), chars.next())
        && drive.is_ascii_alphabetic()
    {
        return Err(format!("{p:?} names a drive: {fix}"));
    }
    if p.split('/').any(|segment| segment == "..") {
        return Err(format!("{p:?} has a \"..\" segment: {fix}, inside it"));
    }
    Ok(p)
}

/// The line `input.<name>` of a `conversation` input is: `"Title" (c_…)`, the title on one
/// line, so the person reads the preview and an agent opens it with its id. `supplied` must be
/// the id of a conversation in `titles`; anything else is the one "not in this workspace" error.
pub fn conversation_line(supplied: &str, titles: &ConversationTitles) -> Result<String, String> {
    let Ok(id) = ConversationId::parse(supplied) else {
        return Err("the value must be a conversation's id: c_ and 26 characters".into());
    };
    let Some(title) = titles.get(&id) else {
        return Err(format!("no conversation {id} in this workspace"));
    };
    Ok(format!("\"{}\" ({id})", one_line(title)))
}

/// `title` with its line breaks and other control characters made single spaces, its ends
/// trimmed.
fn one_line(title: &str) -> String {
    title
        .split(|c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The conversations `supplied` names for the `conversation` inputs of `inputs`, those given as
/// a well-formed id: what the caller looks up in its store before a render.
pub fn conversation_refs(
    inputs: &[PresetInput],
    supplied: &BTreeMap<String, Value>,
) -> Vec<ConversationId> {
    inputs
        .iter()
        .filter(|i| i.kind == InputKind::Conversation)
        .filter_map(|i| supplied.get(&i.name)?.as_str())
        .filter_map(|s| ConversationId::parse(s).ok())
        .collect()
}
