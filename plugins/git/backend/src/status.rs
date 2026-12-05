//! `git.status` (wiki: Git plugin › The agent's tools): `git status --porcelain=v2 --branch -z`
//! parsed, with the operation in progress, the branches, the remotes and the recent commits.

use serde_json::{Value, json};

use crate::git::{Git, Repo};
use crate::history::{self, Commit};
use crate::limits::Limits;
use crate::paths::redact;

/// The recent commits `git.status` lists: a glance, `git.log` gives more.
pub const RECENT_COMMITS: usize = 5;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// The commit HEAD is at; None on an unborn branch.
    pub oid: Option<String>,
    /// The branch checked out; None when HEAD is detached.
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: Option<u64>,
    pub behind: Option<u64>,
    pub changes: Vec<Change>,
    pub conflicts: Vec<Conflict>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    /// The path before a rename or a copy.
    pub from: Option<String>,
    /// The index's letter against HEAD (`M`, `A`, `D`, `R`, `C`, `T`, `.` for none, `?` untracked).
    pub staged: char,
    /// The working folder's letter against the index, same letters.
    pub unstaged: char,
    pub submodule: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Conflict {
    pub path: String,
    /// git's two letters: `UU` both modified, `AA` both added, `DU` deleted by us…
    pub code: String,
}

/// Parses `git status --porcelain=v2 --branch -z` (entries separated by NUL; a rename's
/// original path is the next entry). Unknown lines are skipped.
pub fn parse(output: &[u8]) -> Status {
    let text = String::from_utf8_lossy(output);
    let mut entries = text.split('\0');
    let mut status = Status::default();
    while let Some(entry) = entries.next() {
        if let Some(header) = entry.strip_prefix("# ") {
            branch_header(&mut status, header);
            continue;
        }
        match entry.chars().next() {
            Some(kind @ ('1' | '2')) => status.changes.extend(change(entry, kind, &mut entries)),
            Some('u') => status.conflicts.extend(conflict(entry)),
            Some('?') => status.changes.extend(entry.strip_prefix("? ").map(untracked_change)),
            _ => {}
        }
    }
    status
}

/// A changed entry (`1` ordinary, `2` renamed or copied: its original path is the next entry); `None` when malformed.
fn change<'a>(entry: &str, kind: char, rest: &mut impl Iterator<Item = &'a str>) -> Option<Change> {
    let fields = if kind == '1' { 9 } else { 10 };
    let parts: Vec<&str> = entry.splitn(fields, ' ').collect();
    if parts.len() < fields {
        return None;
    }
    let from = if kind == '2' { rest.next().map(str::to_owned) } else { None };
    let mut letters = parts[1].chars();
    Some(Change {
        path: parts[fields - 1].to_owned(),
        from,
        staged: letters.next().unwrap_or('.'),
        unstaged: letters.next().unwrap_or('.'),
        submodule: parts[2].starts_with('S'),
    })
}

/// An unmerged entry; `None` when malformed.
fn conflict(entry: &str) -> Option<Conflict> {
    let parts: Vec<&str> = entry.splitn(11, ' ').collect();
    (parts.len() == 11).then(|| Conflict { path: parts[10].to_owned(), code: parts[1].to_owned() })
}

fn untracked_change(path: &str) -> Change {
    Change { path: path.to_owned(), from: None, staged: '?', unstaged: '?', submodule: false }
}

fn branch_header(status: &mut Status, header: &str) {
    let (key, value) = header.split_once(' ').unwrap_or((header, ""));
    match key {
        "branch.oid" if value != "(initial)" => status.oid = Some(value.to_owned()),
        "branch.head" if value != "(detached)" => status.branch = Some(value.to_owned()),
        "branch.upstream" => status.upstream = Some(value.to_owned()),
        "branch.ab" => {
            for part in value.split(' ') {
                if let Some(n) = part.strip_prefix('+') {
                    status.ahead = n.parse().ok();
                } else if let Some(n) = part.strip_prefix('-') {
                    status.behind = n.parse().ok();
                }
            }
        }
        _ => {}
    }
}

