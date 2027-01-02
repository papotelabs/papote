//! The writes of the Changes pane and the agent (wiki: Git plugin › Slices, G2): `stage`,
//! `unstage`, `commit` and `push`. Like the branch switcher's (`switch.rs`) each answers
//! `{ ok: true, … }` or `{ ok: false, reason, message, … }`: a refusal is an answer, not an error.
//!
//! - **stage / unstage** take repository paths (taken literally, never as patterns) or `all`; the
//!   paths go to git on its standard input (`--pathspec-from-file=-`), so a long list never meets
//!   the command line's limit. Before the first commit there is no HEAD to restore from:
//!   `unstage` then removes the paths from the index (`git rm --cached`, `git read-tree --empty`).
//!   Neither is refused during a merge or a rebase: that is how a conflict is resolved.
//! - **commit** takes the message on standard input (`git commit -F -`), is refused for an empty
//!   message (amending with none keeps the last commit's, `--no-edit`), nothing staged, a conflict or an operation in progress, and for a missing author
//!   (the settings Commit author name and email, else the repository's own `user.*`). Hooks stay
//!   off (`core.hooksPath` of `hardening.rs`) and signing is turned off.
//! - **push** sends one branch to its upstream, or with `setUpstream` to `origin` and sets the
//!   upstream. It never forces: the refspec has no `+`, whatever the repository's config says,
//!   and a rejected push answers `rejected`. It goes only to a remote whose every push URL is
//!   https (`not-https` otherwise: a local folder would run its own hooks as the person), never
//!   to submodules, through `network.rs`, as `fetch` does. A push stopped for time says it may
//!   have reached the remote.
//! - **stage** is refused (`markers`) for a conflicted file that still has conflict markers. A
//!   target that covers a repository nested in this one is staged beside it (`nested.rs`).
//! - An agent's **commit** names its conversation in a `Papote-Conversation` trailer.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::branches;
use crate::fetch::pick_for;
use crate::git::{Git, Kind, Repo, failure};
use crate::host::RunOutput;
use crate::limits::Limits;
use crate::network;
use crate::paths::{clip, repo_path};
use crate::status;
use crate::switch::{blocked, check_name, exists, not_run, refusal};

/// The most paths one `stage` or `unstage` takes.
pub const MAX_PATHS: usize = 5000;
/// The longest commit message taken, in bytes.
pub const MAX_MESSAGE: usize = 1 << 20;
/// How long a push may take on its own, for the agent's tool (a call has 120 s in all).
pub const PUSH_TOOL_MS: u32 = 100_000;

/// What `stage` and `unstage` act on.
#[derive(Debug, PartialEq, Eq)]
pub struct Targets {
    /// Repository paths, as git takes them.
    pub paths: Vec<String>,
    /// Everything.
    pub all: bool,
}

/// The arguments `stage` and `unstage` take, as a handler and as a tool.
pub const TARGET_KEYS: [&str; 2] = ["paths", "all"];
/// The arguments `commit` takes.
pub const COMMIT_KEYS: [&str; 2] = ["message", "amend"];
/// The arguments `push` takes.
pub const PUSH_KEYS: [&str; 3] = ["remote", "branch", "setUpstream"];

/// Reads a `stage` or `unstage` call's arguments ([`TARGET_KEYS`] only).
pub fn targets_of(args: &Args) -> Result<Targets, String> {
    args.only(&TARGET_KEYS)?;
    targets(args.get("paths"), args.opt_bool("all")?)
}

/// Reads a `commit` call's arguments ([`COMMIT_KEYS`] only); the conversation is not one of them.
pub fn commit_of<'a>(args: &Args<'a>) -> Result<CommitArgs<'a>, String> {
    args.only(&COMMIT_KEYS)?;
    Ok(CommitArgs { message: args.string("message")?, amend: args.flag("amend")?, conversation: None })
}

