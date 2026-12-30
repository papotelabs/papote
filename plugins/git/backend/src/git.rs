//! Running git for one tool call, and finding the repository it reads (wiki: Git plugin ›
//! Permissions, Edge states). Every run carries the same options before the command:
//! `-c safe.directory=<the folder>` for the folder Git was granted and the working folder (never a
//! wildcard), the options of `hardening.rs` (no hook, no transport but https and local folders, no
//! textconv or external diff, and the repository's config checked once per call for keys that
//! name a program), unquoted paths, no colour, no pager and literal pathspecs; and
//! `GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0` (a read never takes `index.lock` from the
//! person's terminal), `LC_ALL=C`.

use std::time::{Duration, Instant};

use crate::hardening;
use crate::host::{Host, HttpRequest, HttpResponse, Run, RunOutput};
use crate::paths::{normalize, parse_sq_quote, redact, relative_to};

/// The folder the component names the workspace by (wiki: Plugin sandbox › Names inside the component).
pub const WORKSPACE: &str = "/workspace";

pub struct Git<'a> {
    host: &'a mut dyn Host,
    /// The working folder, by its name in the component.
    pub cwd: String,
    safe: Vec<String>,
    timeout_ms: u32,
    /// When set, the end of the call's time: every run gets what is left of it, at most
    /// `timeout_ms` (a handler has 15 s in all, wiki: Plugin runtime).
    deadline: Option<Instant>,
    /// Why the last run did not start or ended early, for the views' edge states.
    pub refused: Option<Kind>,
    /// Variables added to every run's environment after the fixed ones (fetch's, `fetch.rs`).
    extra_env: Vec<(String, String)>,
    /// Whether the last run did not start because the runner refused an `env` value (a `secret:`
    /// reference to a secret that is not set, or the store is locked): `network.rs` then goes on
    /// without it.
    pub env_refused: bool,
    /// The repository's config listing, read for keys that name a program or change a remote's
    /// connection (`hardening.rs`): None until the first command that could run one, then kept
    /// for the call's later commands. A `Git` lives for one call, so a view's next refresh reads
    /// it again.
    config: Option<Result<Vec<u8>, String>>,
    /// Whether the call pushed commits before its last step (`pull_request.rs`): the views read
    /// the repository again even when that step then fails.
    pub pushed: bool,
}

/// Below this much time left, a run is not started: it could not finish.
const LEAST_MS: u128 = 200;
/// What a request over `wasi:http` leaves of the call's time: its answer is still to be read
/// and sent back.
const HTTP_MARGIN_MS: u128 = 500;
/// Below this much time for it, a request is not sent: GitHub could not answer.
const HTTP_LEAST_MS: u128 = 1_000;
/// How the Err of a request that was not sent for lack of time starts (`github::unanswered`).
pub const HTTP_NOT_SENT: &str = "the request was not sent: the call ran out of time";

/// The time a request that asks for `asked_ms` gets when `left` of the call's time is left
/// (None: the call has no deadline): what is left less [`HTTP_MARGIN_MS`] when that is the
/// shorter. None when that is under [`HTTP_LEAST_MS`]: the request is not sent.
pub fn http_timeout(asked_ms: u32, left: Option<Duration>) -> Option<u32> {
    let Some(left) = left else { return Some(asked_ms) };
    let ours = left.as_millis().saturating_sub(HTTP_MARGIN_MS);
    (ours >= HTTP_LEAST_MS).then(|| asked_ms.min(u32::try_from(ours).unwrap_or(u32::MAX)))
}

/// What kind of refusal a call ended in: the views draw each edge state from it (wiki: Git
/// plugin › Edge states); the agent's tools only take the sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    NotRepository,
    Outside,
    /// The folder is a linked worktree (`git worktree add`) of a repository whose own folder is
    /// outside the workspace: its git directory differs from the common one, which Git cannot reach.
    LinkedWorktree,
    /// The repository keeps its data in a folder outside the workspace that is no working folder:
    /// a linked worktree of a bare repository or of one made with `--separate-git-dir`, or the
    /// main checkout of the latter. There is no repository folder to point the workspace at.
    GitDirElsewhere,
    /// No working folder: a bare repository, or a folder inside a git directory (both drawn as
    /// the bare repository's edge state, `bare`).
    Bare,
    GitMissing,
    Timeout,
    Failed,
    /// A view asked for a worktree (`folder`) that git does not list at `.papote/work/<slug>`:
    /// the view falls back to the main checkout (`viewed.rs`).
    WorktreeGone,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::NotRepository => "not-repository",
            Self::Outside => "outside",
            Self::LinkedWorktree => "linked-worktree",
            Self::GitDirElsewhere => "git-dir-elsewhere",
            Self::Bare => "bare",
            Self::GitMissing => "git-missing",
            Self::Timeout => "timeout",
            Self::Failed => "failed",
            Self::WorktreeGone => "worktree-gone",
        }
    }
}

