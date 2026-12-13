//! The handlers the Git tab's views call (wiki: Git plugin › The tab and the panes):
//! `changes` and `badge` for the Changes pane, `file` for the diff view, `side.open` and
//! `side.read` for `ui-diff`, which reads each side itself, and `gutter`, the blame markers of
//! Files' editor (`gutter.rs`), all read-only; and the branch switcher's (slice G1b, [`WRITES`]):
//! `branches` (`branches.rs`), the writes `branch.switch`, `branch.create`, `branch.track`
//! (`switch.rs`) and `fetch` (`fetch.rs`), and slice G2's writes [`EDITS`]: `stage`, `unstage`,
//! `commit` and `push` (`edit.rs`); and the read-only comparison of two refs, `compare` and
//! `compare.file` (`compare.rs`), whose sides `side.open` reads as `ref: "commit"`; and the core's
//! `conversation.workingFolder` slot, `worktree.create` and `worktree.resolve` (`worktree.rs`,
//! [`worktree`]). A handler has 15 s in all (wiki:
//! Plugin runtime), so the git commands of one call share [`HANDLER_MS`]: each gets what is left,
//! at most `timeoutReadS`. A repository Git cannot read is an answer, not an error, for
//! `changes` (the pane draws the edge state) and `badge` (no badge).

use serde_json::{Value, json};

use papote_plugin_sdk::{Args, RpcError};

use crate::branches;
use crate::changes;
use crate::compare;
use crate::decorations;
use crate::edit;
use crate::explore;
use crate::fetch;
use crate::git::{Git, Refusal, Repo, WORKSPACE, deadline_in, open_repo};
use crate::gutter;
use crate::limits::{Limits, Whitespace};
use crate::linechanges::{self, HeadCache};
use crate::paths::{repo_path, revision};
use crate::sides::{self, FileArgs, Ref, Side, SideText};
use crate::switch;
use crate::worktree;

/// The time the git commands of one handler call share, leaving the rest of the 15 s.
pub const HANDLER_MS: u64 = 12_000;
/// The handlers, by name.
pub const NAMES: [&str; 23] = [
    "changes",
    "badge",
    "file",
    "side.open",
    "side.read",
    gutter::NAME,
    decorations::NAME,
    linechanges::NAME,
    "branches",
    "branch.switch",
    "branch.create",
    "branch.track",
    "fetch",
    "stage",
    "unstage",
    "commit",
    "push",
    "history",
    "blame",
    "conflict",
    "resolve",
    "compare",
    "compare.file",
];
/// The handlers that write: each answers `{ ok, … }`, and on success the branch list as `list`.
pub const WRITES: [&str; 4] = ["branch.switch", "branch.create", "branch.track", "fetch"];
/// The handlers of slice G2 (`edit.rs`) that write too: each answers `{ ok, … }`; `commit` and
/// `push`, which move HEAD or the remote branches, add the branch list as `list` on success. After
/// any success the views are told, as `changes` tells them.
pub const EDITS: [&str; 4] = ["stage", "unstage", "commit", "push"];

/// A side read last, kept for `side.read`'s parts.
pub struct Cached {
    key: String,
    side: SideText,
}

/// What the handlers keep between calls.
#[derive(Default)]
pub struct State {
    /// The fingerprint of the last `changes`: a new one is told to the views.
    pub fingerprint: Option<String>,
    /// The last sides read, at most two (a diff's pair).
    pub sides: Vec<Cached>,
    /// How many writes of `edit.rs` told the views: a notice with no fingerprint of its own.
    pub edits: u64,
    /// HEAD's text of the files the change bars were asked about (`linechanges.rs`).
    pub heads: HeadCache,
}

fn string<'a>(params: &'a Value, key: &str) -> Result<Option<&'a str>, String> {
    match &params[key] {
        Value::Null => Ok(None),
        Value::String(s) => Ok(Some(s)),
        _ => Err(format!("{key} must be a string")),
    }
}

fn path_arg(params: &Value, key: &str) -> Result<Option<String>, String> {
    string(params, key)?.map(repo_path).transpose()
}