/// Reads a `push` call's arguments ([`PUSH_KEYS`] only).
pub fn push_of<'a>(args: &Args<'a>) -> Result<PushArgs<'a>, String> {
    args.only(&PUSH_KEYS)?;
    Ok(PushArgs { remote: args.opt_string("remote")?, branch: args.opt_string("branch")?, set_upstream: args.flag("setUpstream")?, bound: None })
}

/// Reads the `paths` and `all` arguments: exactly one of the two is given. Err is a bad call.
pub fn targets(paths: Option<&Value>, all: Option<bool>) -> Result<Targets, String> {
    let all = all.unwrap_or(false);
    let paths = match paths {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().ok_or_else(|| "paths must be an array of strings".to_owned()).and_then(repo_path))
            .collect::<Result<Vec<_>, _>>()?,
        Some(_) => return Err("paths must be an array of strings".to_owned()),
    };
    if all && !paths.is_empty() {
        return Err("give paths or all: true, not both".to_owned());
    }
    if !all && paths.is_empty() {
        return Err("give the paths to act on (paths: [...]) or all: true".to_owned());
    }
    if paths.len() > MAX_PATHS {
        return Err(format!("{} paths is too many (at most {MAX_PATHS}): use all: true, or fewer paths", paths.len()));
    }
    Ok(Targets { paths, all })
}

/// The paths as `--pathspec-file-nul` reads them.
pub(crate) fn pathspec(paths: &[String]) -> Vec<u8> {
    paths.iter().flat_map(|p| p.bytes().chain(std::iter::once(0))).collect()
}

/// A failed write's answer, from git's message.
fn failed(command: &str, output: &RunOutput) -> Value {
    let message = failure(command, output);
    let has = |needle: &str| message.contains(needle);
    if has("index.lock") || has(".lock': File exists") {
        refusal("locked", format!("another git is writing in this repository (its index.lock is there): try again once it ends. {message}"))
    } else if has("did not match any files") || has("did not match any file(s)") {
        refusal("not-found", format!("a path is not in the repository: {message}"))
    } else if has("paths are ignored") {
        refusal("ignored", format!("a path is ignored by .gitignore: {message}"))
    } else {
        refusal("failed", message)
    }
}

/// Runs git for a write: its output when it exits 0, else the answer to give.
pub(crate) fn run(git: &mut Git, args: &[&str], stdin: Option<&[u8]>) -> Result<RunOutput, Value> {
    let output = git.run(args, stdin).map_err(|m| not_run(git, m))?;
    if output.exit_code == Some(0) {
        return Ok(output);
    }
    let command = crate::hardening::command(args).map_or("git", |(_, command)| command);
    Err(failed(command, &output))
}

/// The largest conflicted file read for markers before it is staged.
const MARKER_READ_MAX: u64 = 16 * 1024 * 1024;

/// The conflicted files `targets` cover (a path, a folder above it, or all) whose text still has
/// conflict markers: staging one would mark it resolved with its `<<<<<<<` lines in it.
fn unresolved(git: &mut Git, targets: &Targets) -> Result<Vec<String>, Value> {
    let raw = git.ok(&["status", "--porcelain=v2", "-z", "--untracked-files=no"]).map_err(|m| not_run(git, m))?;
    let state = status::parse(&raw);
    let covers =
        |path: &str| targets.all || targets.paths.iter().any(|t| path == t || path.strip_prefix(t.trim_end_matches('/')).is_some_and(|r| r.starts_with('/')));
    let mut left = Vec::new();
    for conflict in state.conflicts.iter().filter(|c| covers(&c.path)) {
        let name = format!("{}/{}", git.cwd.trim_end_matches('/'), conflict.path);
        // A side deleted has no file, and so no marker.
        if git.host().file_size(&name).is_none_or(|size| size > MARKER_READ_MAX) {
            continue;
        }
        if git.host().read(&name).is_some_and(|bytes| crate::explore::markers_left(&String::from_utf8_lossy(&bytes)) > 0) {
            left.push(conflict.path.clone());
        }
    }
    Ok(left)
}

