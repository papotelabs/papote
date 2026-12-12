//! Running git, and opening the workspace's repository (wiki: Security plugin › Permissions), as
//! the Git plugin does: `-c safe.directory=<the workspace's host path>` (never a wildcard), the
//! options of `hardening.rs` (no hook, no transport but https and local folders, no textconv or
//! external diff, and the repository's config checked once per call for keys that name a
//! program), unquoted paths, no colour, no pager; `GIT_TERMINAL_PROMPT=0`, `GIT_OPTIONAL_LOCKS=0`,
//! `LC_ALL=C`.

use crate::hardening;
use crate::host::{Host, Run, RunOutput};

/// The folder the component names the workspace by.
pub const WORKSPACE: &str = "/workspace";

/// Each git command is stopped after this; a tool call has 120 s in all.
pub const TIMEOUT_MS: u32 = 30_000;

pub struct Git<'a> {
    host: &'a mut dyn Host,
    /// The workspace's host path, `/`-separated, for `safe.directory`.
    safe: Option<String>,
    /// The repository's config, read for keys that name a program (`hardening.rs`): None until
    /// the first command that could run one, then kept for the call's later commands. A `Git`
    /// lives for one call, so the tab's next refresh reads it again.
    config: Option<Result<(), String>>,
}

impl<'a> Git<'a> {
    pub fn new(host: &'a mut dyn Host, safe: Option<String>) -> Self {
        Self { host, safe, config: None }
    }

    pub fn host(&self) -> &dyn Host {
        &*self.host
    }

    /// The host, to start a scanner's step.
    pub fn host_mut(&mut self) -> &mut dyn Host {
        &mut *self.host
    }

    fn full_args(&self, args: &[&str]) -> Vec<String> {
        let mut full = Vec::with_capacity(args.len() + 30);
        if let Some(folder) = &self.safe {
            full.push("-c".to_owned());
            full.push(format!("safe.directory={folder}"));
        }
        for option in hardening::OPTIONS.iter().chain(&["core.quotePath=false", "color.ui=never"]) {
            full.push("-c".to_owned());
            full.push((*option).to_owned());
        }
        full.push("--no-pager".to_owned());
        match hardening::command(args) {
            Some((at, command)) => {
                full.extend(args[..=at].iter().map(|a| (*a).to_owned()));
                full.extend(hardening::command_options(command).iter().map(|a| (*a).to_owned()));
                full.extend(args[at + 1..].iter().map(|a| (*a).to_owned()));
            }
            None => full.extend(args.iter().map(|a| (*a).to_owned())),
        }
        full
    }

    /// Reads the repository's config once per call and refuses the call when it sets a key that
    /// names a program, or one [`refusal_for_scanners`] refuses; the later commands of the call
    /// take the same answer. Called before a scanner starts too: Gitleaks, TruffleHog and Semgrep
    /// run git on the repository, without the plugin's `-c` options.
    pub fn check_config(&mut self) -> Result<(), String> {
        if self.config.is_none() {
            let verdict = self.run_unchecked(WORKSPACE, &hardening::CONFIG_LIST, None).and_then(|output| {
                if output.exit_code != Some(0) {
                    return Err(failure("config", &output));
                }
                refusal_for_scanners(&output.stdout).map_or(Ok(()), Err)
            });
            self.config = Some(verdict);
        }
        self.config.clone().unwrap_or(Ok(()))
    }

    /// Runs `git <args>` in `cwd`, whatever it exits with; Err when it did not start or ran out of time.
    pub fn run_in(&mut self, cwd: &str, args: &[&str]) -> Result<RunOutput, String> {
        self.run_with(cwd, args, None)
    }

    /// `git <args>` in the workspace with `stdin`, whatever it exits with.
    pub fn run_stdin(&mut self, args: &[&str], stdin: &[u8]) -> Result<RunOutput, String> {
        self.run_with(WORKSPACE, args, Some(stdin))
    }

