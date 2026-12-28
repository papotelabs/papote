//! Blame in Files' editor (wiki: Git plugin › Blame and history): the handler `gutter`, Git's
//! contribution to `files.editor.gutter`. Files calls it through the core's `slot.call` with
//! `{ workspace, slot, args: { path, language, version, rev } }` about the **saved** file, on open
//! and after each save, and draws the items it answers (decision 19: data markers).
//!
//! One marker on the first line of each blame row (consecutive lines from one commit), its tone
//! saying who wrote it: `primary` a commit whose `Papote-Conversation:` trailer names the
//! conversation (a click opens it beside the file, `/w/<ws>/files/<path>?c=<id>`), `neutral` any
//! other commit, `warning` lines not committed yet. The slot gives a marker one of five tones, so one colour per commit, as the
//! mockup draws, is not possible. Above `maxBlameKB`, one marker on line 1 says the file is too
//! large to blame. A file git does not know yet, a folder that is not a repository and a branch
//! with no commits answer no marker.

use serde_json::{Value, json};

use crate::blame::{self, BlameArgs};
use crate::git::{Git, Repo};
use crate::limits::Limits;
use crate::paths::repo_path;

/// The handler's name.
pub const NAME: &str = "gutter";
/// The time its git commands share: a `slot.call` has 10 s in all (2/3 of a handler's 15 s,
/// `papote-plugin-host`'s `slot_calls.rs`), Files' own work comes out of it too.
pub const GUTTER_MS: u64 = 8_000;
/// The editor draws at most this many items of one contribution (`MAX_ITEMS` of the shell's
/// `extensionItems.ts`).
pub const MAX_MARKERS: usize = 5_000;
/// The longest summary in a tooltip, in characters.
const MAX_SUMMARY: usize = 120;

/// A conversation id an address can carry as it is (`?c=<id>`, `/c/<id>`).
pub fn conversation_id(id: &str) -> Option<&str> {
    let ok = !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then_some(id)
}

/// `2026-11-23T14:05:00+01:00` as `2026-11-23 14:05`, the author's local time.
fn short_date(iso: &str) -> String {
    match (iso.get(..10), iso.get(11..16)) {
        (Some(day), Some(time)) => format!("{day} {time}"),
        _ => iso.to_owned(),
    }
}

/// "lines 4 to 9", or "line 4".
fn span(row: &Value) -> String {
    let (start, end) = (row["start"].as_u64().unwrap_or(0), row["end"].as_u64().unwrap_or(0));
    if end > start { format!("lines {start} to {end}") } else { format!("line {start}") }
}

/// A workspace slug the shell's addresses take as it is (`SLUG` of the shell's `routes.ts`).
fn slug(ws: &str) -> Option<&str> {
    let ok = ws.len() <= 64
        && ws.bytes().next().is_some_and(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        && ws.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    ok.then_some(ws)
}

/// `path` with each segment percent-encoded but for unreserved characters.
fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for b in path.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Where a click on a marker of conversation `id` leads: the file in Files' tab with the
/// conversation open beside it, or the conversation alone when the workspace's slug is unusable.
pub fn conversation_link(workspace: &str, path: &str, id: &str) -> String {
    match slug(workspace) {
        Some(ws) => format!("/w/{ws}/files/{}?c={id}", encode_path(path)),
        None => format!("/c/{id}"),
    }
}

/// The marker of one row of `git.blame`'s answer, for the file `path` of workspace `workspace`.
pub fn marker(row: &Value, workspace: &str, path: &str) -> Value {
    let line = row["start"].as_u64().unwrap_or(1);
    if row["uncommitted"].as_bool() == Some(true) {
        return json!({ "line": line, "icon": "pencil", "tone": "warning", "title": format!("Not committed yet · {}", span(row)) });
    }
    let text = |key: &str| row[key].as_str().unwrap_or_default();
    let summary: String = text("summary").chars().take(MAX_SUMMARY).collect();
    let mut title = format!("Last change: {} · {summary} · {} · {} · {}", text("commit"), text("author"), short_date(text("date")), span(row));
    match row["conversation"].as_str().and_then(conversation_id) {
        Some(id) => {
            title.push_str(&format!(" · written in the conversation {id}; click to open it"));
            json!({ "line": line, "icon": "message-square", "tone": "primary", "title": title, "action": { "link": conversation_link(workspace, path, id) } })
        }
        // A card with the commit's facts, drawn by the editor: the Git tab has no commit route to link to yet.
        None => {
            let card = json!({ "title": format!("Last change: {} · {summary}", text("commit")), "text": format!("{} · {} · {}", text("author"), short_date(text("date")), span(row)) });
            json!({ "line": line, "icon": "circle", "tone": "neutral", "title": title, "action": { "card": card } })
        }
    }
}

/// The markers of `git.blame`'s rows, at most [`MAX_MARKERS`].
pub fn markers(rows: &[Value], workspace: &str, path: &str) -> Vec<Value> {
    rows.iter().take(MAX_MARKERS).map(|row| marker(row, workspace, path)).collect()
}

/// The one marker of a file above `maxBlameKB`.
pub fn too_large_marker(message: &str) -> Value {
    json!({ "line": 1, "icon": "triangle-alert", "tone": "warning", "title": message })
}

/// Whether git's refusal to blame means the file is not in git yet (untracked or new).
fn not_in_git(message: &str) -> bool {
    message.contains("no such path")
}

/// The handler `gutter`: `{ items }` for the file `args.path`, as saved.
pub fn gutter(git: &mut Git, repo: &Repo, limits: &Limits, params: &Value) -> Result<Value, String> {
    let path = params["args"]["path"].as_str().ok_or("args.path is required")?;
    let path = repo_path(path)?;
    if repo.unborn {
        return Ok(json!({ "items": [] }));
    }
    let args = BlameArgs { path, start: None, end: None, rev: None, whitespace: limits.whitespace };
    let Ok(size) = blame::size_of(git, &args) else {
        return Ok(json!({ "items": [] }));
    };
    if let Some(message) = blame::too_large(&args.path, size, limits) {
        return Ok(json!({ "items": [too_large_marker(&message)] }));
    }
    match blame::tool(git, repo, &args, limits) {
        Ok(answer) => {
            let rows = answer["rows"].as_array().map_or(&[][..], Vec::as_slice);
            Ok(json!({ "items": markers(rows, params["workspace"].as_str().unwrap_or_default(), &args.path) }))
        }
        Err(message) if not_in_git(&message) => Ok(json!({ "items": [] })),
        Err(message) => Err(message),
    }
}
