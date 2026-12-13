//! Git filling the core's `conversation.workingFolder` slot (wiki: Git plugin › Worktrees; Core
//! slot handlers › `conversation.workingFolder`): `worktree.create` makes a conversation's own
//! worktree in `.papote/work/<slug>` on the branch `papote/<slug>`, from the main checkout's HEAD,
//! and `worktree.resolve` finds it again after a restart.
//!
//! What git says is the truth: a worktree is one `git worktree list` names at `.papote/work/<slug>`.
//! The record `${data}/worktrees.json` only names things (the conversation, its title, the base):
//! it is never trusted for a path or a branch, so a lost or edited record changes a name, not an
//! action. The slug is `[a-z0-9-]`, never starts with `-`, and every command also takes
//! `--end-of-options` before it, so nothing from a title reaches git as an option.
//!
//! A refusal of `create` is an error whose message the core puts on the `working-folder-failed`
//! card, with `{ reason }` as its `data` ([`Failure`]).

use serde_json::{Map, Value, json};

use papote_plugin_sdk::{Args, RpcError};

use crate::branches::{PAPOTE_WORKTREES, iso_utc};
use crate::git::{Git, Kind, Refusal, WORKSPACE, failure, open_repo};
use crate::hardening::{self, CONFIG_LIST};
use crate::paths::{normalize, relative_to};
use crate::status;

/// The handler that makes a worktree.
pub const CREATE: &str = "worktree.create";
/// The handler that finds one again.
pub const RESOLVE: &str = "worktree.resolve";
/// Both, by name: the `handler` of the manifest's `conversation.workingFolder` entry is `worktree`.
pub const NAMES: [&str; 2] = [CREATE, RESOLVE];
/// The time `create`'s git commands share: under the core's 60 s (`CREATE_TIMEOUT`), since a
/// worktree of a big repository is slow to check out.
pub const CREATE_MS: u64 = 55_000;
/// The record, by its name in the component.
pub const RECORD: &str = "/data/worktrees.json";
/// The line `create` adds to `.git/info/exclude`, so the main checkout's `git status` does not
/// list the worktrees as untracked.
pub const EXCLUDE_LINE: &str = "/.papote/work/";
/// The longest slug made from a title.
const MAX_SLUG: usize = 40;
/// The most suffixes tried for a free slug (`-2`, `-3`…).
const MAX_TRIES: u32 = 999;
/// The longest conversation id taken.
const MAX_ID: usize = 200;

/// Why `create` or `resolve` could not answer: a reason of the wiki's table and its sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub reason: &'static str,
    pub message: String,
}

impl Failure {
    pub(crate) fn new(reason: &'static str, message: impl Into<String>) -> Self {
        Self { reason, message: message.into() }
    }

    /// A git that did not run to the end (git missing, out of time), or failed.
    pub(crate) fn of(git: &Git, message: String) -> Self {
        Self::new(git.refused.unwrap_or(Kind::Failed).name(), message)
    }
}

impl From<Refusal> for Failure {
    fn from(refusal: Refusal) -> Self {
        Self::new(refusal.kind.name(), refusal.message)
    }
}

impl From<Failure> for RpcError {
    fn from(failure: Failure) -> Self {
        let mut error = RpcError::failed(failure.message);
        error.data = Some(json!({ "reason": failure.reason }));
        error
    }
}

/// The slug a conversation's title gives: lowercase ASCII letters and digits, any other run of
/// characters one `-`, none at either end, at most [`MAX_SLUG`] characters, `work` when nothing is
/// left, and `-wt` after a Windows device name.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in title.chars() {
        if c.is_ascii_alphanumeric() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c.to_ascii_lowercase());
        } else {
            gap = true;
        }
    }
    let out = fit(&out, MAX_SLUG);
    let out = if out.is_empty() { "work".to_owned() } else { out };
    if is_device(&out) { format!("{out}-wt") } else { out }
}

/// `slug` cut to `max` characters (ASCII), without a `-` at its end.
fn fit(slug: &str, max: usize) -> String {
    slug[..slug.len().min(max)].trim_end_matches('-').to_owned()
}

/// The `n`th candidate for `base`: itself, then `base-2`, `base-3`…, cut to fit [`MAX_SLUG`].
pub fn candidate(base: &str, n: u32) -> String {
    if n <= 1 {
        return base.to_owned();
    }
    let suffix = format!("-{n}");
    format!("{}{suffix}", fit(base, MAX_SLUG.saturating_sub(suffix.len())))
}

/// A Windows device name, which the core's path check refuses as a folder.
fn is_device(slug: &str) -> bool {
    let numbered = |head: &str| slug.strip_prefix(head).is_some_and(|d| d.len() == 1 && d.as_bytes()[0].is_ascii_digit());
    matches!(slug, "con" | "prn" | "aux" | "nul") || numbered("com") || numbered("lpt")
}