/// `stage { paths } | { all: true }`: `git add`. A deleted file is staged as a deletion. Refused
/// (`markers`) when a conflicted file it covers still has conflict markers.
pub fn stage(git: &mut Git, targets: &Targets) -> Result<Value, Value> {
    let left = unresolved(git, targets)?;
    if !left.is_empty() {
        let mut answer = refusal(
            "markers",
            format!(
                "{} still {} conflict markers (<<<<<<<): staging marks a conflict resolved, so resolve {} first (or stage it in a terminal if the markers are meant to stay)",
                left.join(", "),
                if left.len() == 1 { "has" } else { "have" },
                if left.len() == 1 { "it" } else { "them" },
            ),
        );
        answer["files"] = json!(left);
        return Err(answer);
    }
    if !crate::nested::stage(git, targets)? {
        if targets.all {
            run(git, &["add", "--all"], None)?;
        } else {
            run(git, &["add", "--pathspec-from-file=-", "--pathspec-file-nul"], Some(&pathspec(&targets.paths)))?;
        }
    }
    Ok(if targets.all { json!({ "ok": true, "all": true }) } else { json!({ "ok": true, "all": false, "count": targets.paths.len() }) })
}

/// `unstage { paths } | { all: true }`: `git restore --staged`, and before the first commit
/// `git rm --cached`; the files in the working folder are never touched.
pub fn unstage(git: &mut Git, repo: &Repo, targets: &Targets) -> Result<Value, Value> {
    if targets.all {
        if repo.unborn {
            run(git, &["read-tree", "--empty"], None)?;
        } else {
            run(git, &["restore", "--staged", "--", "."], None)?;
        }
        return Ok(json!({ "ok": true, "all": true }));
    }
    let input = pathspec(&targets.paths);
    if repo.unborn {
        run(git, &["rm", "--cached", "-r", "-f", "-q", "--pathspec-from-file=-", "--pathspec-file-nul"], Some(&input))?;
    } else {
        run(git, &["restore", "--staged", "--pathspec-from-file=-", "--pathspec-file-nul"], Some(&input))?;
    }
    Ok(json!({ "ok": true, "all": false, "count": targets.paths.len() }))
}

/// The `-c user.…` options of a commit: the settings first, else what the repository's config
/// has; a refusal naming what is missing.
pub fn identity(git: &mut Git, limits: &Limits) -> Result<Vec<String>, Value> {
    let mut options = Vec::new();
    let mut missing = Vec::new();
    for (key, setting, name) in [("user.name", &limits.user_name, "userName"), ("user.email", &limits.user_email, "userEmail")] {
        if let Some(value) = setting {
            options.push("-c".to_owned());
            options.push(format!("{key}={value}"));
            continue;
        }
        let output = git.run(&["config", "--get", key], None).map_err(|m| not_run(git, m))?;
        if output.exit_code != Some(0) || String::from_utf8_lossy(&output.stdout).trim().is_empty() {
            missing.push(name);
        }
    }
    if missing.is_empty() {
        return Ok(options);
    }
    let mut answer = refusal(
        "no-identity",
        format!(
            "Git does not know who is committing: set {} in the Git plugin's settings (Commit author name, Commit author email), or git config user.name and user.email in this repository",
            missing.join(" and ")
        ),
    );
    answer["missing"] = json!(missing);
    Err(answer)
}

/// The answer to a `git commit` that exited non-zero: a refusal when git names a known cause.
fn commit_failure(output: &RunOutput) -> Value {
    let text = failure("commit", output);
    if text.contains("Please tell me who you are") || text.contains("empty ident name") || text.contains("unable to auto-detect email") {
        return refusal("no-identity", format!("Git does not know who is committing: set the Git plugin's settings Commit author name and email. {text}"));
    }
    if text.contains("nothing to commit") || text.contains("no changes added to commit") {
        return refusal("nothing-staged", "nothing is staged: stage the files to commit first");
    }
    failed("commit", output)
}

