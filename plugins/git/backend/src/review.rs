//! The Review panel's backend: a set of changes to go through, and the files the person marked
//! Reviewed. Read-only on the working folder; the only things written are the refs
//! `refs/papote/review/pr-<n>` and `pr-<n>-base` a pull request's review fetches, and the marks.
//!
//! **Sources** (`source`, an object with a `kind`):
//! - `{ kind: "pr", number, remote?, base? }`: an open pull request of the repository's GitHub remote
//!   (`origin`, else the only remote). Opening it asks GitHub for the pull request, then fetches its
//!   head (`refs/pull/<n>/head`) and its base branch, and compares from their merge base, as
//!   `compare` does. `base`, a ref the person chose, takes the place of its base branch.
//! - `{ kind: "branches", base, head, uncommitted? }`: two refs, as `compare` takes them. With
//!   `uncommitted: true` the head side also holds the folder's uncommitted changes (as `folder`
//!   does), and `head` must be what that folder has checked out.
//! - `{ kind: "folder", base }`: the folder looked at (the main checkout, or the worktree the call's
//!   `folder` names, `viewed.rs`), working tree included (staged, unstaged, untracked), against the
//!   merge base of `base` and HEAD.
//!
//! Any source may carry `folder`, a worktree's slug (the one the `worktrees` answer gives; absent:
//! the main checkout, or the call's own `folder`). `handlers.rs` opens that worktree for the call and
//! refuses a slug that names none, never a path.
//!
//! **Handlers**: `review.pulls { remote? }`, `review.open { source }`, `review.file { source, path,
//! from?, whitespace? }` and `review.mark { source, path, reviewed }`, whose kept mark is told to
//! the views as `review.marked`; `review.share { … }` relays what the Review pane and the screen in
//! the tab tell each other (`plugin.rs`). The branches and worktrees to pick from are the existing
//! `branches` and `worktrees` handlers.
//!
//! **Marks.** A review is identified by its key: `pr:<n>` (`pr:<n>:<base>` on a chosen base),
//! `branches:<base>...<head>` or `folder:<worktree slug, empty for the main checkout>:<base>`.
//! Marking a file keeps its content identity then: the blob id of the head side (`<head>:<path>`),
//! or for a working-folder file the blob id of its content (`git hash-object`); `deleted` for a
//! file the head side lacks. They are kept per repository in `.git/papote-review.json`, so they
//! survive restarts. A listing never writes: it compares each marked file's current identity with
//! the stored one, `reviewed` when they are the same and `modified` when not (the mark stays until
//! the file is marked again or unmarked, and holds again if the content returns to what was
//! reviewed).

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::branches;
use crate::compare::{self, FileArgs};
use crate::fetch::pick_for;
use crate::git::{Git, Repo};
use crate::github::{self, Repository};
use crate::limits::{Limits, Whitespace};
use crate::network;
use crate::paths::repo_path;
pub use crate::review_fold::FOLD_TEST;
use crate::review_fold::{self, fold_test};
use crate::review_folder::{folder_file, folder_list};
pub use crate::review_marks::review_state;
use crate::review_marks::{identities, now, read_checked, read_record, write_record};
use crate::switch::{not_run, refusal};
use crate::viewed;
use crate::worktree;

/// `review.pulls`: the open pull requests.
pub const PULLS: &str = "review.pulls";
/// `review.open`: a source's files with their review states.
pub const OPEN: &str = "review.open";
/// `review.file`: one file's diff.
pub const FILE: &str = "review.file";
/// `review.mark`: marks a file Reviewed, or unmarks it.
pub const MARK: &str = "review.mark";
pub use crate::review_ahead::AHEAD;
pub use crate::review_started::STARTED;
/// The handlers of this module.
pub const NAMES: [&str; 7] = [PULLS, OPEN, FILE, MARK, FOLD_TEST, STARTED, AHEAD];
/// `review.share`: what the Review pane tells the Review screen in the tab, or the screen the pane
/// (the list's filter and options, a read again, an ask for the list), relayed to the plugin's views
/// in every window as the notice [`SHARED`]: two views have no other way to each other. The views
/// tag each message with the review it is about and drop the others; a file is opened through the
/// window's own address, not here. Nothing is read nor kept.
pub const SHARE: &str = "review.share";
/// The notice of [`SHARE`].
pub const SHARED: &str = "review.shared";
/// The notice of a mark kept: [`mark`]'s answer, so that the pane and the screen both follow it.
pub const MARKED: &str = "review.marked";
/// The most a [`SHARE`] carries, in bytes of its JSON: far under a notice's 64 KiB.
pub const SHARE_MAX: usize = 4 * 1024;

