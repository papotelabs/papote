//! Git's record of the worktrees it made, `${data}/worktrees.json` (wiki: Git plugin › The
//! record): for each slug, whose it is and what named it. It never gives a path or a branch
//! (git does), but it says whose a slug is, and keeps a removed worktree's entry as a tombstone
//! so a slug is never handed out twice.

use serde_json::{Map, Value, json};

use crate::branches::iso_utc;
use crate::git::Git;
use crate::worktree::is_slug;

/// The record, by its name in the component.
pub const RECORD: &str = "/data/worktrees.json";

/// The record: for each slug `{ conversation, title, branch, base, baseBranch, created }`, and
/// `removed` (when) and `ended` (how) once the worktree is gone: a tombstone, kept so the slug is
/// never handed out again. A record that is missing or not JSON is empty; entries under a key
/// that is no slug are dropped.
pub(crate) fn read_record(git: &Git) -> Map<String, Value> {
    read_checked(git).unwrap_or_else(|_| {
        eprintln!("git: {RECORD} is not a JSON object; worktrees are named by their slug");
        Map::new()
    })
}

/// [`read_record`], but Err when the record is there and cannot be read or is not a JSON object:
/// `create` refuses then, since such a record has lost the slugs it must never hand out again.
/// Only a record that is not there at all is empty.
pub(crate) fn read_checked(git: &Git) -> Result<Map<String, Value>, ()> {
    let Some(bytes) = git.host().read(RECORD) else {
        // `read` is None for any error: only a missing record is a first one.
        return if git.host().exists(RECORD) { Err(()) } else { Ok(Map::new()) };
    };
    let Ok(Value::Object(mut record)) = serde_json::from_slice::<Value>(&bytes) else { return Err(()) };
    record.retain(|slug, entry| is_slug(slug) && entry.is_object());
    Ok(record)
}

pub(crate) fn write_record(git: &Git, record: &Map<String, Value>) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?;
    git.host().put(RECORD, &bytes)
}

/// Whether the record's `entry` is a tombstone: its worktree was removed.
pub(crate) fn is_removed(entry: &Value) -> bool {
    !entry["removed"].is_null()
}

/// Turns the record's `entry` into a tombstone: its worktree was removed, `ended` says how.
pub(crate) fn bury(entry: &mut Value, ended: &str) {
    if let Some(map) = entry.as_object_mut() {
        map.remove("merged");
        map.insert("removed".to_owned(), json!(iso_utc(now_ms())));
        map.insert("ended".to_owned(), json!(ended));
    }
}

/// The record's entry of `slug` when it names `conversation` (a tombstone included); None when
/// it has none or it is another conversation's.
pub(crate) fn entry_of<'a>(record: &'a Map<String, Value>, slug: &str, conversation: &str) -> Option<&'a Value> {
    record.get(slug).filter(|entry| entry["conversation"] == conversation)
}

/// The slug of the worktree the record gives `conversation` that is not removed, if any.
pub(crate) fn recorded<'a>(record: &'a Map<String, Value>, conversation: &str) -> Option<&'a str> {
    record.iter().find(|(_, entry)| entry["conversation"] == conversation && !is_removed(entry)).map(|(slug, _)| slug.as_str())
}

/// Milliseconds since 1970 (UTC).
pub(crate) fn now_ms() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(0)
}
