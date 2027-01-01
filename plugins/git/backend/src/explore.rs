//! The handlers of the Git tab's History, Blame and Conflict views (wiki: Git plugin › The tab and
//! the panes): `history` (a page of the log, each commit with its parents and refs, for
//! `ui-commit-list`), `blame` (a whole file: its text and the runs of lines, for `ui-blame`),
//! `conflict` (the text of a file in conflict, for `ui-conflict`, or which side deleted it) and
//! `resolve` (writes the text the person chose back to the working folder; it stages nothing: the
//! pane's Stage button does, once the person says so; with `delete`, a file one side deleted is
//! deleted and so marked resolved).

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::blame::{self, BlameArgs};
use crate::git::{Git, Repo};
use crate::history;
use crate::limits::Limits;
use crate::sides::SIDE_MAX;

/// The handlers of this module.
pub const NAMES: [&str; 4] = ["history", "blame", "conflict", "resolve"];
/// The furthest `history` skips: a page is read with `--skip`, which walks what it skips.
pub const MAX_SKIP: u64 = 1_000_000;
/// Refs read for the commits of a page, at most.
const MAX_REFS: usize = 5_000;

/// The arguments of `history`, checked.
pub struct HistoryArgs {
    pub skip: usize,
    pub limit: Option<usize>,
    pub path: Option<String>,
    pub rev: Option<String>,
}

/// The branches, tags and HEAD that point at each commit, as `{ name, kind }`.
fn refs(git: &mut Git) -> Result<HashMap<String, Vec<Value>>, String> {
    let mut by_commit: HashMap<String, Vec<Value>> = HashMap::new();
    let raw = git.ok(&["for-each-ref", "--format=%(objectname)%09%(*objectname)%09%(refname)", "refs/heads", "refs/remotes", "refs/tags"])?;
    for line in String::from_utf8_lossy(&raw).lines().take(MAX_REFS) {
        let mut fields = line.split('\t');
        let (Some(object), Some(peeled), Some(name)) = (fields.next(), fields.next(), fields.next()) else { continue };
        let (kind, short) = if let Some(n) = name.strip_prefix("refs/heads/") {
            ("branch", n)
        } else if let Some(n) = name.strip_prefix("refs/remotes/") {
            if n.ends_with("/HEAD") {
                continue;
            }
            ("remote", n)
        } else if let Some(n) = name.strip_prefix("refs/tags/") {
            ("tag", n)
        } else {
            continue;
        };
        // An annotated tag names the commit it peels to.
        let commit = if peeled.is_empty() { object } else { peeled };
        by_commit.entry(commit.to_owned()).or_default().push(json!({ "name": short, "kind": kind }));
    }
    let head = git.run(&["rev-parse", "--verify", "-q", "HEAD^{commit}"], None)?;
    if head.exit_code == Some(0) {
        let hash = String::from_utf8_lossy(&head.stdout).trim().to_owned();
        by_commit.entry(hash).or_default().insert(0, json!({ "name": "HEAD", "kind": "head" }));
    }
    Ok(by_commit)
}

/// `history { skip?, limit?, path?, rev? }`: `{ commits, more, skip }`, newest first in topological
/// order (a parent after its children, as the graph needs), at most `commitsListed` of them.
/// With a `path` the log follows the file through renames and is not topologically ordered. A
/// shallow clone's oldest commit has `shallow: true` and the parents it names, which were not fetched.
pub fn history(git: &mut Git, repo: &Repo, limits: &Limits, args: &HistoryArgs) -> Result<Value, String> {
    if repo.unborn && args.rev.is_none() {
        return Ok(json!({ "commits": [], "more": false, "skip": args.skip }));
    }
    let limit = args.limit.map_or(limits.commits_listed, |n| n.min(limits.commits_listed)).max(1);
    let count = format!("-n{}", limit + 1);
    let skip = format!("--skip={}", args.skip);
    let mut options = vec![count.as_str(), skip.as_str()];
    options.push(if args.path.is_some() { "--follow" } else { "--topo-order" });
    options.push("--end-of-options");
    options.push(args.rev.as_deref().unwrap_or("HEAD"));
    let mut commits = history::read(git, &options, args.path.as_deref())?;
    let more = commits.len() > limit;
    commits.truncate(limit);
    let mut refs = refs(git)?;
    let mut rows = Vec::with_capacity(commits.len());
    for commit in &commits {
        let mut row = commit.to_json();
        row["refs"] = json!(refs.remove(&commit.hash).unwrap_or_default());
        // A commit listed with no parent is read again (a first commit, or a few in a shallow
        // clone): a shallow clone's oldest names parents that were not fetched.
        if let Some(parents) = history::cut_parents(git, &commit.hash, &commit.parents)? {
            row["parents"] = json!(parents);
            row["shallow"] = json!(true);
        }
        rows.push(row);
    }
    Ok(json!({ "commits": rows, "more": more, "skip": args.skip }))
}