/// What `commit` is asked.
pub struct CommitArgs<'a> {
    pub message: &'a str,
    pub amend: bool,
    /// The id of the conversation whose agent commits (`_meta["papote/conversation"].id` of a
    /// tool call): the commit then carries `Papote-Conversation: <id>`, which blame and the
    /// gutter read. None for the person's own commit, from the pane.
    pub conversation: Option<&'a str>,
}

/// The trailer naming the conversation that made a commit (wiki: Git plugin › The agent's tools).
pub const TRAILER: &str = "Papote-Conversation";

/// `commit { message, amend? }`: what is staged, as one commit; with `amend` it replaces the
/// last one (what is staged, if anything, goes into it). An agent's commit carries [`TRAILER`].
pub fn commit(git: &mut Git, repo: &Repo, limits: &Limits, commit: &CommitArgs) -> Result<Value, Value> {
    let (message, amend) = (commit.message, commit.amend);
    if let Some(answer) = blocked(git, repo) {
        return Ok(answer);
    }
    // Amending with no message keeps the last commit's (`--no-edit`).
    let keep = amend && message.trim().is_empty();
    if message.trim().is_empty() && !amend {
        return Ok(refusal("empty-message", "the commit message is empty: say what the change does"));
    }
    if message.contains('\0') || message.len() > MAX_MESSAGE {
        return Ok(refusal("invalid-message", "the commit message has a NUL character or is over 1 MiB"));
    }
    if amend && repo.unborn {
        return Ok(refusal("no-commits", "there is no commit to amend yet"));
    }
    let raw = git.ok(&["status", "--porcelain=v2", "-z", "--untracked-files=no"]).map_err(|m| not_run(git, m))?;
    let state = status::parse(&raw);
    if !state.conflicts.is_empty() {
        let mut answer = refusal("conflicts", "files have merge conflicts: resolve and stage them first");
        answer["files"] = json!(state.conflicts.iter().map(|c| c.path.as_str()).collect::<Vec<_>>());
        return Ok(answer);
    }
    let staged = state.changes.iter().any(|c| c.staged != '.' && c.staged != '?');
    if !amend && !staged {
        return Ok(refusal("nothing-staged", "nothing is staged: stage the files to commit first"));
    }
    // Amending with neither a message nor a change would rewrite the last commit as it is.
    if keep && !staged {
        return Ok(refusal(
            "nothing-staged",
            "nothing is staged and no message is given: amending would change nothing; stage a change, or give the new message",
        ));
    }
    if amend && crate::nested::empty_amend(git)? {
        return Ok(refusal("failed", "amending would leave the last commit with no change, and git makes no empty commit: stage a change first"));
    }
    let options = identity(git, limits)?;
    // A trailer the message has already (an amend that keeps it) is not added twice.
    let mut args: Vec<&str> = vec!["-c", "commit.gpgsign=false", "-c", "trailer.ifexists=addIfDifferent"];
    args.extend(options.iter().map(String::as_str));
    if keep {
        args.extend(["commit", "--quiet", "--no-verify", "--amend", "--no-edit"]);
    } else {
        args.extend(["commit", "--quiet", "--no-verify", "--cleanup=whitespace", "-F", "-"]);
        if amend {
            args.push("--amend");
        }
    }
    // An id that is not one an address can carry is not written: the gutter would not link it. A
    // message kept as it was gets it too, so the lines the amend adds are blamed on this conversation.
    let trailer = commit.conversation.and_then(crate::gutter::conversation_id).map(|id| format!("{TRAILER}={id}"));
    if let Some(trailer) = &trailer {
        args.extend(["--trailer", trailer]);
    }
    let output = git.run(&args, (!keep).then_some(message.as_bytes())).map_err(|m| not_run(git, m))?;
    if output.exit_code != Some(0) {
        return Ok(commit_failure(&output));
    }
    let hash = git.ok(&["rev-parse", "--short=7", "HEAD"]).map_err(|m| not_run(git, m))?;
    let branch = current_branch(git)?;
    let hash = String::from_utf8_lossy(&hash).trim().to_owned();
    let kept = if keep { String::from_utf8_lossy(&git.ok(&["log", "-1", "--format=%s"]).map_err(|m| not_run(git, m))?).into_owned() } else { String::new() };
    let said = if keep { kept.as_str() } else { message };
    let summary = clip(said.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim());
    crate::events::commit(git, &hash, branch.as_deref(), &summary, amend, commit.conversation);
    Ok(json!({
        "ok": true,
        "commit": hash,
        "branch": branch,
        "summary": summary,
        "amended": amend,
    }))
}

