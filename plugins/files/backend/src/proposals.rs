//! Decision 13, "two writers": an agent's `edit` or `write` over a file the person has unsaved
//! edits in is not written; it becomes an inline proposal in the editor, which the person
//! accepts or rejects (wiki: Files plugin › files.edit; Code editor widget › Inline proposals).
//!
//! The Files tab tells the backend which files are dirty (`editor.dirty`, the wiki's "the view
//! relays"); the set lives in memory, so after a restart of the component it is empty until the
//! tab says again, and an edit is written (the editor's rebase then merges it or asks, decisions
//! 3 and 4: nothing is lost). A held edit is kept in `/data/proposals.json` until the person
//! settles it, so a view that was not running when it came finds it (`editor.proposals`) when
//! the file is next shown; the backend's `view.event` `proposal` is only a hint to look now.
//! Its changes are against the text of the file's version when the agent made it (`base`); the
//! proposed text is kept with the base texts ([`crate::bases`]) for a compare
//! (`proposal.open`, `proposal.read`).
//!
//! Cards are not settled: a plugin card's `ref` and `card.update` are not built (piece 13), and a
//! tool call carries no conversation (piece 1). The agent is told in the tool's answer that the
//! edit is pending.

use crate::bases::Bases;
use crate::edit::Planned;
use crate::editor::editor_text;
use crate::save::Change;
use crate::textdiff;
use crate::workspace::{opt_usize, version_of};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::PathBuf;

/// Settled proposals kept at most (for a compare after `stale`); the oldest go first.
const SETTLED_KEPT: usize = 32;
/// A pending proposal no one settled is dropped after this long, in seconds (a week): its file
/// was closed and never shown again, or changed past it.
const PENDING_KEPT_SECS: u64 = 7 * 24 * 60 * 60;

/// Seconds since 1970, by the system clock; 0 when it is before.
fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// How a proposal ended, or `pending`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pending,
    Accepted,
    Rejected,
    Stale,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Status::Pending => "pending",
            Status::Accepted => "accepted",
            Status::Rejected => "rejected",
            Status::Stale => "stale",
        }
    }

    fn parse(s: &str) -> Option<Status> {
        Some(match s {
            "pending" => Status::Pending,
            "accepted" => Status::Accepted,
            "rejected" => Status::Rejected,
            "stale" => Status::Stale,
            _ => return None,
        })
    }
}

/// An agent's edit held for the person.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub id: String,
    /// The root of the file ([`crate::workspace::Workspace::folder`]): empty for the workspace folder.
    pub folder: String,
    pub path: String,
    /// The file's version the changes start from.
    pub base: String,
    /// The version the file would have, whose text is kept in [`Bases`].
    pub after: String,
    pub changes: Vec<Change>,
    pub status: Status,
    /// When it was held, in seconds since 1970.
    pub at: u64,
}

impl Proposal {
    fn to_json(&self) -> Value {
        let mut v = json!({
            "id": self.id,
            "path": self.path,
            "base": self.base,
            "after": self.after,
            "changes": changes_json(&self.changes),
            "status": self.status.name(),
            "at": self.at,
        });
        if !self.folder.is_empty() {
            v["folder"] = json!(self.folder);
        }
        v
    }

    fn from_json(v: &Value) -> Option<Proposal> {
        let s = |k: &str| v[k].as_str().map(str::to_owned);
        Some(Proposal {
            id: s("id")?,
            // Kept before roots were: the workspace folder's.
            folder: s("folder").unwrap_or_default(),
            path: s("path")?,
            base: s("base")?,
            after: s("after")?,
            changes: crate::save::parse_changes(&v["changes"]).ok()?,
            status: Status::parse(v["status"].as_str()?)?,
            // Kept before `at` was: its week starts now.
            at: v["at"].as_u64().unwrap_or_else(now_secs),
        })
    }
}