/// What [`SHARE`] relays: its params but the call's `folder`, an object of at most [`SHARE_MAX`].
pub fn share(params: &Value) -> Result<Value, String> {
    let mut data = params.as_object().cloned().ok_or("review.share takes an object")?;
    data.remove("folder");
    let size = serde_json::to_string(&data).map_err(|e| e.to_string())?.len();
    if size > SHARE_MAX {
        return Err(format!("review.share carries at most {SHARE_MAX} bytes, not {size}"));
    }
    Ok(Value::Object(data))
}
/// The marks' file, inside the repository's `.git` folder.
pub const RECORD: &str = ".git/papote-review.json";
/// Where a pull request's fetched refs live.
pub const REFS: &str = "refs/papote/review";
/// How long fetching a pull request may take.
const FETCH_MS: u32 = 10_000;

/// What is reviewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// `base`: the base the person chose instead of the pull request's own; the head is still the
    /// commit fetched into `refs/papote/review/pr-<n>`, never a branch of the head's name.
    Pull {
        number: u64,
        remote: Option<String>,
        base: Option<String>,
    },
    /// `uncommitted`: the head side also holds the uncommitted changes of the folder looked at, so
    /// `head` must be what that folder has checked out.
    Branches {
        base: String,
        head: String,
        uncommitted: bool,
    },
    Folder {
        base: String,
    },
}

impl Source {
    /// Whether the head side is the working folder.
    pub(crate) fn working(&self) -> bool {
        matches!(self, Source::Folder { .. } | Source::Branches { uncommitted: true, .. })
    }
}

/// The worktree a source names, if it does: `source.folder`, a slug (never a path). `handlers.rs`
/// opens the repository of that worktree for the call, refusing a slug no worktree has.
pub fn folder_of(params: &Value) -> Result<Option<String>, String> {
    match &params["source"]["folder"] {
        Value::Null => Ok(None),
        Value::String(slug) if worktree::is_slug(slug) => Ok(Some(slug.clone())),
        _ => Err("source.folder must be a worktree's name, or null for the main checkout".to_owned()),
    }
}

/// Reads a call's `source`; Err says what is wrong with it.
pub fn parse_source(source: &Value) -> Result<Source, String> {
    let name = |key: &str| -> Result<String, String> { compare::ref_name(source[key].as_str().ok_or_else(|| format!("source.{key} must be a string"))?) };
    match source["kind"].as_str() {
        Some("pr") => {
            let number = source["number"].as_u64().filter(|n| *n >= 1).ok_or("source.number must be a pull request's number")?;
            let remote = match &source["remote"] {
                Value::Null => None,
                Value::String(remote) => Some(remote.clone()),
                _ => return Err("source.remote must be a remote's name".to_owned()),
            };
            let base = if source["base"].is_null() { None } else { Some(name("base")?) };
            Ok(Source::Pull { number, remote, base })
        }
        Some("branches") => {
            let uncommitted = match &source["uncommitted"] {
                Value::Null => false,
                Value::Bool(flag) => *flag,
                _ => return Err("source.uncommitted must be true or false".to_owned()),
            };
            Ok(Source::Branches { base: name("base")?, head: name("head")?, uncommitted })
        }
        Some("folder") => Ok(Source::Folder { base: name("base")? }),
        _ => Err("source.kind must be pr, branches or folder".to_owned()),
    }
}

/// The review's key in the marks' file.
pub fn key_of(git: &Git, source: &Source) -> String {
    match source {
        Source::Pull { number, base: None, .. } => format!("pr:{number}"),
        Source::Pull { number, base: Some(base), .. } => format!("pr:{number}:{base}"),
        Source::Branches { base, head, uncommitted: false } => format!("branches:{base}...{head}"),
        Source::Branches { base, head, uncommitted: true } => format!("branches:{base}...{head}+uncommitted:{}", viewed::slug_of(git).unwrap_or_default()),
        Source::Folder { base } => format!("folder:{}:{base}", viewed::slug_of(git).unwrap_or_default()),
    }
}

/// The refs a pull request's head and base are fetched into.
pub fn pull_refs(number: u64) -> (String, String) {
    (format!("{REFS}/pr-{number}"), format!("{REFS}/pr-{number}-base"))
}

/// The answer of a review whose worktree `slug` git no longer lists: the screen says so.
pub fn gone(slug: &str) -> Value {
    let message = format!("the worktree {} was removed, so this review has nothing left to read", worktree::folder(slug));
    json!({ "state": "worktree-gone", "message": message })
}

fn refused(mut answer: Value) -> Value {
    answer["state"] = json!("refused");
    answer
}