/// What `push` is asked.
pub struct PushArgs<'a> {
    pub remote: Option<&'a str>,
    pub branch: Option<&'a str>,
    pub set_upstream: bool,
    /// Where a caller that checked the target first (`pull_request.rs`) has the push go; None
    /// for `git.push`, which reads it from the branch's config.
    pub bound: Option<Bound<'a>>,
}

/// A push's target as its caller checked it: the remote's branch, and the push URLs it read. The
/// push goes to that branch, and is refused when the URLs are no longer those, so a config
/// changed in between cannot send it elsewhere.
#[derive(Clone, Copy)]
pub struct Bound<'a> {
    /// `refs/heads/<name>` on the remote.
    pub to: &'a str,
    pub urls: &'a [String],
}

/// The branch HEAD is on; None when detached.
pub(crate) fn current_branch(git: &mut Git) -> Result<Option<String>, Value> {
    crate::worktree::current_branch(git).map_err(crate::finish::failed)
}

/// The value of the config `key`; None when it is not set or empty.
pub(crate) fn config_value(git: &mut Git, key: &str) -> Result<Option<String>, Value> {
    let output = git.run(&["config", "--get", key], None).map_err(|m| not_run(git, m))?;
    Ok((output.exit_code == Some(0)).then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned()).filter(|v| !v.is_empty()))
}

/// The remote and the branch `branch` tracks, from its config.
pub(crate) fn upstream_of(git: &mut Git, branch: &str) -> Result<Option<(String, String)>, Value> {
    let remote = config_value(git, &format!("branch.{branch}.remote"))?;
    let merge = config_value(git, &format!("branch.{branch}.merge"))?;
    Ok(match (remote, merge) {
        (Some(remote), Some(merge)) if remote != "." && merge.starts_with("refs/heads/") => Some((remote, merge)),
        _ => None,
    })
}

/// The answer to a push stopped for time: git may have sent the update before it was stopped.
pub fn push_timed_out(message: &str, remote: &str, branch: &str) -> Value {
    let mut answer = refusal(
        "timeout",
        format!(
            "the push was stopped before git said how it ended, so {branch} may have reached {remote} or not: Fetch to check, then push again if it did not. {message}"
        ),
    );
    answer["remote"] = json!(remote);
    answer["branch"] = json!(branch);
    answer
}

