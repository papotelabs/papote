//! The branch chip's **Pull** (its right-click menu): the `pull` handler. It brings the current
//! branch up to date with the branch it tracks, the way the person picks (`mode`):
//!
//! - `ff-only`: only when the branch has no commit of its own; refused (`diverged`) otherwise;
//! - `merge`: a merge commit when both moved (`git merge --no-edit`);
//! - `rebase`: the branch's own commits replayed on top of the upstream (`git rebase`).
//!
//! It is a fetch of the upstream's remote (as the Fetch button's, `fetch.rs`: no prompt, the
//! https and local-folder transports only), then a local merge or rebase onto the upstream's
//! remote-tracking branch: the network part and the part that moves the branch stay apart, so a
//! failed fetch never leaves a half pull. Refused during an operation in progress, on a detached
//! HEAD and for a branch that tracks nothing. A merge or a rebase that meets a conflict stops
//! with the operation in progress and answers `conflicts`: the Changes pane resolves it.
//! A merge commit and a rebase need an author, read as `commit` reads it (`edit::identity`).

use serde_json::{Value, json};

use crate::branches;
use crate::edit::{current_branch, identity, upstream_of};
use crate::git::{Git, Repo, failure};
use crate::limits::Limits;
use crate::network;
use crate::status;
use crate::switch::{blocked, not_run, refusal};

/// How a pull joins the upstream's commits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    FastForward,
    Merge,
    Rebase,
}

