//! The Review panel's backend: a set of changes to go through, and the files the person marked
//! Reviewed. Read-only on the working folder; the only things written are the refs
//! `refs/papote/review/pr-<n>` and `pr-<n>-base` a pull request's review fetches, and the marks.
//!
//! **Sources** (`source`, an object with a `kind`):
//! - `{ kind: "pr", number, remote? }`: an open pull request of the repository's GitHub remote
//!   (`origin`, else the only remote). Opening it asks GitHub for the pull request, then fetches its
//!   head (`refs/pull/<n>/head`) and its base branch, and compares from their merge base, as
//!   `compare` does.
//! - `{ kind: "branches", base, head }`: two refs, as `compare` takes them.
//! - `{ kind: "folder", base }`: the folder looked at (the main checkout, or the worktree the call's
//!   `folder` names, `viewed.rs`), working tree included (staged, unstaged, untracked), against the
//!   merge base of `base` and HEAD.
//!
//! **Handlers**: `review.pulls { remote? }`, `review.open { source }`, `review.file { source, path,
//! from?, whitespace? }` and `review.mark { source, path, reviewed }`. The branches and worktrees to
//! pick from are the existing `branches` and `worktrees` handlers.
//!
//! **Marks.** A review is identified by its key: `pr:<n>`, `branches:<base>...<head>` or
//! `folder:<worktree slug, empty for the main checkout>:<base>`. Marking a file keeps its content
//! identity then: the blob id of the head side (`<head>:<path>`), or for a working-folder file the
//! blob id of its content (`git hash-object`); `deleted` for a file the head side lacks. They are
//! kept per repository in `.git/papote-review.json`, so they survive restarts. A listing never
//! writes: it compares each marked file's current identity with the stored one, `reviewed` when
//! they are the same and `modified` when not (the mark stays until the file is marked again or
//! unmarked, and holds again if the content returns to what was reviewed).

use std::collections::HashMap;

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::branches;
use crate::compare::{self, FileArgs};
use crate::diff::parse_numstat;
use crate::fetch::pick_for;
use crate::git::{Git, Repo, WORKSPACE, failure};
use crate::github::{self, Repository};
use crate::limits::{Limits, Whitespace};
use crate::network;
use crate::paths::repo_path;
use crate::switch::{not_run, refusal};
use crate::viewed;

/// `review.pulls`: the open pull requests.
pub const PULLS: &str = "review.pulls";
/// `review.open`: a source's files with their review states.
pub const OPEN: &str = "review.open";
/// `review.file`: one file's diff.
pub const FILE: &str = "review.file";
/// `review.mark`: marks a file Reviewed, or unmarks it.
pub const MARK: &str = "review.mark";
/// The handlers of this module.
pub const NAMES: [&str; 4] = [PULLS, OPEN, FILE, MARK];
/// The marks' file, inside the repository's `.git` folder.
pub const RECORD: &str = ".git/papote-review.json";
/// Where a pull request's fetched refs live.
pub const REFS: &str = "refs/papote/review";
/// How long fetching a pull request may take.
const FETCH_MS: u32 = 10_000;

/// What is reviewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Pull { number: u64, remote: Option<String> },
    Branches { base: String, head: String },
    Folder { base: String },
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
            Ok(Source::Pull { number, remote })
        }
        Some("branches") => Ok(Source::Branches { base: name("base")?, head: name("head")? }),
        Some("folder") => Ok(Source::Folder { base: name("base")? }),
        _ => Err("source.kind must be pr, branches or folder".to_owned()),
    }
}

/// The review's key in the marks' file.
pub fn key_of(git: &Git, source: &Source) -> String {
    match source {
        Source::Pull { number, .. } => format!("pr:{number}"),
        Source::Branches { base, head } => format!("branches:{base}...{head}"),
        Source::Folder { base } => format!("folder:{}:{base}", viewed::slug_of(git).unwrap_or_default()),
    }
}