/// A file's identity whatever root names it: its path from the workspace folder.
fn identity(folder: &str, path: &str) -> String {
    match (folder.is_empty(), path.is_empty()) {
        (true, _) => path.to_owned(),
        (false, true) => folder.to_owned(),
        (false, false) => format!("{folder}/{path}"),
    }
}

/// Whether the identity `id` is `target`, or inside the folder `target`.
fn is_under(id: &str, target: &str) -> bool {
    id == target || id.strip_prefix(target).is_some_and(|rest| rest.starts_with('/'))
}

/// The path from the root `folder` of the file whose identity is `id`; none when outside it.
fn in_root<'a>(folder: &str, id: &'a str) -> Option<&'a str> {
    if folder.is_empty() {
        Some(id)
    } else if id == folder {
        Some("")
    } else {
        id.strip_prefix(folder)?.strip_prefix('/')
    }
}

/// The changes as the widget takes them.
pub fn changes_json(changes: &[Change]) -> Value {
    Value::Array(changes.iter().map(|c| json!({ "from": c.from, "to": c.to, "insert": c.insert })).collect())
}

/// The dirty files and the proposals, each by its root's folder and its path in it.
#[derive(Debug)]
pub struct Proposals {
    file: PathBuf,
    dirty: HashSet<(String, String)>,
    list: Vec<Proposal>,
    next: u64,
    loaded: bool,
}

impl Proposals {
    /// Kept in `file` (`/data/proposals.json` in the component), read on first use.
    pub fn new(file: impl Into<PathBuf>) -> Proposals {
        Proposals {
            file: file.into(),
            dirty: HashSet::new(),
            list: Vec::new(),
            next: 1,
            loaded: false,
        }
    }