    /// Refused, without running, when the repository's config names a program and the command
    /// could run it.
    fn run_with(&mut self, cwd: &str, args: &[&str], stdin: Option<&[u8]>) -> Result<RunOutput, String> {
        if hardening::command(args).is_some_and(|(_, command)| hardening::needs_check(command)) {
            self.check_config()?;
        }
        self.run_unchecked(cwd, args, stdin)
    }

    fn run_unchecked(&mut self, cwd: &str, args: &[&str], stdin: Option<&[u8]>) -> Result<RunOutput, String> {
        let full = self.full_args(args);
        let env: Vec<(String, String)> =
            [("GIT_TERMINAL_PROMPT", "0"), ("GIT_OPTIONAL_LOCKS", "0"), ("LC_ALL", "C")].iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        let command = args.first().copied().unwrap_or("git");
        let run = Run { args: &full, cwd, env: &env, stdin, timeout_ms: TIMEOUT_MS };
        let output = self.host.git(&run).map_err(|error| error.sentence("git", "Security", cwd))?;
        if output.timed_out {
            return Err(format!("git {command} took longer than {} s and was stopped", TIMEOUT_MS / 1000));
        }
        Ok(output)
    }

    /// `git <args>` in the workspace.
    pub fn run(&mut self, args: &[&str]) -> Result<RunOutput, String> {
        self.run_in(WORKSPACE, args)
    }

    /// Its output when it exits 0, else git's message.
    pub fn ok(&mut self, args: &[&str]) -> Result<String, String> {
        let output = self.run(args)?;
        if output.exit_code == Some(0) { Ok(text(&output)) } else { Err(failure(args.first().copied().unwrap_or("git"), &output)) }
    }

    /// Its output when it exits 0 or 1: `grep` and `config --get*` exit 1 when they find nothing.
    pub fn found(&mut self, args: &[&str]) -> Result<String, String> {
        let output = self.run(args)?;
        match output.exit_code {
            Some(0) => Ok(text(&output)),
            Some(1) => Ok(String::new()),
            _ => Err(failure(args.first().copied().unwrap_or("git"), &output)),
        }
    }
}

fn text(output: &RunOutput) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The entries of a [`hardening::CONFIG_LIST`] listing: `(scope, key, value)`.
fn config_entries(listing: &[u8]) -> Vec<(String, String, String)> {
    let text = String::from_utf8_lossy(listing);
    let mut fields = text.split('\0');
    let mut entries = Vec::new();
    while let (Some(scope), Some(entry)) = (fields.next(), fields.next()) {
        let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
        entries.push((scope.to_owned(), key.to_owned(), value.to_owned()));
    }
    entries
}

/// Whether `value` is one of git's booleans (an empty value is true).
fn is_git_boolean(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(), "" | "true" | "false" | "yes" | "no" | "on" | "off" | "1" | "0")
}

/// Why Security refuses a repository whose config `listing` it read, None when it does not:
/// - a key [`hardening::refused_key`] refuses, as the Git plugin does, connection keys included
///   (scanners run git with the repository's config and none of the plugin's `-c` options); but a
///   plain `credential.helper`: the built-in checks report `store`, the plugin's own runs clear it,
///   and no scanner authenticates;
/// - `core.fsmonitor` naming a program: reading the index (Semgrep's `git ls-files`) runs it;
///   `core.hooksPath` is not refused, since no command a scanner runs calls a hook and Husky sets it.
pub fn refusal_for_scanners(listing: &[u8]) -> Option<String> {
    let entries = config_entries(listing);
    let kept: Vec<u8> = entries
        .iter()
        .filter(|(_, key, _)| !key.eq_ignore_ascii_case("credential.helper"))
        .flat_map(|(scope, key, value)| format!("{scope}\0{key}\n{value}\0").into_bytes())
        .collect();
    if let Some((scope, key)) = hardening::refused_key(&kept, false) {
        return Some(hardening::refusal("Security", &scope, &key));
    }
    let own = |scope: &str| matches!(scope, "local" | "worktree");
    if let Some((scope, key)) = hardening::refused_key(&kept, true) {
        return Some(format!(
            "Security does not scan this repository: its config sets {key}, which can send the connections a scanner's git makes elsewhere, or weaken their TLS checks. If you did not put it there, remove it (git config --{scope} --unset-all {key}) and try again"
        ));
    }
    let (scope, key, _) = entries.iter().find(|(scope, key, value)| own(scope) && key.eq_ignore_ascii_case("core.fsmonitor") && !is_git_boolean(value))?;
    Some(format!(
        "Security does not scan this repository: its config sets {key} to a program, which git runs as you, outside Papote's sandbox, when a scanner lists the files. If you did not put it there, remove it (git config --{scope} --unset-all {key}) and try again"
    ))
}