/// Whether `slug` could be one of ours: what a path or the record names is checked with it.
pub fn is_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= MAX_SLUG + 4
        && slug.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !slug.starts_with('-')
        && !slug.ends_with('-')
        && !is_device(slug)
}

/// The folder of `slug`, relative to the workspace folder.
pub fn folder(slug: &str) -> String {
    format!("{PAPOTE_WORKTREES}{slug}")
}

/// The branch of `slug`.
pub fn branch(slug: &str) -> String {
    format!("papote/{slug}")
}

/// The slug of a saved `path` of the form `.papote/work/<slug>`, None for any other.
pub fn slug_of_path(path: &str) -> Option<&str> {
    path.strip_prefix(PAPOTE_WORKTREES).filter(|slug| is_slug(slug))
}

/// One worktree as `git worktree list --porcelain -z` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// Its host path, as git prints it.
    pub path: String,
    /// The full name of the branch it has checked out; None when detached.
    pub branch: Option<String>,
    /// git calls it prunable: its folder is gone.
    pub prunable: bool,
}

/// Parses `git worktree list --porcelain -z`: NUL-terminated `key value` fields, an empty field
/// after each worktree.
pub fn parse_list(raw: &[u8]) -> Vec<Listed> {
    let text = String::from_utf8_lossy(raw);
    let mut out: Vec<Listed> = Vec::new();
    for field in text.split('\0') {
        let (key, value) = field.split_once(' ').unwrap_or((field, ""));
        match key {
            "worktree" => out.push(Listed { path: value.to_owned(), branch: None, prunable: false }),
            "branch" => {
                if let Some(last) = out.last_mut() {
                    last.branch = Some(value.to_owned());
                }
            }
            "prunable" => {
                if let Some(last) = out.last_mut() {
                    last.prunable = true;
                }
            }
            _ => {}
        }
    }
    out
}

pub(crate) fn list(git: &mut Git) -> Result<Vec<Listed>, Failure> {
    let raw = git.ok(&["worktree", "list", "--porcelain", "-z"]).map_err(|m| Failure::of(git, m))?;
    Ok(parse_list(&raw))
}

/// The worktree git lists at `.papote/work/<slug>` of the workspace folder.
pub(crate) fn listed<'a>(listed: &'a [Listed], workspace: &str, slug: &str) -> Option<&'a Listed> {
    let folder = folder(slug);
    listed.iter().find(|l| relative_to(&l.path, workspace).as_deref() == Some(folder.as_str()))
}

/// The record: for each slug `{ conversation, title, branch, base, baseBranch, created }`. A
/// record that is missing or not JSON is empty; entries under a key that is no slug are dropped.
pub(crate) fn read_record(git: &Git) -> Map<String, Value> {
    let Some(bytes) = git.host().read(RECORD) else { return Map::new() };
    let mut record = match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(map)) => map,
        _ => {
            eprintln!("git: {RECORD} is not a JSON object; worktrees are named by their slug");
            Map::new()
        }
    };
    record.retain(|slug, entry| is_slug(slug) && entry.is_object());
    record
}

pub(crate) fn write_record(git: &Git, record: &Map<String, Value>) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(record).map_err(|e| e.to_string())?;
    git.host().put(RECORD, &bytes)
}

/// The slug the record gives `conversation`, if any.
fn recorded<'a>(record: &'a Map<String, Value>, conversation: &str) -> Option<&'a str> {
    record.iter().find(|(_, entry)| entry["conversation"] == conversation).map(|(slug, _)| slug.as_str())
}

/// The id of the conversation the core names: non-empty text, no control character.
pub(crate) fn conversation_of(args: &Args) -> Result<String, RpcError> {
    let id = args.string("conversation").map_err(RpcError::invalid_params)?;
    if id.is_empty() || id.len() > MAX_ID || id.chars().any(char::is_control) {
        return Err(RpcError::invalid_params("conversation must be a conversation's id"));
    }
    Ok(id.to_owned())
}

/// The header text of the worktree of `slug` with `checked_out` (a full ref, or None when
/// detached): `worktree papote/<slug>`, or what the person switched it to.
fn label(slug: &str, checked_out: Option<&str>) -> String {
    let ours = branch(slug);
    match checked_out.map(|full| full.strip_prefix("refs/heads/").unwrap_or(full)) {
        Some(name) if name == ours => format!("worktree {ours}"),
        Some(name) => format!("worktree {name} (switched from {ours})"),
        None => format!("worktree {ours} (detached HEAD)"),
    }
}