    fn load(&mut self) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        let Ok(text) = std::fs::read_to_string(&self.file) else { return };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            eprintln!("files: {} is not JSON; the proposals in it are dropped", self.file.display());
            return;
        };
        self.next = v["next"].as_u64().unwrap_or(1);
        self.list = v["proposals"]
            .as_array()
            .map(|l| l.iter().filter_map(Proposal::from_json).collect())
            .unwrap_or_default();
        let before = self.list.len();
        let now = now_secs();
        self.list
            .retain(|p| p.status != Status::Pending || now.saturating_sub(p.at) <= PENDING_KEPT_SECS);
        if self.list.len() != before {
            self.store();
        }
    }

    /// `from` (a file, or a folder and all in it) of the root `folder` was renamed or moved to
    /// `to`: its proposals and the unsaved-edits marks of `folder` follow it, whichever root named
    /// them. Each stays with its root while it is still inside it, else goes to `folder`. Another
    /// root's marks never move: [`Proposals::dirty_elsewhere`] refuses such a rename first.
    pub fn moved(&mut self, folder: &str, from: &str, to: &str) {
        self.load();
        let (from, to) = (identity(folder, from), identity(folder, to));
        let moved = |root: &str, path: &str| -> Option<(String, String)> {
            let id = identity(root, path);
            let now = if id == from {
                to.clone()
            } else {
                format!("{to}/{}", id.strip_prefix(&from)?.strip_prefix('/')?)
            };
            [root, folder]
                .into_iter()
                .find_map(|r| in_root(r, &now).map(|rest| (r.to_owned(), rest.to_owned())))
        };
        let mut changed = false;
        for p in &mut self.list {
            if let Some((root, path)) = moved(&p.folder, &p.path) {
                (p.folder, p.path) = (root, path);
                changed = true;
            }
        }
        self.dirty = self.dirty.drain().map(|(f, d)| moved(&f, &d).unwrap_or((f, d))).collect();
        if changed {
            self.store();
        }
    }

    /// `path` (a file, or a folder and all in it) of the root `folder` was deleted: its pending
    /// proposals are stale, whichever root named them, and the marks of `folder` go. Another
    /// root's marks stay until its buffer clears: its tab still holds the unsaved text, and an
    /// Undo brings the file back under it (the delete is refused first, `dirty_elsewhere`).
    pub fn gone(&mut self, folder: &str, path: &str) {
        self.load();
        let target = identity(folder, path);
        let under = |root: &str, p: &str| is_under(&identity(root, p), &target);
        let mut changed = false;
        for p in self.list.iter_mut().filter(|p| p.status == Status::Pending && under(&p.folder, &p.path)) {
            p.status = Status::Stale;
            changed = true;
        }
        self.dirty.retain(|(f, d)| f != folder || !under(f, d));
        if changed {
            self.forget_settled();
            self.store();
        }
    }

    fn store(&self) {
        let v = json!({ "next": self.next, "proposals": self.list.iter().map(Proposal::to_json).collect::<Vec<_>>() });
        if let Err(e) = crate::workspace::write_atomic(&self.file, v.to_string().as_bytes()) {
            eprintln!("files: could not keep the proposals in {}: {e}", self.file.display());
        }
    }

    /// Whether the Files tab has unsaved edits in `path` of the root `folder`, in whichever root
    /// it shows that file from.
    pub fn is_dirty(&self, folder: &str, path: &str) -> bool {
        self.dirty_in(folder, path).is_some()
    }

    /// The root the Files tab has unsaved edits in `path` of the root `folder` from, with the
    /// file's path in it: a worktree's file is `a.txt` in its own root and
    /// `.papote/work/<slug>/a.txt` in the workspace folder's, and both name one file.
    pub fn dirty_in(&self, folder: &str, path: &str) -> Option<(String, String)> {
        let exact = (folder.to_owned(), path.to_owned());
        if self.dirty.contains(&exact) {
            return Some(exact);
        }
        let id = identity(folder, path);
        self.dirty.iter().find(|(f, d)| identity(f, d) == id).cloned()
    }

    /// A file with unsaved edits at or under `path` of the root `folder` that the Files tab has
    /// in another root than `folder` (one not shown, whose buffer stays on its path): such a path
    /// is not renamed from `folder`, since that buffer and its mark would part.
    pub fn dirty_elsewhere(&self, folder: &str, path: &str) -> Option<(String, String)> {
        let target = identity(folder, path);
        self.dirty.iter().find(|(f, d)| f != folder && is_under(&identity(f, d), &target)).cloned()
    }

    /// `editor.dirty { path, dirty }` of a file of the root `folder` (the one the view shows),
    /// from the view at each flip.
    pub fn set_dirty(&mut self, folder: &str, params: &Value) -> Result<Value, String> {
        let args = Args::new(params);
        args.only_for(&["path", "dirty"], "this tool")?;
        let path = args.string("path")?;
        if args.flag("dirty")? {
            self.dirty.insert((folder.to_owned(), path.to_owned()));
        } else {
            self.dirty.remove(&(folder.to_owned(), path.to_owned()));
        }
        Ok(json!({}))
    }

    /// Holds `planned`, a change of the file `path` of the root `folder` (where the Files tab has
    /// it dirty, [`Proposals::dirty_in`]), as a proposal: the agent's answer, with `pending: true`.
    pub fn hold(&mut self, (folder, path): (&str, &str), planned: Planned, bases: &Bases) -> Result<Value, String> {
        self.load();
        let rel = planned.rel.clone();
        let (before, after) = (editor_text(&planned.before), editor_text(&planned.after));
        let Some(changes) = textdiff::changes(&before, &after) else {
            return Err(format!(
                "{rel} has unsaved edits in the Files tab, and this change is too large to show the person as a proposal; nothing was changed"
            ));
        };
        let (base, after_v) = (version_of(&planned.before), version_of(&planned.after));
        bases.keep(&base, &before);
        bases.keep(&after_v, &after);
        let id = format!("p{}", self.next);
        self.next += 1;
        self.list.push(Proposal {
            id: id.clone(),
            folder: folder.to_owned(),
            path: path.to_owned(),
            base: base.clone(),
            after: after_v,
            changes,
            status: Status::Pending,
            at: now_secs(),
        });
        self.store();
        let mut answer = planned.answer;
        answer["pending"] = json!(true);
        answer["version"] = json!(base);
        answer["note"] = json!(format!(
            "{rel} has unsaved edits in the Files tab, so this change was not written: it is shown to the person as a proposal to accept or reject. The file on disk is unchanged (version {base}); do not make the change again."
        ));
        Ok(answer)
    }

    /// `editor.proposals { path }`: the pending proposals of `path` of the root `folder` (the one
    /// the view shows), oldest first.
    pub fn pending(&mut self, folder: &str, params: &Value) -> Result<Value, String> {
        self.load();
        let args = Args::new(params);
        args.only_for(&["path"], "this tool")?;
        let path = args.string("path")?;
        let list: Vec<Value> = self
            .list
            .iter()
            .filter(|p| p.folder == folder && p.path == path && p.status == Status::Pending)
            .map(|p| json!({ "id": p.id, "base": p.base, "changes": changes_json(&p.changes) }))
            .collect();
        Ok(json!({ "proposals": list }))
    }

    /// `editor.proposal { id, outcome }`: the person settled it (the widget's `proposal` event).
    pub fn settle(&mut self, params: &Value) -> Result<Value, String> {
        self.load();
        let args = Args::new(params);
        args.only_for(&["id", "outcome"], "this tool")?;
        let id = args.string("id")?;
        let outcome = args.string("outcome")?;
        let status = match Status::parse(outcome) {
            Some(s) if s != Status::Pending => s,
            _ => return Err(format!("outcome {outcome:?}: give accepted, rejected or stale")),
        };
        let Some(p) = self.list.iter_mut().find(|p| p.id == id) else {
            return Ok(json!({ "known": false }));
        };
        p.status = status;
        self.forget_settled();
        self.store();
        Ok(json!({ "known": true }))
    }

    fn forget_settled(&mut self) {
        let settled = self.list.iter().filter(|p| p.status != Status::Pending).count();
        let mut extra = settled.saturating_sub(SETTLED_KEPT);
        self.list.retain(|p| {
            let drop = extra > 0 && p.status != Status::Pending;
            if drop {
                extra -= 1;
            }
            !drop
        });
    }

    /// A proposal by id.
    pub fn get(&mut self, id: &str) -> Option<&Proposal> {
        self.load();
        self.list.iter().find(|p| p.id == id)
    }
}