fn line(params: &Value, key: &str) -> Result<usize, String> {
    params[key].as_u64().filter(|n| *n >= 1).and_then(|n| usize::try_from(n).ok()).ok_or_else(|| format!("{key} must be a line number from 1"))
}

fn whitespace(params: &Value, default: Whitespace) -> Result<Whitespace, String> {
    match string(params, "whitespace")? {
        None => Ok(default),
        Some(text) => Whitespace::parse(text).ok_or_else(|| format!("whitespace must be all, ignore-change, ignore-all or ignore-cr-at-eol, not {text}")),
    }
}

/// The answer of a handler whose repository Git cannot read.
pub fn refused(method: &str, refusal: Refusal) -> Result<Value, String> {
    match method {
        "changes" => Ok(json!({ "state": refusal.kind.name(), "message": refusal.message })),
        "badge" => Ok(json!({ "text": "" })),
        gutter::NAME | decorations::NAME | linechanges::NAME => Ok(json!({ "items": [] })),
        "branches" | "compare" => Ok(json!({ "state": refusal.kind.name(), "message": refusal.message })),
        _ if WRITES.contains(&method) || EDITS.contains(&method) => Ok(switch::refusal(refusal.kind.name(), refusal.message)),
        _ => Err(refusal.message),
    }
}

/// Runs handler `method` (one of [`NAMES`]) in the workspace folder, whose host path is `workspace`.
pub fn call(git: &mut Git, workspace: &str, limits: &Limits, state: &mut State, method: &str, params: &Value) -> Result<Value, String> {
    let repo = match open_repo(git, workspace, workspace) {
        Ok(repo) => repo,
        // The change bars echo `rev`, so the editor does not drop the answer as stale.
        Err(_) if method == linechanges::NAME => return Ok(linechanges::empty(params)),
        Err(refusal) => return refused(method, refusal),
    };
    match method {
        "changes" => {
            let filter = string(params, "filter")?.unwrap_or_default();
            match changes::changes(git, &repo, limits, filter) {
                Ok(answer) => Ok(answer),
                Err(message) => refused(method, git.refusal(message)),
            }
        }
        gutter::NAME => gutter::gutter(git, &repo, limits, params),
        decorations::NAME => decorations::decorations(git, limits),
        linechanges::NAME => linechanges::line_changes(git, &repo, limits, &mut state.heads, params),
        "badge" => changes::badge(git).or_else(|_| Ok(json!({ "text": "" }))),
        "file" => {
            let path = path_arg(params, "path")?.ok_or("path is required")?;
            let side = string(params, "side")?.and_then(Side::parse).ok_or("side must be staged, unstaged, untracked or conflict")?;
            let args = FileArgs { path, from: path_arg(params, "from")?, side, whitespace: whitespace(params, limits.whitespace)? };
            sides::file(git, &repo, limits, &args)
        }
        "side.open" | "side.read" => {
            let path = path_arg(params, "path")?.ok_or("path is required")?;
            let side = SideOf::parse(params)?;
            let key = format!("{}:{path}", side.key());
            if method == "side.open" {
                let text = side.read(git, &path)?;
                let answer = sides::open_answer(&text);
                keep(state, key, text);
                return Ok(answer);
            }
            let version = string(params, "version")?.ok_or("version is required")?;
            let (from, to) = (line(params, "from")?, line(params, "to")?);
            if let Some(cached) = state.sides.iter().find(|c| c.key == key && c.side.version == version) {
                return Ok(sides::read_answer(&cached.side, from, to));
            }
            let text = side.read(git, &path)?;
            if text.version != version {
                return Err(format!("changed: {path} changed since it was opened"));
            }
            let answer = sides::read_answer(&text, from, to);
            keep(state, key, text);
            Ok(answer)
        }
        "branches" => match branches::list(git, &repo, workspace, limits) {
            Ok(answer) => Ok(answer),
            Err(message) => refused(method, git.refusal(message)),
        },
        "history" => {
            let args = Args::new(params);
            args.only(&["skip", "limit", "path", "rev"])?;
            let skip = args.opt_int("skip", 0..=explore::MAX_SKIP)?.unwrap_or(0);
            let limit = args.opt_int("limit", 1..=u64::from(u32::MAX))?;
            let history = explore::HistoryArgs {
                skip: usize::try_from(skip).unwrap_or(0),
                limit: limit.and_then(|n| usize::try_from(n).ok()),
                path: args.opt_string("path")?.map(repo_path).transpose()?,
                rev: args.opt_string("rev")?.map(revision).transpose()?,
            };
            explore::history(git, &repo, limits, &history)
        }
        "blame" => {
            let args = Args::new(params);
            args.only(&["path"])?;
            explore::blame_file(git, &repo, limits, &repo_path(args.string("path")?)?)
        }
        "conflict" => {
            let args = Args::new(params);
            args.only(&["path"])?;
            explore::conflict(git, &repo_path(args.string("path")?)?)
        }
        "resolve" => {
            let args = Args::new(params);
            args.only(&["path", "text"])?;
            explore::resolve(git, &repo_path(args.string("path")?)?, args.string("text")?)
        }
        "compare" => {
            let args = Args::new(params);
            args.only(&["base", "head"])?;
            match compare::compare(git, limits, args.string("base")?, args.string("head")?) {
                Ok(answer) => Ok(answer),
                Err(message) => refused(method, git.refusal(message)),
            }
        }
        "compare.file" => {
            let args = Args::new(params);
            args.only(&["base", "head", "path", "from", "whitespace"])?;
            let file = compare::FileArgs {
                base: compare::commit_id(args.string("base")?)?,
                head: compare::commit_id(args.string("head")?)?,
                path: repo_path(args.string("path")?)?,
                from: args.opt_string("from")?.map(repo_path).transpose()?,
                whitespace: whitespace(params, limits.whitespace)?,
            };
            compare::file(git, limits, &file)
        }
        _ if WRITES.contains(&method) => Ok(write(git, &repo, workspace, limits, method, params)?),
        _ if EDITS.contains(&method) => edit_write(git, &repo, workspace, limits, method, params),
        _ => Err(format!("no handler {method}")),
    }
}