impl Mode {
    /// The mode a `mode` argument names; absent: fast-forward only, which never makes a commit.
    pub fn parse(mode: Option<&str>) -> Result<Self, String> {
        match mode {
            None | Some("ff-only") => Ok(Self::FastForward),
            Some("merge") => Ok(Self::Merge),
            Some("rebase") => Ok(Self::Rebase),
            Some(other) => Err(format!("mode must be ff-only, merge or rebase, not {other:?}")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::FastForward => "ff-only",
            Self::Merge => "merge",
            Self::Rebase => "rebase",
        }
    }
}

/// The arguments `pull` takes.
pub const PULL_KEYS: [&str; 1] = ["mode"];

fn count(git: &mut Git, range: &str) -> Result<u64, Value> {
    let out = git.ok(&["rev-list", "--count", range, "--"]).map_err(|m| not_run(git, m))?;
    Ok(String::from_utf8_lossy(&out).trim().parse().unwrap_or(0))
}

/// The answer to a merge or a rebase that exited non-zero.
fn joined_failed(git: &mut Git, mode: Mode, output: &crate::host::RunOutput, upstream: &str) -> Value {
    let command = if mode == Mode::Rebase { "rebase" } else { "merge" };
    let text = failure(command, output);
    let has = |needle: &str| text.contains(needle);
    if has("Not possible to fast-forward") || has("not possible to fast-forward") || has("Diverging branches") {
        return refusal("diverged", format!("the branch and {upstream} both have commits of their own: pull with merge or rebase"));
    }
    if has("would be overwritten") || has("You have unstaged changes") || has("Your index contains uncommitted changes") || has("Please commit or stash them") {
        return refusal("local-changes", format!("changes not committed are in the way: commit or stash them, then pull again. {text}"));
    }
    if has("Please tell me who you are") || has("empty ident name") || has("unable to auto-detect email") {
        return refusal("no-identity", format!("Git does not know who is committing: set the Git plugin's settings Commit author name and email. {text}"));
    }
    if has("index.lock") || has(".lock': File exists") {
        return refusal("locked", format!("another git is writing in this repository: try again once it ends. {text}"));
    }
    // A conflict leaves the merge or the rebase in progress, for the Changes pane to resolve.
    if let Ok(raw) = git.ok(&["status", "--porcelain=v2", "-z", "--untracked-files=no"]) {
        let state = status::parse(&raw);
        if !state.conflicts.is_empty() {
            let mut answer = refusal(
                "conflicts",
                format!("the {command} with {upstream} stopped on conflicts: resolve them in Changes, or abort it (in a terminal, git {command} --abort)"),
            );
            answer["files"] = json!(state.conflicts.iter().map(|c| c.path.as_str()).collect::<Vec<_>>());
            answer["operation"] = json!(command);
            return answer;
        }
    }
    refusal("failed", text)
}

/// `pull { mode? }`: the current branch from the branch it tracks.
pub fn pull(git: &mut Git, repo: &Repo, limits: &Limits, mode: Mode) -> Result<Value, Value> {
    if let Some(answer) = blocked(git, repo) {
        return Ok(answer);
    }
    if repo.unborn {
        return Ok(refusal("no-commits", "there is no commit yet: nothing to pull onto"));
    }
    let Some(branch) = current_branch(git)? else {
        return Ok(refusal("detached", "HEAD is detached: switch to a branch to pull"));
    };
    let Some((remote, tracked)) = upstream_of(git, &branch)? else {
        let mut answer = refusal("no-upstream", format!("{branch} tracks no remote branch: push it first, or switch to a branch that tracks one"));
        answer["branch"] = json!(branch);
        return Ok(answer);
    };
    let names = branches::remote_names(git).map_err(|m| not_run(git, m))?;
    if !names.contains(&remote) {
        return Ok(refusal("no-remote", format!("{branch} tracks {remote}, which is not a remote of this repository")));
    }
    let urls = network::urls(git, &remote, false).map_err(|m| not_run(git, m))?;
    let theirs = tracked.strip_prefix("refs/heads/").unwrap_or(&tracked);
    let work = crate::activity::begin(&format!("pull:{remote}"), format!("Pulling {remote}/{theirs}"));
    let output = match network::run(git, &urls, false, &["fetch", "--recurse-submodules=no", "--end-of-options", &remote]) {
        Ok(output) => output,
        Err(message) => return Ok(not_run(git, message)),
    };
    if output.exit_code != Some(0) {
        return Ok(network::failed("fetch", &output, &remote));
    }
    let tracking = format!("{branch}@{{upstream}}");
    let upstream = match git.ok(&["rev-parse", "--symbolic-full-name", &tracking]) {
        Ok(out) => String::from_utf8_lossy(&out).trim().to_owned(),
        Err(message) => return Ok(refusal("no-upstream", format!("the branch {branch} tracks was not found on {remote} after the fetch: {message}"))),
    };
    let short = upstream.strip_prefix("refs/remotes/").unwrap_or(&upstream).to_owned();
    let behind = count(git, &format!("HEAD..{upstream}"))?;
    let ahead = count(git, &format!("{upstream}..HEAD"))?;
    let done = |pulled: u64, made: Option<&str>| json!({ "ok": true, "branch": branch, "remote": remote, "upstream": short, "mode": mode.name(), "pulled": pulled, "upToDate": pulled == 0, "made": made });
    if behind == 0 {
        work.done();
        return Ok(done(0, None));
    }
    let mut args: Vec<String> = Vec::new();
    // With no commit of its own the branch only moves forward, whatever the mode: no commit made.
    if ahead > 0 {
        if mode == Mode::FastForward {
            return Ok(refusal("diverged", format!("{branch} and {short} both have commits of their own ({ahead} and {behind}): pull with merge or rebase")));
        }
        args.extend(identity(git, limits)?);
        args.extend(["-c".to_owned(), "commit.gpgsign=false".to_owned()]);
    }
    let joined = match (mode, ahead) {
        (_, 0) => vec!["merge", "--ff-only", "--no-stat", "--end-of-options"],
        (Mode::Rebase, _) => vec!["rebase", "--no-autostash", "--end-of-options"],
        _ => vec!["merge", "--no-edit", "--no-stat", "--no-verify", "--end-of-options"],
    };
    args.extend(joined.iter().map(|a| (*a).to_owned()));
    args.push(upstream.clone());
    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = git.run(&refs, None).map_err(|m| not_run(git, m))?;
    if output.exit_code != Some(0) {
        let mode = if ahead == 0 { Mode::FastForward } else { mode };
        return Ok(joined_failed(git, mode, &output, &short));
    }
    let made = match (mode, ahead) {
        (_, 0) => "fast-forward",
        (Mode::Rebase, _) => "rebase",
        _ => "merge",
    };
    work.done();
    crate::events::pull(git, &remote, &branch, behind, mode.name(), Some(made));
    Ok(done(behind, Some(made)))
}