fn say(reason: &str, message: impl Into<String>) -> Value {
    refused(refusal(reason, message))
}

// ---- the sides of a review ----

/// A source resolved to commits.
pub(crate) struct Target {
    pub(crate) base_name: String,
    pub(crate) head_name: String,
    /// The base's commit, as `compare::resolve` found it.
    pub(crate) base: String,
    pub(crate) merge_base: String,
    /// The head's commit; None for the working folder.
    pub(crate) head: Option<String>,
}

/// Resolves `source` in the folder `git` runs in; the inner Err is the state answer a view draws
/// (`missing-ref`, `bad-ref`, `no-merge-base`, `refused`).
pub(crate) fn target(git: &mut Git, source: &Source) -> Result<Result<Target, Value>, String> {
    let (base_name, head_name) = match source {
        Source::Pull { number, base: chosen, .. } => {
            let (head, base) = pull_refs(*number);
            (chosen.clone().unwrap_or(base), head)
        }
        Source::Branches { base, head, .. } => (base.clone(), head.clone()),
        Source::Folder { base } => (base.clone(), "HEAD".to_owned()),
    };
    let mut sides = match compare::resolve_sides(git, &base_name, &head_name)? {
        Ok(sides) => sides,
        Err(answer) => return Ok(Err(answer)),
    };
    let (_, head) = sides.pop().unwrap_or_default();
    let (_, base) = sides.pop().unwrap_or_default();
    let Some(merge_base) = compare::merge_base(git, &base.commit, &head.commit)? else {
        return Ok(Err(
            json!({ "state": "no-merge-base", "message": format!("{base_name} and {head_name} have no common history: there is no merge base to review from") }),
        ));
    };
    if matches!(source, Source::Branches { uncommitted: true, .. }) {
        let checked_out = git.ok(&["rev-parse", "--verify", "--end-of-options", "HEAD^{commit}"])?;
        if String::from_utf8_lossy(&checked_out).trim() != head.commit {
            return Ok(Err(say(
                "head-not-checked-out",
                format!("{head_name} is not what the folder has checked out: its uncommitted changes belong to another commit"),
            )));
        }
    }
    let head = if source.working() { None } else { Some(head.commit) };
    Ok(Ok(Target { base_name, head_name, base: base.commit, merge_base, head }))
}

// ---- GitHub ----

/// The GitHub repository of the remote asked for (else `origin`, else the only one), with its URLs.
pub(crate) fn github_remote(git: &mut Git, asked: Option<&str>) -> Result<(String, Vec<String>, Repository), Value> {
    let names = branches::remote_names(git).map_err(|m| not_run(git, m))?;
    let remote = pick_for(&names, asked, "list pull requests of")?;
    let urls = network::urls(git, &remote, false).map_err(|m| not_run(git, m))?;
    let repository = github::repository_of(&urls, &remote)?;
    Ok((remote, urls, repository))
}

/// Fetches pull request `number`'s head and its `base` branch into [`pull_refs`].
pub fn fetch_pull(git: &mut Git, remote: &str, urls: &[String], number: u64, base: &str) -> Result<(), Value> {
    if compare::ref_name(base).is_err() {
        return Err(refusal("invalid-base", format!("{base:?} is not a branch's name")));
    }
    let (head_ref, base_ref) = pull_refs(number);
    let head_spec = format!("+refs/pull/{number}/head:{head_ref}");
    let base_spec = format!("+refs/heads/{base}:{base_ref}");
    git.set_timeout(FETCH_MS);
    let work = crate::activity::begin("review-fetch", format!("Fetching pull request #{number}"));
    let out = network::run(git, urls, false, &["fetch", "--no-tags", "--recurse-submodules=no", "--end-of-options", remote, &head_spec, &base_spec])
        .map_err(|m| not_run(git, m))?;
    if out.exit_code != Some(0) {
        return Err(network::failed("fetch", &out, remote));
    }
    work.done();
    Ok(())
}

/// `review.pulls { remote? }`: `{ state: "ok", repository, remote, pulls: [{ number, title, author,
/// head, base, draft, url }], more }`, newest first, or a refusal.
pub fn pulls(git: &mut Git, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only(&["remote"])?;
    let (remote, _, repository) = match github_remote(git, args.opt_string("remote")?) {
        Ok(found) => found,
        Err(answer) => return Ok(refused(answer)),
    };
    let response = match git.http(&github::pulls_request(&repository)) {
        Ok(response) => response,
        Err(error) => return Ok(refused(github::unanswered(&error, false))),
    };
    Ok(match github::pulls(&response, &repository) {
        Ok(list) => json!({ "state": "ok", "repository": repository.slug(), "remote": remote, "more": list.len() >= github::PULLS_PAGE, "pulls": list }),
        Err(answer) => refused(answer),
    })
}

