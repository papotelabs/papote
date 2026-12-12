//! Colours and letters on Files' Explorer rows (wiki: Git plugin › Files): the handler
//! `decorations`, Git's contribution to `files.tree.decorations`. Files calls it through the
//! core's `slot.call` with `{ workspace, slot, args: {} }` and draws the items it answers
//! (`{ path, letter, tone, title }`, data only). They come from `git status`, the same read as
//! the Changes pane's, at most `maxStatusFiles` files; ignored files get none (Files dims them).
//! A folder that is not a repository, or git missing, answers no item; a branch with no commits
//! still marks its untracked and added files.

use serde_json::{Value, json};

use crate::changes::read_status;
use crate::git::Git;
use crate::limits::Limits;
use crate::status::{self, Change, Conflict, Status};

/// The handler's name.
pub const NAME: &str = "decorations";

fn item(path: &str, letter: &str, tone: &str, title: String) -> Value {
    json!({ "path": path, "letter": letter, "tone": tone, "title": title })
}

/// The decoration of a conflicted file.
pub fn conflict_item(conflict: &Conflict) -> Value {
    item(&conflict.path, "!", "danger", "Conflict".to_owned())
}

/// The decoration of one changed file, from git's two status letters: untracked `U`, a deletion
/// `D`, a rename `R`, an addition `A` (a copy too), else `M` (a type change too).
pub fn change_item(change: &Change) -> Value {
    let (staged, unstaged) = (change.staged, change.unstaged);
    if staged == '?' {
        return item(&change.path, "U", "success", "Untracked".to_owned());
    }
    if staged == 'D' || unstaged == 'D' {
        return item(&change.path, "D", "danger", "Deleted".to_owned());
    }
    let from = change.from.as_deref().unwrap_or("?");
    if staged == 'R' {
        return item(&change.path, "R", "primary", format!("Renamed from {from}"));
    }
    if staged == 'C' {
        return item(&change.path, "A", "success", format!("Added, copied from {from}"));
    }
    if staged == 'A' || unstaged == 'A' {
        return item(&change.path, "A", "success", "Added".to_owned());
    }
    let how = match (staged != '.', unstaged != '.') {
        (true, true) => "staged and not staged",
        (true, false) => "staged",
        _ => "not staged",
    };
    item(&change.path, "M", "warning", format!("Modified ({how})"))
}

/// The items of a parsed status: conflicts first, then the changes, at most `max` in all.
pub fn items(status: &Status, max: usize) -> Vec<Value> {
    status.conflicts.iter().map(conflict_item).chain(status.changes.iter().map(change_item)).take(max).collect()
}

/// The handler `decorations`: `{ items }`.
pub fn decorations(git: &mut Git, limits: &Limits) -> Result<Value, String> {
    let (raw, _cut) = read_status(git)?;
    Ok(json!({ "items": items(&status::parse(&raw), limits.max_status_files) }))
}