/// A refusal: its kind and the sentence that says what to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub kind: Kind,
    pub message: String,
}

impl From<Refusal> for String {
    fn from(refusal: Refusal) -> Self {
        refusal.message
    }
}

/// The repository a call reads.
#[derive(Debug, Clone)]
pub struct Repo {
    /// The working folder's host path, `/`-separated: what the answers name.
    pub top: String,
    /// The git directory, by its name in the component (a worktree's own, under the common one).
    pub git_dir: String,
    /// No commit yet: HEAD names a branch that does not exist.
    pub unborn: bool,
    /// The commit id HEAD is at (the full hash); None when unborn.
    pub head: Option<String>,
}

impl<'a> Git<'a> {
    pub fn new(host: &'a mut dyn Host, cwd: &str, safe: Vec<String>, timeout_ms: u32) -> Self {
        Self {
            host,
            cwd: cwd.to_owned(),
            safe,
            timeout_ms,
            deadline: None,
            refused: None,
            extra_env: Vec::new(),
            env_refused: false,
            config: None,
            pushed: false,
        }
    }

    /// One request over `wasi:http`, through the host (`github.rs` builds it). In a call with a
    /// deadline it gets at most what is left of the call's time ([`http_timeout`]), so its answer,
    /// a failure included, comes within the call's time and not after the core gave up on the
    /// call; with too little left it is not sent, and Err starts with [`HTTP_NOT_SENT`].
    pub fn http(&mut self, request: &HttpRequest) -> Result<HttpResponse, String> {
        match http_timeout(request.timeout_ms, self.time_left()) {
            None => {
                self.refused = Some(Kind::Timeout);
                Err(format!("{HTTP_NOT_SENT} (a view's call has 15 s in all, and its git commands took most of them); try again"))
            }
            Some(timeout_ms) if timeout_ms == request.timeout_ms => self.host.http(request),
            Some(timeout_ms) => self.host.http(&HttpRequest { timeout_ms, ..request.clone() }),
        }
    }

    /// A `conversation.*` request to the core, through the host ([`Host::conversation`]); the core
    /// takes the conversation from the tool call being served.
    pub fn conversation(&mut self, method: &str, params: &serde_json::Value) -> Result<serde_json::Value, String> {
        self.host.conversation(method, params)
    }

    /// Sets how long one run may take, for a command that waits on the network.
    pub fn set_timeout(&mut self, timeout_ms: u32) {
        self.timeout_ms = timeout_ms;
    }

    /// Runs the later commands in another folder of the workspace (a conversation's worktree),
    /// `cwd` by its name in the component and `host` its host path, which becomes a safe
    /// directory too. The config listing is read again there: a worktree has its own scope.
    pub fn set_cwd(&mut self, cwd: &str, host: &str) {
        self.cwd = cwd.to_owned();
        if !self.safe.iter().any(|s| s == host) {
            self.safe.push(host.to_owned());
        }
        self.config = None;
    }

    /// Takes `key` out of the environment added by [`Git::env`].
    pub fn remove_env(&mut self, key: &str) {
        self.extra_env.retain(|(k, _)| k != key);
    }

    /// Bounds every later run by `deadline`, the end of the call's time.
    pub fn until(mut self, deadline: Option<Instant>) -> Self {
        self.set_deadline(deadline);
        self
    }

    /// [`Git::until`] on a `Git` already made.
    pub fn set_deadline(&mut self, deadline: Option<Instant>) {
        self.deadline = deadline;
    }

    /// The end of the call's time; None when it has none.
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// The end of a part of the call that has `ms` of its own, from now: never later than the
    /// call's own end. The caller sets it ([`Git::set_deadline`]) and puts the call's back after.
    pub fn sooner(&self, ms: u64) -> Instant {
        let end = self.host.now() + Duration::from_millis(ms);
        self.deadline.map_or(end, |deadline| deadline.min(end))
    }