// ---- the file list ----

/// `review.open { source, path? }`: `{ state: "ok", key, source, base, head, mergeBase, files: [{ path,
/// letter, added, removed, binary?, from?, untracked?, folded?: { reason: "pattern" | "rename" |
/// "large", pattern? }, review, id, reviewedAt? }], total, listed,
/// truncated, more, added, removed, counts: { unreviewed, reviewed, modified }, pull?, commit? }`.
/// `commit`: the source is one commit (`history::one_commit`), its facts. `review` is the
/// file's state, `id` its current identity. `path` is the file the screen opens on: when it is one
/// of the files changed, its row is among `files` even past `maxStatusFiles` (`compare::capped`).
/// `more`: git's own list was cut, so there are files `total` does not count. A working-folder
/// source also answers `uncounted`: how many untracked files have their lines in no total
/// (`folder_list`). Other states
/// (`missing-ref`, `bad-ref`, `no-merge-base`, `refused`) say why in `message`; `shallow` (one
/// commit whose parent a shallow clone did not fetch) also has `commit`.
pub fn open(git: &mut Git, limits: &Limits, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only(&["source", "path"])?;
    let source = parse_source(&params["source"])?;
    let keep = args.opt_string("path")?.map(repo_path).transpose()?;
    let keep = keep.as_deref();
    let mut pull = None;
    if let Source::Pull { number, remote, .. } = &source {
        let fetched = github_remote(git, remote.as_deref()).and_then(|(remote, urls, repository)| {
            let response = git.http(&github::pull_request(&repository, *number)).map_err(|e| github::unanswered(&e, false))?;
            let row = github::pull(&response, &repository, *number)?;
            fetch_pull(git, &remote, &urls, *number, row["base"].as_str().unwrap_or_default())?;
            Ok(row)
        });
        git.set_timeout(limits.timeout_read_ms);
        match fetched {
            Ok(row) => pull = Some(row),
            Err(answer) => return Ok(refused(answer)),
        }
    }
    // One commit whose parent a shallow clone lacks: said, never every file as added.
    if let Source::Branches { base, head, uncommitted: false } = &source
        && let Some(answer) = crate::history::shallow_review(git, base, head)?
    {
        return Ok(answer);
    }
    let t = match target(git, &source)? {
        Ok(t) => t,
        Err(answer) => return Ok(answer),
    };
    let mut out = if source.working() { folder_list(git, limits, &t, keep)? } else { compare::compare(git, limits, &t.base_name, &t.head_name, keep)? };
    if out["state"] != json!("ok") {
        return Ok(out);
    }
    if let Some(row) = &pull {
        // A base the person chose is named as chosen; the pull request's own by its branch.
        if matches!(source, Source::Pull { base: None, .. }) {
            out["base"]["ref"] = row["base"].clone();
        }
        out["head"]["ref"] = row["head"].clone();
        out["pull"] = row.clone();
    }
    let mut files = out["files"].as_array().cloned().unwrap_or_default();
    let paths: Vec<String> = files.iter().filter_map(|f| f["path"].as_str().map(str::to_owned)).collect();
    let ids = identities(git, &t, &paths.iter().map(String::as_str).collect::<Vec<_>>())?;
    let key = key_of(git, &source);
    let record = read_record(git);
    let mut counts = [0u64; 3];
    for file in &mut files {
        let path = file["path"].as_str().unwrap_or_default().to_owned();
        let id = ids.get(&path).map_or("unreadable", String::as_str);
        let entry = record["reviews"][&key]["files"].get(&path);
        let state = review_state(entry, id);
        counts[["unreviewed", "reviewed", "modified"].iter().position(|s| *s == state).unwrap_or(0)] += 1;
        file["review"] = json!(state);
        file["id"] = json!(id);
        if state != "unreviewed" {
            file["reviewedAt"] = entry.map_or(Value::Null, |e| e["at"].clone());
        }
    }
    review_fold::mark(git, limits, &t, &mut files)?;
    out["files"] = json!(files);
    out["key"] = json!(key);
    out["counts"] = json!({ "unreviewed": counts[0], "reviewed": counts[1], "modified": counts[2] });
    out["source"] = params["source"].clone();
    if let Source::Branches { base, head, uncommitted: false } = &source
        && let Some(commit) = crate::history::one_commit(git, base, head)?
    {
        out["commit"] = commit;
    }
    Ok(out)
}

// ---- one file ----