/// The operation a terminal left in progress, from the state files in the git directory (merge,
/// rebase, cherry-pick, revert, bisect).
pub fn operation(git: &Git, repo: &Repo) -> Option<&'static str> {
    let has = |name: &str| git.host().exists(&format!("{}/{name}", repo.git_dir));
    if has("rebase-merge") || has("rebase-apply") {
        Some("rebase")
    } else if has("MERGE_HEAD") {
        Some("merge")
    } else if has("CHERRY_PICK_HEAD") {
        Some("cherry-pick")
    } else if has("REVERT_HEAD") {
        Some("revert")
    } else if has("BISECT_LOG") {
        Some("bisect")
    } else {
        None
    }
}

/// `git.status`.
pub fn tool(git: &mut Git, repo: &Repo, limits: &Limits) -> Result<Value, String> {
    let raw = git.ok(&["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=normal"])?;
    let status = parse(&raw);
    let total = status.changes.len();
    let shown = &status.changes[..total.min(limits.max_status_files)];
    let changes: Vec<Value> = shown
        .iter()
        .map(|c| {
            let mut row = json!({ "path": c.path, "staged": c.staged.to_string(), "unstaged": c.unstaged.to_string() });
            if let Some(from) = &c.from {
                row["from"] = json!(from);
            }
            if c.submodule {
                row["submodule"] = json!(true);
            }
            row
        })
        .collect();
    let mut answer = json!({
        "top": repo.top,
        "branch": status.branch,
        "head": status.oid.as_deref().map(|oid| &oid[..oid.len().min(7)]),
        "detached": status.branch.is_none(),
        "unborn": repo.unborn,
        "upstream": status.upstream,
        "ahead": status.ahead,
        "behind": status.behind,
        "operation": operation(git, repo),
        "conflicts": status.conflicts.iter().map(|c| json!({ "path": c.path, "code": c.code })).collect::<Vec<_>>(),
        "changes": changes,
        "changesTotal": total,
        "truncated": total > shown.len(),
    });
    if total > shown.len() {
        answer["hint"] = json!(format!(
            "{total} changes, {} listed (the setting Files listed in Changes, maxStatusFiles): a folder that should be ignored (node_modules, target) belongs in .gitignore",
            shown.len()
        ));
    }
    answer["branches"] = branches(git, limits.commits_listed)?;
    answer["remotes"] = remotes(git)?;
    answer["commits"] = if repo.unborn {
        json!([])
    } else {
        json!(history::read(git, &["-n", &RECENT_COMMITS.to_string()], None)?.iter().map(Commit::to_json).collect::<Vec<_>>())
    };
    Ok(answer)
}

/// The local branches, at most `max`, each with its upstream.
fn branches(git: &mut Git, max: usize) -> Result<Value, String> {
    let raw = git.ok(&["for-each-ref", "--format=%(HEAD)%00%(refname:short)%00%(upstream:short)", "refs/heads"])?;
    let text = String::from_utf8_lossy(&raw);
    let all: Vec<Value> = text
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\0');
            let current = parts.next()? == "*";
            let name = parts.next()?;
            let upstream = parts.next().filter(|u| !u.is_empty());
            Some(json!({ "name": name, "current": current, "upstream": upstream }))
        })
        .collect();
    let total = all.len();
    let list: Vec<Value> = all.into_iter().take(max).collect();
    Ok(if total > list.len() { json!({ "list": list, "total": total, "truncated": true }) } else { json!(list) })
}

/// The remotes and their fetch URLs, without credentials.
fn remotes(git: &mut Git) -> Result<Value, String> {
    let raw = git.ok(&["remote", "-v"])?;
    let text = String::from_utf8_lossy(&raw);
    let mut list: Vec<Value> = Vec::new();
    for line in text.lines().filter(|l| l.ends_with("(fetch)")) {
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(url)) = (parts.next(), parts.next()) {
            list.push(json!({ "name": name, "url": redact(url) }));
        }
    }
    Ok(json!(list))
}
