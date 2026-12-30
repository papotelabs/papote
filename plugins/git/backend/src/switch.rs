//! The branch switcher's writes, Git's first (wiki: Git plugin › The tab and the panes,
//! decision 11; slice G1b): `branch.switch` to a local branch, `branch.create` from HEAD and
//! `branch.track` of a remote branch, each switching to the branch. Every one is refused while an
//! operation is in progress, and for a branch another worktree has checked out; a switch that
//! would overwrite uncommitted changes is refused with the files git names, never stashed.
//!
//! An answer is `{ ok: true, … }` or `{ ok: false, reason, message, … }`: a refusal is an
//! answer, not an error, because the core passes a handler's error with its code only.
//!
//! No lock of the plugin's own: the runner hands the component one call at a time, so two of
//! its writes never overlap, and git's `index.lock` keeps another git (the person's terminal)
//! out; a write that meets it answers `locked`.

use serde_json::{Value, json};

use crate::branches::{self, Local, worktree_json};
use crate::git::{Git, Kind, Repo};
use crate::paths::{clip, redact};

/// The most files of a refused switch listed in the answer.
pub const MAX_FILES: usize = 200;

/// A refusal's answer.
pub fn refusal(reason: &str, message: impl Into<String>) -> Value {
    json!({ "ok": false, "reason": reason, "message": message.into() })
}

/// The answer of a write whose git did not run to the end (git missing, out of time).
pub fn not_run(git: &Git, message: String) -> Value {
    let reason = match git.refused {
        Some(Kind::Timeout) => "timeout",
        Some(Kind::GitMissing) => "git-missing",
        _ => "failed",
    };
    refusal(reason, message)
}

/// The files git says a switch would overwrite or remove: the tab-indented lines under its
/// "would be overwritten by checkout:" or "would be removed by checkout:", untracked when the
/// heading says so.
pub fn overwritten(stderr: &str) -> Vec<(String, bool)> {
    let mut files = Vec::new();
    let mut untracked = None;
    for line in stderr.lines() {
        if line.contains("would be overwritten by") || line.contains("would be removed by") {
            untracked = Some(line.contains("untracked"));
        } else if let (Some(kind), Some(path)) = (untracked, line.strip_prefix('\t')) {
            files.push((path.trim_end_matches('\r').to_owned(), kind));
        } else {
            untracked = None;
        }
    }
    files
}

/// What a failed `git switch` means, from its standard error.
fn switch_failed(stderr: &str, message: String) -> Value {
    let files = overwritten(stderr);
    if !files.is_empty() {
        let mut answer =
            refusal("overwrite", "uncommitted changes would be overwritten by the switch: commit them, or discard them, first (Git never stashes them)");
        answer["files"] = json!(files.iter().take(MAX_FILES).map(|(path, untracked)| json!({ "path": path, "untracked": untracked })).collect::<Vec<_>>());
        answer["filesTotal"] = json!(files.len());
        return answer;
    }
    if stderr.contains("index.lock") {
        return refusal("locked", format!("another git is writing in this repository (its index.lock is there): try again once it ends. {message}"));
    }
    if stderr.contains("resolve your current index first") || stderr.contains("needs merge") {
        return refusal("conflicts", format!("the index has conflicts: resolve them first. {message}"));
    }
    if stderr.contains("already used by worktree") || stderr.contains("already checked out") {
        return refusal("elsewhere", message);
    }
    refusal("failed", message)
}

/// The refusals every write shares: an operation in progress.
pub fn blocked(git: &Git, repo: &Repo) -> Option<Value> {
    let operation = branches::operation(git, repo);
    let kind = operation["kind"].as_str()?;
    let mut answer = refusal("operation", format!("a {kind} is in progress: finish it or abort it first (in a terminal, git {kind} --continue or --abort)"));
    answer["operation"] = operation;
    Some(answer)
}

/// Refuses a branch another worktree has checked out.
fn elsewhere(locals: &[Local], branch: &str, repo: &Repo, workspace: &str) -> Option<Value> {
    let path = branches::checked_out_elsewhere(locals, branch, &repo.top)?;
    let mut answer = refusal("elsewhere", format!("{branch} is checked out in another worktree, {path}: a branch is checked out in one place at a time"));
    answer["worktree"] = worktree_json(path, workspace);
    Some(answer)
}

/// A branch name as git takes it (`git check-ref-format --branch`), refused when git
/// would read it as something else (an option, `@{-1}`).
pub fn check_name(git: &mut Git, name: &str) -> Result<(), Value> {
    if name.is_empty() || name.starts_with('-') || name.starts_with('@') || name.len() > 250 || name.chars().any(char::is_control) {
        return Err(refusal("invalid-name", format!("{:?} is not a valid branch name", clip(name))));
    }
    let output = git.run(&["check-ref-format", "--branch", name], None).map_err(|m| not_run(git, m))?;
    if output.exit_code != Some(0) || String::from_utf8_lossy(&output.stdout).trim() != name {
        return Err(refusal(
            "invalid-name",
            format!("{:?} is not a valid branch name (no spaces, ~ ^ : ? * [ \\, .., @{{, a leading - or a trailing .lock or /)", clip(name)),
        ));
    }
    Ok(())
}