/// git's own message for a run that failed: its standard error, credentials taken out, cut.
pub fn failure(command: &str, output: &RunOutput) -> String {
    let stderr = crate::paths::redact(String::from_utf8_lossy(&output.stderr).trim());
    let mut text: String = stderr.chars().take(2000).collect();
    if text.is_empty() {
        text = match output.exit_code {
            Some(code) => format!("exit code {code}"),
            None => "it was stopped".to_owned(),
        };
    }
    format!("git {command} failed: {text}")
}

/// The workspace folder's host path: the runner puts it in place of `${workspace}` in an argument,
/// and `git rev-parse --sq-quote` prints it back. Run in `/data`, outside any repository.
pub fn workspace_host_path(host: &mut dyn Host) -> Result<String, String> {
    let mut git = Git::new(host, None);
    let output = git.run_in("/data", &["rev-parse", "--sq-quote", "${workspace}"])?;
    if output.exit_code != Some(0) {
        return Err(failure("rev-parse", &output));
    }
    let printed = text(&output);
    crate::paths::parse_sq_quote(&printed)
        .map(|path| crate::paths::normalize(&path))
        .ok_or_else(|| format!("git did not print the workspace folder back: {}", printed.trim()))
}

/// The repository, once checked: the workspace is its top, and its git directory is inside the
/// workspace (what the grant covers).
#[derive(Debug, Clone)]
pub struct Repo {
    /// No commit yet.
    pub unborn: bool,
    /// The common git directory, relative to the workspace, `/`-separated (`.git`).
    pub common_dir: String,
}

/// Opens the repository at the workspace folder, or says why Security cannot read it.
pub fn open_repo(git: &mut Git, workspace: &str) -> Result<Repo, String> {
    let args = ["rev-parse", "--is-bare-repository", "--is-inside-work-tree", "--show-prefix", "--path-format=absolute", "--git-common-dir"];
    let output = git.run(&args)?;
    if output.exit_code != Some(0) {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if stderr.contains("not a git repository") {
            return Err(format!("{workspace} is not a Git repository: Security reads a repository, and this folder has none"));
        }
        if stderr.contains("dubious ownership") {
            return Err(format!("git refuses {workspace}: it belongs to another user (dubious ownership). {}", failure("rev-parse", &output)));
        }
        return Err(failure("rev-parse", &output));
    }
    let printed = text(&output).replace('\r', "");
    let lines: Vec<&str> = printed.split('\n').collect();
    let line = |n: usize| lines.get(n).copied().unwrap_or_default().trim();
    if line(0) == "true" || line(1) != "true" {
        return Err(format!("{workspace} is not a working folder of a repository (a bare repository, or inside a git directory)"));
    }
    if !line(2).is_empty() {
        return Err(format!(
            "the repository's top is outside this workspace's folder: {workspace} is its subfolder {}. Point the workspace at the repository's top",
            line(2).trim_end_matches('/')
        ));
    }
    let Some(common_dir) = crate::paths::relative_to(line(3), workspace).filter(|dir| !dir.is_empty()) else {
        return Err(format!("the repository's git directory {} is outside this workspace's folder, so outside what Security was granted", line(3)));
    };
    let unborn = git.run(&["rev-parse", "-q", "--verify", "HEAD^{commit}"])?.exit_code != Some(0);
    Ok(Repo { unborn, common_dir })
}