/// Adds the branch list as it is now to a write's answer.
fn with_list(git: &mut Git, workspace: &str, limits: &Limits, answer: &mut Value) {
    // HEAD may have moved: open_repo's unborn flag is read again.
    answer["list"] = match open_repo(git, workspace, workspace).map_err(String::from).and_then(|repo| branches::list(git, &repo, workspace, limits)) {
        Ok(list) => list,
        Err(message) => json!({ "state": git.refusal(message.clone()).kind.name(), "message": message }),
    };
}

/// Runs `stage`, `unstage`, `commit` or `push` (`edit.rs`); a bad call is an error, a refusal an answer.
fn edit_write(git: &mut Git, repo: &Repo, workspace: &str, limits: &Limits, method: &str, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    let answer = match method {
        "stage" => edit::stage(git, &edit::targets_of(&args)?),
        "unstage" => edit::unstage(git, repo, &edit::targets_of(&args)?),
        // The pane's commit is the person's: no conversation trailer.
        "commit" => edit::commit(git, repo, limits, &edit::commit_of(&args)?),
        _ => edit::push(git, repo, &edit::push_of(&args)?),
    };
    let mut answer = answer.unwrap_or_else(|refusal| refusal);
    if answer["ok"] == json!(true) && matches!(method, "commit" | "push") {
        with_list(git, workspace, limits, &mut answer);
    }
    Ok(answer)
}

/// The `changes` notice after a write of `edit.rs` that worked, whether or not what the pane
/// shows differs: the fingerprint of the repository as it is now (the repository at `top`), or,
/// when git cannot be asked any more (the call ran out of time), one of its own.
pub fn changed(git: &mut Git, workspace: &str, top: &str, limits: &Limits, state: &mut State) -> Value {
    let read = open_repo(git, workspace, top).map_err(String::from).and_then(|repo| changes::changes(git, &repo, limits, ""));
    state.edits += 1;
    let fingerprint = read.ok().and_then(|answer| answer["fingerprint"].as_str().map(str::to_owned)).unwrap_or_else(|| format!("edit-{}", state.edits));
    state.fingerprint = Some(fingerprint.clone());
    json!({ "fingerprint": fingerprint })
}