    /// What is left of the call's time; None when it has no deadline.
    pub fn time_left(&self) -> Option<Duration> {
        self.deadline.map(|deadline| deadline.saturating_duration_since(self.host.now()))
    }

    /// Whether too little of the call's time is left to start a run.
    pub fn spent(&self) -> bool {
        self.time_left().is_some_and(|left| left.as_millis() < LEAST_MS)
    }

    /// Adds `key=value` to the environment of every later run; only a key of
    /// [`hardening::ENV_ALLOWED`], any other is dropped and logged (a bug, never the repository's).
    pub fn env(&mut self, key: &str, value: &str) {
        if !hardening::ENV_ALLOWED.contains(&key) {
            eprintln!("git: the variable {key} is not one a run may carry; dropped");
            return;
        }
        self.extra_env.push((key.to_owned(), value.to_owned()));
    }

    /// A refusal of the kind the last run left, or `Failed`.
    pub fn refusal(&self, message: String) -> Refusal {
        Refusal { kind: self.refused.unwrap_or(Kind::Failed), message }
    }

    pub fn host(&self) -> &dyn Host {
        &*self.host
    }

    /// Reports an event for the Activity feed (`events.rs`); never fails the call.
    pub fn report(&mut self, event: &papote_plugin_sdk::events::Event) {
        self.host.event(event);
    }

    fn full_args(&self, args: &[&str]) -> Vec<String> {
        let mut full = hardening::global_options(self.safe.iter().map(String::as_str));
        // `check-ignore` refuses the flag: it takes path names, never pathspec magic or globs.
        if !matches!(hardening::command(args), Some((_, "check-ignore"))) {
            full.push("--literal-pathspecs".to_owned());
        }
        full.extend(hardening::with_command_options(args));
        full
    }

    /// Reads the repository's config once per call and refuses the call when it sets a key that
    /// names a program, or for a command that reaches a remote (`network`) one that changes the
    /// connection (`hardening.rs`); the later commands of the call are checked on the same listing.
    pub fn check_config(&mut self, network: bool) -> Result<(), String> {
        if self.config.is_none() {
            let listing = self
                .run_unchecked(&hardening::CONFIG_LIST, None)
                .and_then(|output| if output.exit_code == Some(0) { Ok(output.stdout) } else { Err(failure("config", &output)) });
            self.config = Some(listing);
        }
        let refused = match &self.config {
            Some(Ok(listing)) => hardening::refused_key(listing, network),
            Some(Err(message)) => return Err(message.clone()),
            None => None,
        };
        match refused {
            Some((scope, key)) => {
                self.refused = Some(Kind::Failed);
                Err(hardening::refusal("Git", &scope, &key))
            }
            None => Ok(()),
        }
    }

    /// Runs `git <args>`, whatever it exits with; Err when it did not start or ran out of time, or
    /// when the repository's config names a program and the command could run it (or changes the
    /// connection and the command reaches a remote).
    pub fn run(&mut self, args: &[&str], stdin: Option<&[u8]>) -> Result<RunOutput, String> {
        if let Some((_, command)) = hardening::command(args)
            && hardening::needs_check(command)
        {
            self.check_config(hardening::is_network(command))?;
        }
        self.run_unchecked(args, stdin)
    }

    fn run_unchecked(&mut self, args: &[&str], stdin: Option<&[u8]>) -> Result<RunOutput, String> {
        let full = self.full_args(args);
        self.env_refused = false;
        let mut env: Vec<(String, String)> =
            [("GIT_TERMINAL_PROMPT", "0"), ("GIT_OPTIONAL_LOCKS", "0"), ("LC_ALL", "C")].iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        env.extend(self.extra_env.iter().cloned());
        let command = args.first().copied().unwrap_or("git");
        let mut timeout_ms = self.timeout_ms;
        if let Some(left) = self.time_left() {
            let left = left.as_millis();
            if left < LEAST_MS {
                self.refused = Some(Kind::Timeout);
                return Err(format!(
                    "git {command} was not started: the call ran out of time (a view's call has 15 s for all its git commands); try again, or narrow it"
                ));
            }
            timeout_ms = timeout_ms.min(u32::try_from(left).unwrap_or(u32::MAX));
        }
        let run = Run { args: &full, cwd: &self.cwd, env: &env, stdin, timeout_ms };
        let output = match self.host.git(&run) {
            Ok(output) => output,
            Err(error) => {
                self.env_refused = matches!(error, crate::host::RunError::EnvRefused(_));
                self.refused = Some(if error.is_missing() { Kind::GitMissing } else { Kind::Failed });
                return Err(error.sentence("git", "Git", &self.cwd));
            }
        };
        if output.timed_out {
            self.refused = Some(Kind::Timeout);
            if timeout_ms < self.timeout_ms {
                return Err(format!(
                    "git {command} was stopped: the call ran out of time (a view's call has 15 s for all its git commands); try again, or narrow it"
                ));
            }
            return Err(format!(
                "git {command} took longer than {} s and was stopped (the setting Time a read may take, timeoutReadS): narrow the call (a path, a range, a lower limit)",
                self.timeout_ms / 1000
            ));
        }
        Ok(output)
    }