/// Commits a detached HEAD at `commit` left behind, as git's own warning says it; None when there
/// are none or they cannot be counted.
fn left_behind(git: &mut Git, commit: &str) -> Option<String> {
    let output = git.ok(&["rev-list", "--count", commit, "--not", "--all"]).ok()?;
    let count: u64 = String::from_utf8_lossy(&output).trim().parse().ok().filter(|n| *n > 0)?;
    let s = if count == 1 { "" } else { "s" };
    Some(format!("Warning: you are leaving {count} commit{s} behind, not connected to any of your branches (the last is {})", crate::git::short(commit)))
}

/// The commit of a detached HEAD, which a switch may leave behind; None on a branch.
fn detached<'a>(locals: &[Local], repo: &'a Repo) -> Option<&'a str> {
    repo.head.as_deref().filter(|_| !locals.iter().any(|l| l.current))
}

/// Runs `git switch --quiet <args>` and answers what it did. Quiet, git does not list the
/// uncommitted changes it carries along, which starts a git in each repository nested in this one
/// (`nested.rs`); nor does it warn of the commits a detached HEAD at `left` leaves behind, which
/// are counted here instead.
fn run_switch(git: &mut Git, args: &[&str], branch: &str, left: Option<&str>) -> Value {
    let mut full = vec!["switch", "--quiet"];
    full.extend(args);
    let output = match git.run(&full, None) {
        Ok(output) => output,
        Err(message) => return not_run(git, message),
    };
    let stderr = redact(&String::from_utf8_lossy(&output.stderr));
    if output.exit_code != Some(0) {
        return switch_failed(&stderr, crate::git::failure("switch", &output));
    }
    // git's warnings, such as commits left behind a detached HEAD.
    let mut warning: Vec<String> = stderr.lines().filter(|l| l.starts_with("warning:") || l.starts_with("Warning:")).map(str::to_owned).collect();
    warning.extend(left.and_then(|commit| left_behind(git, commit)));
    let mut answer = json!({ "ok": true, "branch": branch });
    if !warning.is_empty() {
        answer["warning"] = json!(warning.join("\n"));
    }
    answer
}

pub fn exists(git: &mut Git, full: &str) -> Result<bool, Value> {
    let output = git.run(&["rev-parse", "-q", "--verify", &format!("{full}^{{commit}}")], None).map_err(|m| not_run(git, m))?;
    Ok(output.exit_code == Some(0))
}

/// `branch.switch { branch }`.
pub fn switch(git: &mut Git, repo: &Repo, workspace: &str, branch: &str) -> Result<Value, Value> {
    if let Some(answer) = blocked(git, repo) {
        return Ok(answer);
    }
    check_name(git, branch)?;
    let locals = branches::locals(git).map_err(|m| not_run(git, m))?;
    let Some(local) = locals.iter().find(|l| l.name == branch) else {
        return Ok(refusal("not-found", format!("there is no local branch {branch}")));
    };
    if local.current {
        return Ok(json!({ "ok": true, "branch": branch, "already": true }));
    }
    if let Some(answer) = elsewhere(&locals, branch, repo, workspace) {
        return Ok(answer);
    }
    Ok(run_switch(git, &["--no-guess", branch], branch, detached(&locals, repo)))
}

/// `branch.create { name }`: a new branch at HEAD, switched to; uncommitted changes come along.
pub fn create(git: &mut Git, repo: &Repo, name: &str) -> Result<Value, Value> {
    if let Some(answer) = blocked(git, repo) {
        return Ok(answer);
    }
    check_name(git, name)?;
    if exists(git, &format!("refs/heads/{name}"))? {
        return Ok(refusal("exists", format!("a branch named {name} exists already")));
    }
    let answer = run_switch(git, &["--no-track", "-c", name], name, None);
    if answer["ok"] == json!(true) {
        crate::events::branch(git, "branch.created", name, None);
    }
    Ok(answer)
}

/// `branch.track { ref, name? }`: a local branch `name` (by default the remote branch's name)
/// that tracks the remote branch `ref` (`origin/x`), switched to.
pub fn track(git: &mut Git, repo: &Repo, remote_ref: &str, name: Option<&str>) -> Result<Value, Value> {
    if let Some(answer) = blocked(git, repo) {
        return Ok(answer);
    }
    let names = branches::remote_names(git).map_err(|m| not_run(git, m))?;
    let remote = branches::remote_branches(git, &names).map_err(|m| not_run(git, m))?;
    let Some(found) = remote.iter().find(|r| format!("{}/{}", r.remote, r.name) == remote_ref) else {
        return Ok(refusal("not-found", format!("there is no remote branch {}: Fetch, then try again", clip(remote_ref))));
    };
    let name = name.unwrap_or(&found.name);
    check_name(git, name)?;
    let locals = branches::locals(git).map_err(|m| not_run(git, m))?;
    if let Some(local) = locals.iter().find(|l| l.name == name) {
        let tracks = local.upstream.as_ref().is_some_and(|(_, full)| *full == found.full);
        let mut answer = refusal("exists", format!("a local branch named {name} exists already{}", if tracks { ", tracking it: switch to it" } else { "" }));
        answer["tracks"] = json!(tracks);
        return Ok(answer);
    }
    let mut answer = run_switch(git, &["--track", "-c", name, &found.full], name, detached(&locals, repo));
    if answer["ok"] == json!(true) {
        answer["upstream"] = json!(remote_ref);
        crate::events::branch(git, "branch.created", name, Some(remote_ref));
    }
    Ok(answer)
}