fn whitespace_of(args: &Args, limits: &Limits) -> Result<Whitespace, String> {
    match args.opt_string("whitespace")? {
        None => Ok(limits.whitespace),
        Some(text) => Whitespace::parse(text).ok_or_else(|| format!("whitespace must be all, ignore-change, ignore-all or ignore-cr-at-eol, not {text}")),
    }
}

/// `review.file { source, path, from?, whitespace? }`: what `compare.file` answers (`path`, `base`
/// the merge base, `head`, sides `a` and `b` for `side.open`, `added`, `removed`, `binary`,
/// `tooLarge`, …), plus the file's `review` state and `id`. For the working folder `head` is null
/// and side `b` is `{ ref: "worktree", path, size }`. Needs the review opened once for a pull
/// request (its refs are fetched then).
pub fn file(git: &mut Git, limits: &Limits, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only(&["source", "path", "from", "whitespace"])?;
    let source = parse_source(&params["source"])?;
    let path = repo_path(args.string("path")?)?;
    let from = args.opt_string("from")?.map(repo_path).transpose()?;
    let whitespace = whitespace_of(&args, limits)?;
    let t = match target(git, &source)? {
        Ok(t) => t,
        Err(answer) => return Ok(answer),
    };
    let mut answer = match &t.head {
        Some(head) => {
            let file = FileArgs { base: t.merge_base.clone(), head: head.clone(), path: path.clone(), from, whitespace };
            compare::file(git, limits, &file)?
        }
        None => folder_file(git, limits, &t, &path, from.as_deref(), whitespace)?,
    };
    let id = identities(git, &t, &[path.as_str()])?.remove(&path).unwrap_or_default();
    let record = read_record(git);
    let entry = record["reviews"][&key_of(git, &source)]["files"].get(&path);
    answer["review"] = json!(review_state(entry, &id));
    answer["id"] = json!(id);
    Ok(answer)
}

// ---- marking ----

/// `review.mark { source, path, reviewed, id? }`: marks the file Reviewed at its current identity
/// (`reviewed: true`) or drops the mark. `id` is the identity the person was shown: when the file's
/// identity is another now, the mark is refused (`changed`). `{ state: "ok", key, path, review, id,
/// reviewedAt? }`; `refused` when the marks cannot be written.
pub fn mark(git: &mut Git, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only(&["source", "path", "reviewed", "id"])?;
    let source = parse_source(&params["source"])?;
    let path = repo_path(args.string("path")?)?;
    let reviewed = params["reviewed"].as_bool().ok_or("reviewed must be true or false")?;
    let shown = args.opt_string("id")?;
    let t = match target(git, &source)? {
        Ok(t) => t,
        Err(answer) => return Ok(answer),
    };
    let id = identities(git, &t, &[path.as_str()])?.remove(&path).unwrap_or_default();
    if reviewed && shown.is_some_and(|shown| shown != id) {
        return Ok(say("changed", format!("{path} changed since it was shown: refresh the review before marking it")));
    }
    let key = key_of(git, &source);
    let mut record = match read_checked(git) {
        Ok(record) => record,
        Err(why) => return Ok(say("not-saved", format!("the review mark of {path} was not kept: {why}, and writing it would lose the marks it holds"))),
    };
    let at = now();
    if reviewed {
        record["reviews"][&key]["files"][&path] = json!({ "id": id, "at": at });
    } else if let Some(files) = record["reviews"][&key]["files"].as_object_mut() {
        files.remove(&path);
    }
    if let Err(why) = write_record(git, &record) {
        return Ok(say("not-saved", format!("the review mark of {path} could not be kept: {why}")));
    }
    let mut answer = json!({ "state": "ok", "key": key, "path": path, "review": if reviewed { "reviewed" } else { "unreviewed" }, "id": id });
    if reviewed {
        answer["reviewedAt"] = json!(at);
    }
    Ok(answer)
}

/// Runs one of [`NAMES`] in the folder `git` runs in. `repo` is that folder's repository.
pub fn call(git: &mut Git, repo: &Repo, limits: &Limits, method: &str, params: &Value) -> Result<Value, String> {
    if method == FOLD_TEST {
        return fold_test(limits, params);
    }
    // The pull requests and the reviews begun need no commit of this repository's.
    if repo.unborn && method != PULLS && method != STARTED {
        return Ok(say("no-commits", "there is no commit yet: nothing to review"));
    }
    match method {
        PULLS => pulls(git, params),
        OPEN => open(git, limits, params),
        FILE => file(git, limits, params),
        STARTED => crate::review_started::started(git, params),
        AHEAD => crate::review_ahead::ahead(git, params),
        _ => mark(git, params),
    }
}
