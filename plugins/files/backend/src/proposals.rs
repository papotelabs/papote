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
    pub path: String,
    /// The file's version the changes start from.
    pub base: String,
    /// The version the file would have, whose text is kept in [`Bases`].
    pub after: String,
    pub changes: Vec<Change>,
    pub status: Status,
}

impl Proposal {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "path": self.path,
            "base": self.base,
            "after": self.after,
            "changes": changes_json(&self.changes),
            "status": self.status.name(),
        })
    }

    fn from_json(v: &Value) -> Option<Proposal> {
        let s = |k: &str| v[k].as_str().map(str::to_owned);
        Some(Proposal {
            id: s("id")?,
            path: s("path")?,
            base: s("base")?,
            after: s("after")?,
            changes: crate::save::parse_changes(&v["changes"]).ok()?,
            status: Status::parse(v["status"].as_str()?)?,
        })
    }
}

/// The changes as the widget takes them.
pub fn changes_json(changes: &[Change]) -> Value {
    Value::Array(changes.iter().map(|c| json!({ "from": c.from, "to": c.to, "insert": c.insert })).collect())
}

/// The dirty files and the proposals.
#[derive(Debug)]
pub struct Proposals {
    file: PathBuf,
    dirty: HashSet<String>,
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
    }

    fn store(&self) {
        let v = json!({ "next": self.next, "proposals": self.list.iter().map(Proposal::to_json).collect::<Vec<_>>() });
        if let Err(e) = crate::workspace::write_atomic(&self.file, v.to_string().as_bytes()) {
            eprintln!("files: could not keep the proposals in {}: {e}", self.file.display());
        }
    }

    /// Whether the Files tab has unsaved edits in `path`.
    pub fn is_dirty(&self, path: &str) -> bool {
        self.dirty.contains(path)
    }

    /// `editor.dirty { path, dirty }`, from the view at each flip.
    pub fn set_dirty(&mut self, params: &Value) -> Result<Value, String> {
        let args = Args::new(params);
        args.only_for(&["path", "dirty"], "this tool")?;
        let path = args.string("path")?;
        if args.flag("dirty")? {
            self.dirty.insert(path.to_owned());
        } else {
            self.dirty.remove(path);
        }
        Ok(json!({}))
    }

    /// Holds `planned` as a proposal: the agent's answer, with `pending: true`.
    pub fn hold(&mut self, planned: Planned, bases: &Bases) -> Result<Value, String> {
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
            path: rel.clone(),
            base: base.clone(),
            after: after_v,
            changes,
            status: Status::Pending,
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

    /// `editor.proposals { path }`: the pending proposals of `path`, oldest first.
    pub fn pending(&mut self, params: &Value) -> Result<Value, String> {
        self.load();
        let args = Args::new(params);
        args.only_for(&["path"], "this tool")?;
        let path = args.string("path")?;
        let list: Vec<Value> = self
            .list
            .iter()
            .filter(|p| p.path == path && p.status == Status::Pending)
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
