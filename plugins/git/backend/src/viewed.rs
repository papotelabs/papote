//! The folder a view looks at (wiki: Git plugin › Worktrees › The worktree selector): the main
//! checkout, or a conversation's worktree the address names by its slug (`wt`). Every view
//! handler takes an optional `folder`, that slug: it is resolved only to `.papote/work/<slug>`
//! and only when `git worktree list` names a worktree there whose folder is present, never as a
//! path from the address; anything else answers `worktree-gone` and the view goes back to the
//! main checkout. The `worktrees` handler lists what the branch chip offers: the main checkout,
//! then each worktree git lists inside the workspace folder, with the record's conversation and
//! title (`worktree.rs`), and the records whose worktree git no longer lists, as gone.

use std::borrow::Cow;

use serde_json::{Value, json};

use crate::branches::PAPOTE_WORKTREES;
use crate::git::{Git, Kind, Refusal, Repo, WORKSPACE, open_repo};
use crate::limits::Limits;
use crate::paths::relative_to;
use crate::status;
use crate::worktree;

/// The handler that lists the worktrees.
pub const WORKTREES: &str = "worktrees";
/// The view handlers' argument naming the worktree looked at.
pub const FOLDER: &str = "folder";
/// The `worktrees` argument naming the one worktree to list: the chip and the Git tab only need the
/// row of the worktree looked at, and each row's counts cost a `git status` of its folder (about
/// half a second each, 12 s for 26 worktrees: past a view call's deadline once queued behind others).
pub const ONLY: &str = "only";
/// The time the counts of a whole list's rows share: once it is spent the later rows answer
/// `ahead` and `changed` as null, which the views draw as not known, and the list is whole all
/// the same. The backend answers one call at a time and a view's call has 15 s from when it is
/// sent, so a list that took the call's whole time (69 worktrees: 10.5 to 12 s) made every call
/// sent behind it time out. A list of one (`only`) keeps the call's time.
pub const COUNTS_MS: u64 = 3_000;

/// The `only` of a `worktrees` call: a worktree's slug, or None to list them all.
pub fn only_arg(params: &Value) -> Result<Option<&str>, String> {
    match params.get(ONLY) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(slug)) if worktree::is_slug(slug) => Ok(Some(slug)),
        Some(_) => Err(format!("{ONLY} must be a worktree's name, or null for every worktree")),
    }
}

/// Takes the optional `folder` out of a view call's params, so the handlers' own argument checks
/// never see it. Null or absent: the main checkout.
pub fn take_folder(params: &Value) -> Result<(Option<String>, Cow<'_, Value>), String> {
    match params.get(FOLDER) {
        None => Ok((None, Cow::Borrowed(params))),
        Some(Value::Null) | Some(Value::String(_)) => {
            let folder = params[FOLDER].as_str().map(str::to_owned);
            let mut rest = params.clone();
            if let Some(map) = rest.as_object_mut() {
                map.remove(FOLDER);
            }
            Ok((folder, Cow::Owned(rest)))
        }
        Some(_) => Err("folder must be a worktree's name, or null for the main checkout".to_owned()),
    }
}

fn gone(slug: &str) -> Refusal {
    Refusal { kind: Kind::WorktreeGone, message: format!("there is no worktree {PAPOTE_WORKTREES}{slug} any more: Git shows the main checkout") }
}

/// Opens the repository of the folder looked at: the main checkout, or the worktree of `folder`,
/// which the later commands of the call then run in.
pub fn open(git: &mut Git, workspace: &str, folder: Option<&str>) -> Result<Repo, Refusal> {
    let main = open_repo(git, workspace, workspace)?;
    let Some(slug) = folder else { return Ok(main) };
    if !worktree::is_slug(slug) {
        return Err(gone(slug));
    }
    let listed = worktree::list(git).map_err(|f| Refusal { kind: git.refused.unwrap_or(Kind::Failed), message: f.message })?;
    let relative = worktree::folder(slug);
    let present = git.host().exists(&format!("{WORKSPACE}/{relative}"));
    if !present || worktree::listed(&listed, workspace, slug).is_none_or(|l| l.prunable) {
        return Err(gone(slug));
    }
    let host = format!("{workspace}/{relative}");
    git.set_cwd(&format!("{WORKSPACE}/{relative}"), &host);
    open_repo(git, workspace, &host)
}

/// The slug of the worktree `git` runs in, None in the main checkout (or any other folder).
pub fn slug_of<'a>(git: &'a Git) -> Option<&'a str> {
    git.cwd.strip_prefix(WORKSPACE)?.strip_prefix('/')?.strip_prefix(PAPOTE_WORKTREES).filter(|slug| worktree::is_slug(slug))
}

/// The host path of the folder `git` runs in.
pub fn top_of(git: &Git, workspace: &str) -> String {
    match git.cwd.strip_prefix(WORKSPACE) {
        Some(rest) if rest.starts_with('/') => format!("{workspace}{rest}"),
        _ => workspace.to_owned(),
    }
}

/// One worktree of the list, before its counts are read.
struct Row {
    /// Its folder, relative to the workspace folder.
    path: String,
    /// Its slug when it is one of Papote's (`.papote/work/<slug>`).
    slug: Option<String>,
    /// The full name of the branch it has checked out.
    branch: Option<String>,
    /// The record's entry, `null` when it has none.
    entry: Value,
    gone: bool,
}