/// `{ gone: true }`.
fn gone() -> Value {
    json!({ "gone": true })
}

/// `worktree.create { conversation, title, workspaceFolder }`: the worktree's `{ path, label,
/// details }`. `workspaceFolder` is not read: the workspace folder is the one the runner maps.
pub fn create(git: &mut Git, workspace: &str, params: &Value) -> Result<Value, RpcError> {
    let args = Args::new(params);
    let conversation = conversation_of(&args)?;
    let title = args.opt_string("title").map_err(RpcError::invalid_params)?.unwrap_or_default();
    Ok(make(git, workspace, &conversation, title)?)
}

fn make(git: &mut Git, workspace: &str, conversation: &str, title: &str) -> Result<Value, Failure> {
    let repo = open_repo(git, workspace, workspace)?;
    let Some(base) = repo.head.clone() else {
        return Err(Failure::new("no-commits", "the repository has no commit yet, and a worktree starts from one: commit first, then retry"));
    };
    if let Some(kind) = status::operation(git, &repo).filter(|kind| *kind != "bisect") {
        return Err(Failure::new(
            "operation",
            format!("a {kind} is in progress in the workspace folder: finish it or abort it (git {kind} --continue or --abort), then retry"),
        ));
    }
    check_config(git)?;
    let worktrees = list(git)?;
    let mut record = read_record(git);
    if let Some(slug) = recorded(&record, conversation).map(str::to_owned) {
        match listed(&worktrees, workspace, &slug).filter(|l| !l.prunable) {
            // A retry after the core gave up on an answer: the worktree made then.
            Some(found) => return Ok(answer(&slug, found.branch.as_deref(), &record[&slug], None)),
            None => {
                record.remove(&slug);
            }
        }
    }
    let slug = free_slug(git, workspace, &record, &worktrees, title)?;
    let base_branch = current_branch(git)?;
    add(git, &slug, &base)?;
    let excluded = exclude(git, workspace).err();
    let entry = json!({
        "conversation": conversation,
        "title": title,
        "branch": branch(&slug),
        "base": base,
        "baseBranch": base_branch,
        "created": iso_utc(now_ms()),
    });
    record.insert(slug.clone(), entry.clone());
    if let Err(why) = write_record(git, &record) {
        remove(git, &slug);
        return Err(Failure::new("failed", format!("the worktree was made but its record could not be written ({why}), so it was removed again")));
    }
    Ok(answer(&slug, Some(&format!("refs/heads/{}", branch(&slug))), &entry, excluded.as_deref()))
}

/// The answer of `create` for the worktree of `slug`, named by its record `entry`.
fn answer(slug: &str, checked_out: Option<&str>, entry: &Value, exclude_failed: Option<&str>) -> Value {
    let base = entry["base"].as_str().map(|b| &b[..b.len().min(12)]).unwrap_or("?");
    let on = entry["baseBranch"].as_str().map_or_else(|| "a detached HEAD".to_owned(), |b| format!("`{b}`"));
    let mut details = format!("- Branch: `{}`\n- Base: `{base}` on {on}\n- Folder: `{}`", branch(slug), folder(slug));
    if let Some(why) = exclude_failed {
        details.push_str(&format!(
            "\n\n`{EXCLUDE_LINE}` could not be added to `.git/info/exclude` ({why}): the main checkout's `git status` lists the folder as untracked."
        ));
    }
    json!({ "path": folder(slug), "label": label(slug, checked_out), "details": details })
}

/// Refuses a repository whose own config sets a key that runs a program (`hardening.rs`), with
/// the reason `config`.
pub(crate) fn check_config(git: &mut Git) -> Result<(), Failure> {
    let listing = git.ok(&CONFIG_LIST).map_err(|m| Failure::of(git, m))?;
    match hardening::refused_key(&listing, false) {
        Some((scope, key)) => Err(Failure::new("config", hardening::refusal("Git", &scope, &key))),
        None => Ok(()),
    }
}

/// The first slug from `title` that no record, folder, listed worktree or branch has.
fn free_slug(git: &mut Git, workspace: &str, record: &Map<String, Value>, worktrees: &[Listed], title: &str) -> Result<String, Failure> {
    let base = slug(title);
    for n in 1..=MAX_TRIES {
        let slug = candidate(&base, n);
        let folder = folder(&slug);
        let taken = record.contains_key(&slug)
            || git.host().exists(&format!("{WORKSPACE}/{folder}"))
            || listed(worktrees, workspace, &slug).is_some()
            || ref_exists(git, &format!("refs/heads/{}", branch(&slug)))?;
        if !taken {
            return Ok(slug);
        }
    }
    Err(Failure::new("failed", format!("no free name for a worktree from {base:?}: {MAX_TRIES} are taken")))
}