/// The state of a file the views cannot draw: `{ state, message }`.
fn state(state: &str, message: String) -> Value {
    json!({ "state": state, "message": message })
}

/// A file of the working folder as text: Err with the answer to give when it is not one.
fn worktree_text(git: &mut Git, path: &str) -> Result<String, Value> {
    let name = format!("{}/{path}", git.cwd.trim_end_matches('/'));
    let Some(size) = git.host().file_size(&name) else {
        return Err(state("missing", format!("{path} is not a file in the working folder")));
    };
    if size > SIDE_MAX {
        return Err(state("too-large", format!("{path} is {} KB, too large to show (the limit is {} KB)", size / 1024, SIDE_MAX / 1024)));
    }
    let Some(bytes) = git.host().read(&name) else {
        return Err(state("missing", format!("{path} could not be read")));
    };
    if crate::paths::is_binary(&bytes) {
        return Err(state("binary", format!("{path} is a binary file")));
    }
    String::from_utf8(bytes).map_err(|_| state("binary", format!("{path} is not UTF-8 text")))
}

/// `blame { path }`: `{ state: "ok", path, text, rows }` for the saved file as it is in the working
/// folder (`rows` as `git.blame` gives them, `commit` null for lines not committed yet), or `{ state,
/// message }` when there is nothing to draw: `no-commits`, `missing`, `binary`, `too-large` (above
/// `maxBlameKB`), `untracked`.
pub fn blame_file(git: &mut Git, repo: &Repo, limits: &Limits, path: &str) -> Result<Value, String> {
    if repo.unborn {
        return Ok(state("no-commits", "this branch has no commits yet: there is nothing to blame".to_owned()));
    }
    let args = BlameArgs { path: path.to_owned(), start: None, end: None, rev: None, whitespace: limits.whitespace };
    let Ok(size) = blame::size_of(git, &args) else {
        return Ok(state("missing", format!("{path} is not a file in the working folder")));
    };
    if let Some(message) = blame::too_large(path, size, limits) {
        return Ok(state("too-large", message));
    }
    let text = match worktree_text(git, path) {
        Ok(text) => text,
        Err(answer) => return Ok(answer),
    };
    match blame::tool(git, repo, &args, limits) {
        Ok(answer) => {
            let answer = json!({ "state": "ok", "path": path, "text": text, "rows": answer["rows"] });
            Ok(match blame::too_many_rows(path, answer.to_string().len()) {
                Some(message) => state("too-large", message),
                None => answer,
            })
        }
        Err(message) if message.contains("no such path") => Ok(state("untracked", format!("{path} is not in git yet: there is nothing to blame"))),
        Err(message) => Err(message),
    }
}

/// The stages git holds for `path` while it is unmerged (1 the base, 2 ours, 3 theirs); empty when
/// it is not in conflict.
fn stages(git: &mut Git, path: &str) -> Result<Vec<u8>, String> {
    let raw = git.ok(&["ls-files", "-u", "-z", "--", path])?;
    // Each entry: `<mode> <object> <stage>\t<path>\0`.
    let mut stages: Vec<u8> =
        String::from_utf8_lossy(&raw).split('\0').filter_map(|entry| entry.split_once('\t')?.0.rsplit(' ').next()?.parse().ok()).collect();
    stages.sort_unstable();
    stages.dedup();
    Ok(stages)
}

/// Whether git lists `path` as unmerged (a conflict not marked resolved).
fn unmerged(git: &mut Git, path: &str) -> Result<bool, String> {
    Ok(!stages(git, path)?.is_empty())
}

/// How a conflicted path lacks a side, in git's own terms (`git status`): with the base (stage 1),
/// `deleted-by-us` (no stage 2), `deleted-by-them` (no stage 3) or `deleted-by-both` (neither);
/// without it, one side alone has the path, added or renamed there, as a rename conflict leaves
/// it: `added-by-us` (stage 2 alone) or `added-by-them` (stage 3 alone). Each with the side that
/// has no file there (`ours` HEAD, `theirs` the side merged in), the `deletedBy` views read. None
/// when both sides have it.
fn deleted_by(stages: &[u8]) -> Option<(&'static str, &'static str)> {
    let (base, ours, theirs) = (stages.contains(&1), stages.contains(&2), stages.contains(&3));
    match (base, ours, theirs) {
        (_, true, true) => None,
        (true, false, true) => Some(("deleted-by-us", "ours")),
        (true, true, false) => Some(("deleted-by-them", "theirs")),
        (true, false, false) => Some(("deleted-by-both", "ours")),
        (false, true, false) => Some(("added-by-us", "theirs")),
        (false, false, _) => Some(("added-by-them", "ours")),
    }
}