/// A full commit hash: what the record's `base` must be to be used.
fn is_hash(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The `worktrees` handler's answer: `{ state, main, worktrees, total }`, at most
/// `worktreesListed` worktrees, or only the worktree `only` names (none when there is no such
/// worktree nor record). `repo` is the main checkout's. The counts of a whole list's rows share
/// [`COUNTS_MS`].
pub fn worktrees(git: &mut Git, repo: &Repo, workspace: &str, limits: &Limits, only: Option<&str>) -> Result<Value, String> {
    let wanted = |slug: Option<&str>| only.is_none() || slug == only;
    let raw = git.ok(&["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=no"])?;
    let head = status::parse(&raw);
    let listed = worktree::list(git).map_err(|f| f.message)?;
    let mut record = worktree::read_record(git);
    crate::worktree_titles::retitle(git, &mut record);
    let mut rows = Vec::new();
    for l in &listed {
        // Outside the workspace folder is outside the grant; its top is the main checkout.
        let Some(path) = relative_to(&l.path, workspace).filter(|p| !p.is_empty()) else { continue };
        let slug = worktree::slug_of_path(&path).map(str::to_owned);
        if !wanted(slug.as_deref()) {
            continue;
        }
        let entry = slug.as_ref().and_then(|s| record.remove(s)).unwrap_or(Value::Null);
        let gone = l.prunable || !git.host().exists(&format!("{WORKSPACE}/{path}"));
        rows.push(Row { path, slug, branch: l.branch.clone(), entry, gone });
    }
    // A record git no longer lists: its conversation's worktree is gone. A tombstone was ended.
    rows.extend(record.into_iter().filter(|(slug, entry)| wanted(Some(slug.as_str())) && !worktree::is_removed(entry)).map(|(slug, entry)| Row {
        path: worktree::folder(&slug),
        slug: Some(slug),
        branch: None,
        entry,
        gone: true,
    }));
    let total = rows.len();
    rows.truncate(limits.worktrees_listed);
    let call = git.deadline();
    if only.is_none() {
        git.set_deadline(Some(git.sooner(COUNTS_MS)));
    }
    let worktrees: Vec<Value> = rows.iter().map(|row| row_json(git, workspace, repo.head.as_deref(), row)).collect();
    git.set_deadline(call);
    Ok(json!({
        "state": "ok",
        "main": {
            "branch": head.branch,
            "detached": head.branch.is_none(),
            "head": head.oid.as_deref().map(crate::git::short),
            "ahead": head.ahead,
            "behind": head.behind,
        },
        "worktrees": worktrees,
        "total": total,
    }))
}

fn row_json(git: &mut Git, workspace: &str, main_head: Option<&str>, row: &Row) -> Value {
    let text = |key: &str| row.entry[key].as_str().map(str::to_owned);
    let branch = row.branch.as_deref().map(|full| full.strip_prefix("refs/heads/").unwrap_or(full).to_owned());
    // Out of time ([`COUNTS_MS`], or the call's): the row is listed without its counts.
    let (ahead, changed) = if row.gone || git.spent() { (None, None) } else { counts(git, workspace, main_head, row) };
    json!({
        "slug": row.slug,
        "path": row.path,
        "papote": row.slug.is_some(),
        "conversation": text("conversation"),
        "title": text("title").filter(|t| !t.trim().is_empty()),
        "branch": branch,
        "base": start_of(&row.entry),
        "ahead": ahead,
        "changed": changed,
        "gone": row.gone,
    })
}

/// What a worktree started from, as its record says: `{ branch, commit }`, the branch it was made
/// from (null for a detached HEAD or a record that predates the field) and the full commit. Null
/// when there is no record, or it holds no valid commit.
fn start_of(entry: &Value) -> Value {
    match entry["base"].as_str().filter(|b| is_hash(b)) {
        Some(commit) => json!({ "branch": entry["baseBranch"].as_str().filter(|b| !b.is_empty()), "commit": commit }),
        None => Value::Null,
    }
}

/// The commits of the row's branch ahead of its base (the record's, else the main checkout's
/// HEAD) and its changed files (staged, unstaged, untracked, conflicted); None where git could
/// not say, so one slow worktree leaves its counts out rather than the list.
fn counts(git: &mut Git, workspace: &str, main_head: Option<&str>, row: &Row) -> (Option<u64>, Option<u64>) {
    let base = row.entry["base"].as_str().filter(|b| is_hash(b)).or(main_head);
    let ahead = match (base, row.branch.as_deref()) {
        (Some(base), Some(branch)) if branch.starts_with("refs/heads/") => {
            git.ok(&["rev-list", "--count", &format!("{base}..{branch}")]).ok().and_then(|out| String::from_utf8_lossy(&out).trim().parse().ok())
        }
        _ => None,
    };
    let host = format!("{workspace}/{}", row.path);
    git.set_cwd(&format!("{WORKSPACE}/{}", row.path), &host);
    let changed = git.ok(&["status", "--porcelain=v2", "-z", "--untracked-files=normal"]).ok().map(|out| {
        let status = status::parse(&out);
        u64::try_from(status.changes.len() + status.conflicts.len()).unwrap_or(u64::MAX)
    });
    git.set_cwd(WORKSPACE, workspace);
    (ahead, changed)
}