/// The refs a pull request's head and base are fetched into.
pub fn pull_refs(number: u64) -> (String, String) {
    (format!("{REFS}/pr-{number}"), format!("{REFS}/pr-{number}-base"))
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
struct Target {
    base_name: String,
    head_name: String,
    merge_base: String,
    /// The head's commit; None for the working folder.
    head: Option<String>,
}

fn target(git: &mut Git, source: &Source) -> Result<Result<Target, Value>, String> {
    let (base_name, head_name) = match source {
        Source::Pull { number, .. } => {
            let (head, base) = pull_refs(*number);
            (base, head)
        }
        Source::Branches { base, head } => (base.clone(), head.clone()),
        Source::Folder { base } => (base.clone(), "HEAD".to_owned()),
    };
    let mut sides = match compare::resolve_sides(git, &base_name, &head_name)? {
        Ok(sides) => sides,
        Err(answer) => return Ok(Err(answer)),
    };
    let (_, head) = sides.pop().unwrap_or_default();
    let (_, base) = sides.pop().unwrap_or_default();
    let out = git.run(&["merge-base", &base.commit, &head.commit], None)?;
    let merge_base = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if out.exit_code == Some(1) || (out.exit_code == Some(0) && compare::commit_id(&merge_base).is_err()) {
        return Ok(Err(
            json!({ "state": "no-merge-base", "message": format!("{base_name} and {head_name} have no common history: there is no merge base to review from") }),
        ));
    }
    if out.exit_code != Some(0) {
        return Err(failure("merge-base", &out));
    }
    let head = if matches!(source, Source::Folder { .. }) { None } else { Some(head.commit) };
    Ok(Ok(Target { base_name, head_name, merge_base, head }))
}

// ---- content identities ----

/// The identity of each of `paths` on the head side: the blob id of `<head>:<path>`, or of the
/// working file's content; `deleted` when the side lacks the file, `other` for a folder or
/// submodule, `unreadable` for a path git cannot be asked about.
fn identities(git: &mut Git, target: &Target, paths: &[&str]) -> Result<HashMap<String, String>, String> {
    let mut ids = HashMap::new();
    let mut asked: Vec<&str> = Vec::new();
    let mut stdin = String::new();
    let cwd = git.cwd.clone();
    for path in paths {
        if compare::one_line(path).is_err() {
            ids.insert((*path).to_owned(), "unreadable".to_owned());
            continue;
        }
        match &target.head {
            Some(head) => stdin.push_str(&format!("{head}:{path}\n")),
            None => {
                let file = format!("{cwd}/{path}");
                if !git.host().exists(&file) {
                    ids.insert((*path).to_owned(), "deleted".to_owned());
                    continue;
                }
                if git.host().file_size(&file).is_none() {
                    ids.insert((*path).to_owned(), "other".to_owned());
                    continue;
                }
                stdin.push_str(&format!("{path}\n"));
            }
        }
        asked.push(path);
    }
    if asked.is_empty() {
        return Ok(ids);
    }
    let args: &[&str] = if target.head.is_some() { &["cat-file", "--batch-check=%(objectname)"] } else { &["hash-object", "--stdin-paths"] };
    let out = git.ok_with(args, Some(stdin.as_bytes()))?;
    let text = String::from_utf8_lossy(&out);
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() != asked.len() {
        return Err(format!("git answered {} identities for {} files", lines.len(), asked.len()));
    }
    for (path, line) in asked.iter().zip(lines) {
        let id = if line.ends_with(" missing") { "deleted" } else { line.trim() };
        ids.insert((*path).to_owned(), id.to_owned());
    }
    Ok(ids)
}

// ---- the marks ----

fn record_path() -> String {
    format!("{WORKSPACE}/{RECORD}")
}

/// The marks' file, as far as it is well formed: `{ version, reviews: { key: { files: { path:
/// { id, at } } } } }`.
fn read_record(git: &Git) -> Value {
    let raw: Value = git.host().read(&record_path()).and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or(Value::Null);
    let mut reviews = serde_json::Map::new();
    for (key, review) in raw["reviews"].as_object().into_iter().flatten() {
        if let Some(files) = review["files"].as_object() {
            reviews.insert(key.clone(), json!({ "files": files }));
        }
    }
    json!({ "version": 1, "reviews": reviews })
}

fn write_record(git: &Git, record: &Value) -> Result<(), String> {
    // `put` creates folders: never make a `.git` where there is none.
    if !git.host().exists(&format!("{WORKSPACE}/.git")) {
        return Err("the repository's .git folder is not in the workspace folder: the marks cannot be kept".to_owned());
    }
    let bytes = serde_json::to_vec(record).map_err(|e| e.to_string())?;
    git.host().put(&record_path(), &bytes)
}

/// `unreviewed`, `reviewed` or `modified` for a file whose current identity is `id`.
pub fn review_state(entry: Option<&Value>, id: &str) -> &'static str {
    match entry.and_then(|e| e["id"].as_str()) {
        None => "unreviewed",
        Some(stored) if stored == id => "reviewed",
        Some(_) => "modified",
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ---- GitHub ----

/// The GitHub repository of the remote asked for (else `origin`, else the only one), with its URLs.
fn github_remote(git: &mut Git, asked: Option<&str>) -> Result<(String, Vec<String>, Repository), Value> {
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
    let out = network::run(git, urls, false, &["fetch", "--no-tags", "--recurse-submodules=no", "--end-of-options", remote, &head_spec, &base_spec])
        .map_err(|m| not_run(git, m))?;
    if out.exit_code != Some(0) {
        return Err(network::failed("fetch", &out, remote));
    }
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

/// The working folder's files against the merge base: the files git diffs, then the untracked ones.
fn folder_list(git: &mut Git, limits: &Limits, t: &Target) -> Result<Value, String> {
    let mut names = compare::diff_base(Whitespace::All);
    names.extend(["--name-status", "-z", &t.merge_base, "--"]);
    let names = git.ok(&names)?;
    let mut stats = compare::diff_base(Whitespace::All);
    stats.extend(["--numstat", "-z", &t.merge_base, "--"]);
    let counted = parse_numstat(&git.ok(&stats)?);
    let mut rows = compare::rows(&compare::parse_name_status(&names), &counted);
    let mut added: u64 = counted.iter().filter_map(|f| f.added).sum();
    let removed: u64 = counted.iter().filter_map(|f| f.removed).sum();
    let untracked = git.ok(&["ls-files", "--others", "--exclude-standard", "-z"])?;
    let cwd = git.cwd.clone();
    for path in String::from_utf8_lossy(&untracked).split('\0').filter(|p| !p.is_empty()) {
        let file = format!("{cwd}/{path}");
        let small = git.host().file_size(&file).is_some_and(|size| size <= limits.max_diff_bytes as u64);
        let bytes = if small { git.host().read(&file).unwrap_or_default() } else { Vec::new() };
        let binary = bytes.contains(&0);
        let lines = if binary { 0 } else { count_lines(&bytes) };
        added += lines;
        let mut row = json!({ "path": path, "letter": "A", "untracked": true, "added": lines, "removed": 0 });
        if binary {
            row["binary"] = json!(true);
        }
        rows.push(row);
    }
    let total = rows.len();
    rows.truncate(limits.max_status_files);
    let (listed, base) = (rows.len(), git.ok(&["rev-parse", "--verify", "--end-of-options", &format!("{}^{{commit}}", t.base_name)]).unwrap_or_default());
    let base = String::from_utf8_lossy(&base).trim().to_owned();
    Ok(json!({
        "state": "ok",
        "base": { "ref": t.base_name, "commit": base, "short": base.get(..7).unwrap_or(&base) },
        "head": { "ref": "worktree" },
        "mergeBase": t.merge_base,
        "files": rows,
        "total": total,
        "listed": listed,
        "max": limits.max_status_files,
        "truncated": listed < total,
        "more": false,
        "added": added,
        "removed": removed,
    }))
}

fn count_lines(bytes: &[u8]) -> u64 {
    let newlines = bytes.iter().filter(|b| **b == b'\n').count();
    let open = usize::from(!bytes.is_empty() && !bytes.ends_with(b"\n"));
    u64::try_from(newlines + open).unwrap_or(u64::MAX)
}

/// `review.open { source }`: `{ state: "ok", key, source, base, head, mergeBase, files: [{ path,
/// letter, added, removed, binary?, from?, untracked?, review, id, reviewedAt? }], total, listed,
/// truncated, added, removed, counts: { unreviewed, reviewed, modified }, pull? }`. `review` is the
/// file's state, `id` its current identity. Other states (`missing-ref`, `bad-ref`,
/// `no-merge-base`, `refused`) say why in `message`.
pub fn open(git: &mut Git, limits: &Limits, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only(&["source"])?;
    let source = parse_source(&params["source"])?;
    let mut pull = None;
    if let Source::Pull { number, remote } = &source {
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
    let t = match target(git, &source)? {
        Ok(t) => t,
        Err(answer) => return Ok(answer),
    };
    let mut out = match &source {
        Source::Folder { .. } => folder_list(git, limits, &t)?,
        _ => compare::compare(git, limits, &t.base_name, &t.head_name)?,
    };
    if out["state"] != json!("ok") {
        return Ok(out);
    }
    if let Some(row) = &pull {
        out["base"]["ref"] = row["base"].clone();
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
    out["files"] = json!(files);
    out["key"] = json!(key);
    out["counts"] = json!({ "unreviewed": counts[0], "reviewed": counts[1], "modified": counts[2] });
    out["source"] = params["source"].clone();
    Ok(out)
}

// ---- one file ----

fn whitespace_of(args: &Args, limits: &Limits) -> Result<Whitespace, String> {
    match args.opt_string("whitespace")? {
        None => Ok(limits.whitespace),
        Some(text) => Whitespace::parse(text).ok_or_else(|| format!("whitespace must be all, ignore-change, ignore-all or ignore-cr-at-eol, not {text}")),
    }
}

/// The working folder's file against the merge base, shaped as `compare.file` answers: side `a` is
/// the merge base's (read as `ref: "commit"`), side `b` the working file (`ref: "worktree"`).
fn folder_file(git: &mut Git, limits: &Limits, t: &Target, path: &str, from: Option<&str>, whitespace: Whitespace) -> Result<Value, String> {
    let a_path = from.unwrap_or(path);
    compare::one_line(a_path)?;
    compare::one_line(path)?;
    let sized = git.run(&["cat-file", "-s", &format!("{}:{a_path}", t.merge_base)], None)?;
    let a_size = if sized.exit_code == Some(0) { String::from_utf8_lossy(&sized.stdout).trim().parse::<u64>().ok() } else { None };
    let file = format!("{}/{path}", git.cwd);
    let b_size = git.host().file_size(&file);
    let mut stat = compare::diff_base(whitespace);
    stat.extend(["--numstat", "-z", &t.merge_base, "--"]);
    if a_path != path {
        stat.push(a_path);
    }
    stat.push(path);
    let stat = parse_numstat(&git.ok(&stat)?).into_iter().find(|s| s.path == path);
    let (mut added, mut removed, mut binary) = (0, 0, false);
    match &stat {
        Some(s) => (added, removed, binary) = (s.added.unwrap_or(0), s.removed.unwrap_or(0), s.binary()),
        None if a_size.is_none() && b_size.is_some_and(|size| size <= limits.max_diff_bytes as u64) => {
            let bytes = git.host().read(&file).unwrap_or_default();
            binary = bytes.contains(&0);
            added = if binary { 0 } else { count_lines(&bytes) };
        }
        None => {}
    }
    let a = match a_size {
        Some(size) => json!({ "ref": "commit", "commit": t.merge_base, "path": a_path, "size": size }),
        None => json!({ "ref": "empty", "path": a_path, "size": 0 }),
    };
    let b = match b_size {
        Some(size) => json!({ "ref": "worktree", "path": path, "size": size }),
        None => json!({ "ref": "empty", "path": path, "size": 0 }),
    };
    let mut answer = json!({
        "path": path,
        "base": t.merge_base,
        "head": null,
        "a": a,
        "b": b,
        "added": added,
        "removed": removed,
        "binary": binary,
        "submodule": false,
        "tooLarge": a_size.unwrap_or(0).max(b_size.unwrap_or(0)) > limits.max_diff_bytes as u64,
        "maxDiffKB": limits.max_diff_bytes / 1024,
        "whitespace": whitespace.name(),
        "noChange": false,
    });
    if let Some(from) = from {
        answer["from"] = json!(from);
    }
    Ok(answer)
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

/// `review.mark { source, path, reviewed }`: marks the file Reviewed at its current identity
/// (`reviewed: true`) or drops the mark. `{ state: "ok", key, path, review, id, reviewedAt? }`;
/// `refused` when the marks cannot be written.
pub fn mark(git: &mut Git, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only(&["source", "path", "reviewed"])?;
    let source = parse_source(&params["source"])?;
    let path = repo_path(args.string("path")?)?;
    let reviewed = params["reviewed"].as_bool().ok_or("reviewed must be true or false")?;
    let t = match target(git, &source)? {
        Ok(t) => t,
        Err(answer) => return Ok(answer),
    };
    let id = identities(git, &t, &[path.as_str()])?.remove(&path).unwrap_or_default();
    let key = key_of(git, &source);
    let mut record = read_record(git);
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
    if repo.unborn && method != PULLS {
        return Ok(say("no-commits", "there is no commit yet: nothing to review"));
    }
    match method {
        PULLS => pulls(git, params),
        OPEN => open(git, limits, params),
        FILE => file(git, limits, params),
        _ => mark(git, params),
    }
}