/// Runs a write of the branch switcher; on success adds the branch list as it is now.
fn write(git: &mut Git, repo: &Repo, workspace: &str, limits: &Limits, method: &str, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    let answer = match method {
        "branch.switch" => {
            args.only(&["branch"])?;
            switch::switch(git, repo, workspace, args.string("branch")?)
        }
        "branch.create" => {
            args.only(&["name"])?;
            switch::create(git, repo, args.string("name")?)
        }
        "branch.track" => {
            args.only(&["ref", "name"])?;
            switch::track(git, repo, args.string("ref")?, args.opt_string("name")?)
        }
        _ => {
            args.only(&["remote"])?;
            fetch::fetch(git, args.opt_string("remote")?)
        }
    };
    let mut answer = answer.unwrap_or_else(|refusal| refusal);
    if answer["ok"] == json!(true) {
        with_list(git, workspace, limits, &mut answer);
    }
    Ok(answer)
}

/// The side `side.open` and `side.read` read: one of the Changes diff's (`ref`: head, index,
/// worktree, empty), or a commit's of the comparison (`ref: "commit"` with its full hash `commit`).
enum SideOf {
    Change(Ref),
    Commit(String),
}

impl SideOf {
    fn parse(params: &Value) -> Result<Self, String> {
        match string(params, "ref")? {
            Some("commit") => Ok(Self::Commit(compare::commit_id(string(params, "commit")?.ok_or("commit is required with ref commit")?)?)),
            other => other.and_then(Ref::parse).map(Self::Change).ok_or_else(|| "ref must be head, index, worktree, empty or commit".to_owned()),
        }
    }

    fn key(&self) -> String {
        match self {
            Self::Change(side) => side.name().to_owned(),
            Self::Commit(commit) => format!("commit-{commit}"),
        }
    }

    fn read(&self, git: &mut Git, path: &str) -> Result<SideText, String> {
        match self {
            Self::Change(side) => sides::read_side(git, *side, path),
            Self::Commit(commit) => sides::read_object(git, &format!("{commit}:{path}")),
        }
    }
}

fn keep(state: &mut State, key: String, side: SideText) {
    state.sides.retain(|c| c.key != key);
    state.sides.push(Cached { key, side });
    if state.sides.len() > 2 {
        state.sides.remove(0);
    }
}

/// The `view.event` data that tells the views what the pane shows changed, when it did.
pub fn notice(state: &mut State, answer: &Value) -> Option<Value> {
    let fingerprint = answer["fingerprint"].as_str()?;
    if state.fingerprint.as_deref() == Some(fingerprint) {
        return None;
    }
    state.fingerprint = Some(fingerprint.to_owned());
    Some(json!({ "fingerprint": fingerprint }))
}

/// A git for a handler call: in the workspace folder, bounded by the call's time.
pub fn git_for<'a>(host: &'a mut dyn crate::host::Host, workspace: &str, timeout_ms: u32, deadline: std::time::Instant) -> Git<'a> {
    Git::new(host, WORKSPACE, vec![workspace.to_owned()], timeout_ms).until(Some(deadline))
}

/// The end of a handler call's time, from now: shorter for the handlers Files' `slot.call`
/// reaches (`gutter`, `decorations`, `line.changes`), longer for `worktree.create`, which the
/// core gives 60 s.
pub fn deadline(method: &str) -> std::time::Instant {
    deadline_in(match method {
        gutter::NAME | decorations::NAME | linechanges::NAME => gutter::GUTTER_MS,
        worktree::CREATE => worktree::CREATE_MS,
        _ => HANDLER_MS,
    })
}

/// Runs a handler of the core's `conversation.workingFolder` slot (one of [`worktree::NAMES`]) in
/// the workspace folder: `worktree.create`, whose checkout may take most of its time, and
/// `worktree.resolve`. A refusal is an error carrying its `reason` (`worktree.rs`).
pub fn worktree(git: &mut Git, workspace: &str, method: &str, params: &Value) -> Result<Value, RpcError> {
    if method == worktree::CREATE {
        git.set_timeout(u32::try_from(worktree::CREATE_MS).unwrap_or(u32::MAX));
        worktree::create(git, workspace, params)
    } else {
        worktree::resolve(git, workspace, params)
    }
}