    /// Runs `git <args>` and answers its output when it exits 0, else git's message.
    pub fn ok(&mut self, args: &[&str]) -> Result<Vec<u8>, String> {
        self.ok_with(args, None)
    }

    pub fn ok_with(&mut self, args: &[&str], stdin: Option<&[u8]>) -> Result<Vec<u8>, String> {
        let output = self.run(args, stdin)?;
        if output.exit_code == Some(0) { Ok(output.stdout) } else { Err(failure(args.first().copied().unwrap_or("git"), &output)) }
    }
}

/// git's own message for a run that failed: its standard error, credentials taken out, cut.
pub fn failure(command: &str, output: &RunOutput) -> String {
    let stderr = redact(String::from_utf8_lossy(&output.stderr).trim());
    let mut text: String = stderr.chars().take(2000).collect();
    if text.is_empty() {
        text = match output.exit_code {
            Some(code) => format!("exit code {code}"),
            None => "it was stopped".to_owned(),
        };
    }
    format!("git {command} failed: {text}")
}

/// Finds the workspace folder's host path: the runner puts it in place of `${workspace}` in an
/// argument, and `git rev-parse --sq-quote` prints the argument back. Run in `/data`, outside any
/// repository, so neither ownership nor a broken repository can stop it.
pub fn workspace_host_path(host: &mut dyn Host, timeout_ms: u32, deadline: Option<Instant>) -> Result<String, Refusal> {
    let mut git = Git::new(host, "/data", Vec::new(), timeout_ms).until(deadline);
    let out = git.ok(&["rev-parse", "--sq-quote", "${workspace}"]).map_err(|m| git.refusal(m))?;
    let text = String::from_utf8_lossy(&out);
    parse_sq_quote(&text).map(|path| normalize(&path)).ok_or_else(|| git.refusal(format!("git did not print the workspace folder back: {}", text.trim())))
}

/// A commit's hash as the views and messages show it: its first 7 characters.
pub fn short(hash: &str) -> &str {
    hash.get(..7).unwrap_or(hash)
}

/// The end of a call's time, `ms` from now.
pub fn deadline_in(ms: u64) -> Instant {
    Instant::now() + Duration::from_millis(ms)
}

/// The working folder of a call: the conversation's (`_meta["papote/workingFolder"]`) when it
/// lies inside the workspace folder, which the grant covers; the workspace folder when none is
/// given. Answers its name in the component and its host path. A folder that cannot be placed
/// inside the workspace is refused (`Kind::Outside`), never mapped to the workspace folder: a
/// stage, commit or push meant for a worktree must not land in the main checkout.
pub fn working_folder(workspace: &str, meta: Option<&str>) -> Result<(String, String), Refusal> {
    let Some(given) = meta else {
        return Ok((WORKSPACE.to_owned(), workspace.to_owned()));
    };
    match relative_to(given, workspace) {
        Some(rest) if rest.is_empty() => Ok((WORKSPACE.to_owned(), workspace.to_owned())),
        Some(rest) => Ok((format!("{WORKSPACE}/{rest}"), normalize(given))),
        None => Err(refuse(
            Kind::Outside,
            format!(
                "the conversation's working folder {} cannot be placed inside the workspace folder {workspace}: Git refuses rather than act on the main checkout",
                crate::paths::clip(given)
            ),
        )),
    }
}

/// The working folder of the repository whose common git directory is `common`: its parent when
/// it is a `.git` folder; None for any other (a bare repository, a `--separate-git-dir` one), which
/// has no folder the workspace could be pointed at.
pub fn repository_folder(common: &str) -> Option<&str> {
    common.strip_suffix("/.git")
}