/// The text a proposal would give, for a compare: `proposal.open { id }` answers as
/// `editor.open` does, read-only; `proposal.read { id, version, from, to }` as `editor.read`.
pub fn source(proposals: &mut Proposals, bases: &Bases, method: &str, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    let id = args.string("id")?;
    let p = proposals.get(id).ok_or_else(|| format!("no proposal {id}"))?;
    let text = bases.get(&p.after).ok_or_else(|| format!("the text of proposal {id} is no longer kept"))?;
    let version = p.after.clone();
    if method == "open" {
        args.only_for(&["id"], "this tool")?;
        let lines = text.split('\n').count();
        let mut answer =
            json!({ "version": version, "size": text.len(), "lines": lines, "eol": "\n", "encoding": "utf-8", "mode": "buffer", "readOnly": true });
        if text.len() as u64 <= crate::editor::INLINE_BYTES {
            answer["text"] = json!(text);
        }
        return Ok(answer);
    }
    args.only_for(&["id", "version", "from", "to"], "this tool")?;
    if args.string("version")? != version {
        return Err(format!("changed: proposal {id} is another text now"));
    }
    let from = opt_usize(&args, "from", 1)?.ok_or("from is required")?;
    let to = opt_usize(&args, "to", 1)?.ok_or("to is required")?;
    let mut out = String::new();
    let mut last = from - 1;
    for (i, line) in text.split('\n').enumerate().skip(from - 1).take(to.saturating_sub(from) + 1) {
        if i + 1 > from && out.len() + line.len() + 1 > crate::editor::PART_BYTES {
            break;
        }
        if i + 1 > from {
            out.push('\n');
        }
        out.push_str(line);
        last = i + 1;
    }
    Ok(json!({ "version": version, "from": from, "to": last, "text": out }))
}