/// What to say of a path that lacks a side, as [`deleted_by`] named it.
fn lacking(path: &str, how: &str) -> String {
    match how {
        "deleted-by-us" => format!("{path} was deleted in HEAD and changed in the side merged in: keep it (git add) or delete it (git rm)"),
        "deleted-by-them" => format!("{path} was deleted in the side merged in and changed in HEAD: keep it (git add) or delete it (git rm)"),
        "deleted-by-both" => format!("{path} was deleted on both sides (each renamed it elsewhere, or deleted it): delete it (git rm) to mark it resolved"),
        "added-by-us" => {
            format!("{path} is only in HEAD, added or renamed there, and the side merged in has no file here: keep it (git add) or delete it (git rm)")
        }
        _ => format!("{path} is only in the side merged in, added or renamed there, and HEAD has no file here: keep it (git add) or delete it (git rm)"),
    }
}

/// `conflict { path }`: `{ state: "ok", path, text }`, the working folder's file with its markers;
/// `{ state: "deleted", path, deletedBy, how, exists, message }` when a side has no file at the path
/// (`how` as [`deleted_by`] names it; `deletedBy` `ours` or `theirs`, the side with no file there;
/// `exists` whether the working folder still has a file, which has no markers); or `{ state, message }`: `not-conflicted` (git has
/// no conflict on it), `missing`, `binary`, `too-large`.
pub fn conflict(git: &mut Git, path: &str) -> Result<Value, String> {
    let stages = stages(git, path)?;
    if stages.is_empty() {
        return Ok(state("not-conflicted", format!("{path} has no conflict")));
    }
    if let Some((how, side)) = deleted_by(&stages) {
        let name = format!("{}/{path}", git.cwd.trim_end_matches('/'));
        let exists = git.host().exists(&name);
        let message = lacking(path, how);
        return Ok(json!({ "state": "deleted", "path": path, "deletedBy": side, "how": how, "exists": exists, "message": message }));
    }
    Ok(match worktree_text(git, path) {
        Ok(text) => json!({ "state": "ok", "path": path, "text": text }),
        Err(answer) => answer,
    })
}

/// `resolve { path, delete: true }`: resolves a conflict where one side deleted the file by
/// deleting it (`git rm`, which also marks it resolved). `{ ok: true, path, size: 0, markers: 0,
/// deleted: true }`, or `{ ok: false, reason, message }`: `not-conflicted`, `not-deleted` (both
/// sides have the file: choose its text instead).
pub fn resolve_deleted(git: &mut Git, path: &str) -> Result<Value, String> {
    let refuse = |reason: &str, message: String| json!({ "ok": false, "reason": reason, "message": message });
    let stages = stages(git, path)?;
    if stages.is_empty() {
        return Ok(refuse("not-conflicted", format!("{path} has no conflict: nothing was deleted")));
    }
    if deleted_by(&stages).is_none() {
        return Ok(refuse("not-deleted", format!("both sides have {path}: choose its text instead of deleting it")));
    }
    let output = git.run(&["rm", "-q", "-f", "--", path], None)?;
    if output.exit_code != Some(0) {
        return Ok(refuse("failed", crate::git::failure("rm", &output)));
    }
    Ok(json!({ "ok": true, "path": path, "size": 0, "markers": 0, "deleted": true }))
}

/// How many conflicts `text` still has: lines that open one.
pub fn markers_left(text: &str) -> usize {
    text.lines().filter(|l| *l == "<<<<<<<" || l.starts_with("<<<<<<< ")).count()
}

/// `resolve { path, text }`: writes `text` over the conflicted file, as the person's choices made
/// it. `{ ok: true, path, size, markers }` (`markers`: conflicts the text still has), or `{ ok: false,
/// reason, message }`: `not-conflicted` (the file is not in conflict: nothing is written), `too-large`.
/// Never stages: the file stays in Conflicts until Stage marks it resolved.
pub fn resolve(git: &mut Git, path: &str, text: &str) -> Result<Value, String> {
    let refuse = |reason: &str, message: String| json!({ "ok": false, "reason": reason, "message": message });
    if text.len() as u64 > SIDE_MAX {
        return Ok(refuse("too-large", format!("the text is {} KB, above the {} KB a resolution may have", text.len() / 1024, SIDE_MAX / 1024)));
    }
    if !unmerged(git, path)? {
        return Ok(refuse("not-conflicted", format!("{path} has no conflict: it was not written")));
    }
    let name = format!("{}/{path}", git.cwd.trim_end_matches('/'));
    git.host().write(&name, text.as_bytes()).map_err(|e| format!("{path} could not be written: {e}"))?;
    Ok(json!({ "ok": true, "path": path, "size": text.len(), "markers": markers_left(text) }))
}