/// The refusal of a folder whose repository keeps its data in `dir`, outside the workspace and in
/// no working folder; `linked`: the folder is one of its linked worktrees.
fn elsewhere(top: &str, dir: &str, linked: bool) -> Refusal {
    let what = if linked { format!("{top} is a linked worktree of a repository that") } else { format!("the repository of {top}") };
    refuse(
        Kind::GitDirElsewhere,
        format!(
            "{what} keeps its data in {dir}, outside this workspace's folder and with no working folder of its own, so Git cannot reach it from this workspace"
        ),
    )
}

fn refuse(kind: Kind, message: String) -> Refusal {
    Refusal { kind, message }
}

/// Opens the repository at the working folder, or says why Git cannot read it: not a
/// repository, its top or its `.git` outside the workspace folder, a bare repository.
pub fn open_repo(git: &mut Git, workspace: &str, top: &str) -> Result<Repo, Refusal> {
    let args = ["rev-parse", "--is-bare-repository", "--is-inside-work-tree", "--show-prefix", "--path-format=absolute", "--git-dir", "--git-common-dir"];
    let output = git.run(&args, None).map_err(|m| git.refusal(m))?;
    if output.exit_code != Some(0) {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not a git repository") {
            return Err(refuse(
                Kind::NotRepository,
                format!("{top} is not a Git repository: Git's tools read a repository, and this folder has none (git init there makes one)"),
            ));
        }
        if stderr.contains("dubious ownership") {
            return Err(refuse(Kind::Failed, format!("git refuses {top}: it belongs to another user (dubious ownership). {}", failure("rev-parse", &output))));
        }
        return Err(refuse(Kind::Failed, failure("rev-parse", &output)));
    }
    let text = String::from_utf8_lossy(&output.stdout).replace('\r', "");
    let lines: Vec<&str> = text.split('\n').collect();
    let line = |n: usize| lines.get(n).copied().unwrap_or_default().trim();
    if line(0) == "true" {
        return Err(refuse(Kind::Bare, format!("{top} is a bare repository: Git reads only a repository with a working folder")));
    }
    if line(1) != "true" {
        return Err(refuse(Kind::Bare, format!("{top} is inside a git directory, not a working folder")));
    }
    if !line(2).is_empty() {
        return Err(refuse(
            Kind::Outside,
            format!(
                "the repository's top is outside this workspace's folder: {top} is its subfolder {}. Point the workspace at the repository's top",
                line(2).trim_end_matches('/')
            ),
        ));
    }
    let (git_dir, common_dir) = (line(3), line(4));
    // A submodule or a main checkout's separate git directory has the two equal: said below.
    if git_dir != common_dir && relative_to(common_dir, workspace).is_none() {
        let Some(folder) = repository_folder(common_dir) else { return Err(elsewhere(top, common_dir, true)) };
        return Err(refuse(
            Kind::LinkedWorktree,
            format!("{top} is a linked worktree of the repository in {folder}, which Git cannot reach from this workspace"),
        ));
    }
    let Some(dir_in_workspace) = relative_to(git_dir, workspace) else {
        // The workspace is the top: its git directory made with `--separate-git-dir`, neither a
        // submodule's nor another folder's `.git`.
        if git_dir == common_dir && !git_dir.contains("/.git/modules/") && repository_folder(git_dir).is_none() {
            return Err(elsewhere(top, git_dir, false));
        }
        return Err(refuse(
            Kind::Outside,
            format!("the repository's git directory {git_dir} is outside this workspace's folder, so outside what Git was granted"),
        ));
    };
    if relative_to(common_dir, workspace).is_none() {
        return Err(refuse(
            Kind::Outside,
            format!("the repository's git directory {common_dir} is outside this workspace's folder, so outside what Git was granted"),
        ));
    }
    let verified = git.run(&["rev-parse", "-q", "--verify", "HEAD^{commit}"], None).map_err(|m| git.refusal(m))?;
    let unborn = verified.exit_code != Some(0);
    let head = (!unborn).then(|| String::from_utf8_lossy(&verified.stdout).trim().to_owned()).filter(|id| !id.is_empty());
    let git_dir = if dir_in_workspace.is_empty() { WORKSPACE.to_owned() } else { format!("{WORKSPACE}/{dir_in_workspace}") };
    Ok(Repo { top: top.to_owned(), git_dir, unborn, head })
}