/// `push { remote?, branch?, setUpstream? }`: the branch (by default the current one) to the
/// branch it tracks, or to the same name on the remote (by default `origin`) when it tracks none
/// and `setUpstream` or a `remote` is given. Never forced.
pub fn push(git: &mut Git, repo: &Repo, args: &PushArgs) -> Result<Value, Value> {
    if repo.unborn {
        return Ok(refusal("no-commits", "there is no commit to push yet: commit first"));
    }
    let branch = match args.branch {
        Some(branch) => {
            check_name(git, branch)?;
            if !exists(git, &format!("refs/heads/{branch}"))? {
                return Ok(refusal("not-found", format!("there is no local branch {branch}")));
            }
            branch.to_owned()
        }
        None => match current_branch(git)? {
            Some(branch) => branch,
            None => return Ok(refusal("detached", "HEAD is detached: switch to a branch to push it")),
        },
    };
    let names = branches::remote_names(git).map_err(|m| not_run(git, m))?;
    let upstream = upstream_of(git, &branch)?;
    let remote = match (args.remote, &upstream) {
        (None, Some((remote, _))) if names.contains(remote) => remote.clone(),
        _ => pick_for(&names, args.remote, "push to")?,
    };
    let tracked = upstream.filter(|(upstream_remote, _)| *upstream_remote == remote);
    if tracked.is_none() && args.remote.is_none() && !args.set_upstream {
        let mut answer = refusal("no-upstream", format!("{branch} has no upstream branch: push it with setUpstream to publish it to {remote} and track it"));
        answer["branch"] = json!(branch);
        answer["remote"] = json!(remote);
        return Ok(answer);
    }
    let urls = network::urls(git, &remote, true).map_err(|m| not_run(git, m))?;
    if let Some(answer) = network::push_refusal(&urls, &remote) {
        return Ok(answer);
    }
    if let Some(bound) = args.bound
        && bound.urls != urls.as_slice()
    {
        let mut answer =
            refusal("remote-changed", format!("the push URLs of {remote} changed while the call ran: nothing was pushed. Check the remote, then try again"));
        answer["remote"] = json!(remote);
        return Ok(answer);
    }
    let was_tracked = tracked.is_some();
    let destination = match args.bound {
        Some(bound) => bound.to.to_owned(),
        None => tracked.map_or_else(|| format!("refs/heads/{branch}"), |(_, merge)| merge),
    };
    let refspec = format!("refs/heads/{branch}:{destination}");
    // `followTags` is cleared and the refspec has no `+`: a config that forces or adds refs does
    // not. Submodules are never pushed: their remotes are not checked.
    let mut command = vec!["-c", "push.followTags=false", "push", "--porcelain", "--no-verify", "--recurse-submodules=no"];
    if args.set_upstream {
        command.push("-u");
    }
    command.extend(["--end-of-options", &remote, &refspec]);
    // A pull request's push is a step of its own activity (`pull_request.rs`), not a second one.
    let work = args.bound.is_none().then(|| crate::activity::begin(&format!("push:{remote}"), format!("Pushing {branch} to {remote}")));
    let output = match network::run(git, &urls, true, &command) {
        Ok(output) => output,
        Err(message) if git.refused == Some(Kind::Timeout) => return Ok(push_timed_out(&message, &remote, &branch)),
        Err(message) => return Ok(not_run(git, message)),
    };
    if output.exit_code != Some(0) {
        let mut answer = network::failed("push", &output, &remote);
        answer["branch"] = json!(branch);
        // With several push URLs, one may take the push before another fails: still a failure,
        // but the remote changed, which the caller must know to read the branches again.
        if updated_a_ref(&String::from_utf8_lossy(&output.stdout)) {
            let message = answer["message"].as_str().unwrap_or_default();
            answer["message"] = json!(format!("{message}. Some push URLs of {remote} took {branch} before that: the remote may have it in part"));
            answer["partlyPushed"] = json!(true);
        }
        return Ok(answer);
    }
    if let Some(work) = work {
        work.done();
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let flag = stdout.lines().find(|l| l.contains('\t')).and_then(|l| l.chars().next());
    let name = destination.strip_prefix("refs/heads/").unwrap_or(&destination);
    let tracks = was_tracked || args.set_upstream;
    if flag != Some('=') {
        crate::events::push(git, &remote, &branch, &destination, flag == Some('*'), &stdout);
    }
    Ok(json!({
        "ok": true,
        "remote": remote,
        "branch": branch,
        "ref": destination,
        "upToDate": flag == Some('='),
        "newBranch": flag == Some('*'),
        "upstream": tracks.then(|| format!("{remote}/{name}")),
        "upstreamSet": args.set_upstream,
    }))
}

/// Whether `git push --porcelain`'s output says a ref was changed on a remote: a line
/// `<flag>\t<from>:<to>\t…` whose flag is a fast-forward (` `), a forced update (`+`), a deletion
/// (`-`) or a new ref (`*`); `=` (up to date) and `!` (rejected) change nothing.
fn updated_a_ref(stdout: &str) -> bool {
    stdout.lines().filter(|line| line.contains('\t')).filter_map(|line| line.chars().next()).any(|flag| matches!(flag, ' ' | '+' | '-' | '*'))
}