pub(crate) fn ref_exists(git: &mut Git, full: &str) -> Result<bool, Failure> {
    let output = git.run(&["rev-parse", "-q", "--verify", full], None).map_err(|m| Failure::of(git, m))?;
    Ok(output.exit_code == Some(0))
}

/// The branch the main checkout is on, None when HEAD is detached.
pub(crate) fn current_branch(git: &mut Git) -> Result<Option<String>, Failure> {
    let output = git.run(&["symbolic-ref", "-q", "--short", "HEAD"], None).map_err(|m| Failure::of(git, m))?;
    match output.exit_code {
        Some(0) => Ok(Some(String::from_utf8_lossy(&output.stdout).trim().to_owned()).filter(|b| !b.is_empty())),
        Some(1) => Ok(None),
        _ => Err(Failure::new("failed", failure("symbolic-ref", &output))),
    }
}

/// `git worktree add -b papote/<slug> .papote/work/<slug> <base>`; what it left is removed when
/// it fails, so a retry starts clean.
fn add(git: &mut Git, slug: &str, base: &str) -> Result<(), Failure> {
    let (branch, folder) = (branch(slug), folder(slug));
    let result = match git.run(&["worktree", "add", "-b", &branch, "--end-of-options", &folder, base], None) {
        Ok(output) if output.exit_code == Some(0) => return Ok(()),
        Ok(output) => Failure::new("failed", failure("worktree add", &output)),
        Err(message) => Failure::of(git, message),
    };
    remove(git, slug);
    Err(result)
}

/// Removes the worktree of `slug` and its branch, made by this call: each step whatever the
/// one before did.
fn remove(git: &mut Git, slug: &str) {
    let (branch, folder) = (branch(slug), folder(slug));
    for args in [
        vec!["worktree", "remove", "--force", "--end-of-options", folder.as_str()],
        vec!["worktree", "prune"],
        vec!["branch", "-D", "--end-of-options", branch.as_str()],
    ] {
        if let Err(message) = git.run(&args, None) {
            eprintln!("git: removing the worktree {slug} that failed: {message}");
        }
    }
}

/// Adds [`EXCLUDE_LINE`] to the repository's `info/exclude` when it is not there; Err with why
/// when it cannot (the worktree stands all the same).
fn exclude(git: &mut Git, workspace: &str) -> Result<(), String> {
    let out = git.ok(&["rev-parse", "--path-format=absolute", "--git-path", "info/exclude"])?;
    let host = normalize(String::from_utf8_lossy(&out).trim());
    let rest = relative_to(&host, workspace).filter(|r| !r.is_empty()).ok_or_else(|| format!("{host} is outside the workspace folder"))?;
    let name = format!("{WORKSPACE}/{rest}");
    let mut bytes = match git.host().read(&name) {
        Some(bytes) => bytes,
        None if git.host().exists(&name) => return Err("it cannot be read".to_owned()),
        None => Vec::new(),
    };
    if String::from_utf8_lossy(&bytes).lines().any(|line| line.trim() == EXCLUDE_LINE) {
        return Ok(());
    }
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    bytes.extend_from_slice(EXCLUDE_LINE.as_bytes());
    bytes.push(b'\n');
    git.host().put(&name, &bytes)
}

fn now_ms() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    u64::try_from(since.as_millis()).unwrap_or(0)
}

/// `worktree.resolve { conversation, path? }`: `{ path, label }` of the worktree git lists at the
/// saved `path` (`.papote/work/<slug>`), or `{ gone: true }`. Without `path` (a core that does not
/// send it yet) the record's slug of the conversation names the folder; git still decides.
pub fn resolve(git: &mut Git, workspace: &str, params: &Value) -> Result<Value, RpcError> {
    let args = Args::new(params);
    let conversation = conversation_of(&args)?;
    let slug = match args.opt_string("path").map_err(RpcError::invalid_params)? {
        Some(path) => slug_of_path(path).map(str::to_owned),
        None => recorded(&read_record(git), &conversation).map(str::to_owned),
    };
    let Some(slug) = slug else { return Ok(gone()) };
    match open_repo(git, workspace, workspace) {
        Ok(_) => {}
        Err(refusal) if refusal.kind == Kind::NotRepository => return Ok(gone()),
        Err(refusal) => return Err(Failure::from(refusal).into()),
    }
    let worktrees = list(git)?;
    let found = listed(&worktrees, workspace, &slug).filter(|l| !l.prunable && git.host().exists(&format!("{WORKSPACE}/{}", folder(&slug))));
    Ok(match found {
        Some(found) => json!({ "path": folder(&slug), "label": label(&slug, found.branch.as_deref()) }),
        None => gone(),
    })
}
