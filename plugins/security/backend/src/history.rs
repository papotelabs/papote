//! Tokens that past commits added and the files no longer hold (wiki:
//! Security plugin › Slices, S2): deleting a secret does not take it out of the history, which is
//! pushed with the rest. `git log -G` with every token shape finds the commits whose changed lines
//! match one; their added lines are read for the tokens, and those the files still hold are left
//! out, since the built-in checks already name them.
//!
//! **In parts.** A component answers one call at a time, within the tool call's 120 s, so the
//! history is not read in one `git log`. A *pass* lists the commits
//! to read (`rev-list`, every ref and HEAD, minus the tips the last finished pass read up to), then
//! reads them [`BATCH`] at a time while [`BUDGET`] lasts; the next `scan` goes on where it stopped.
//! After each batch the state is written to `<git dir>/papote-security/history.json` (inside the
//! git directory: never in `git status`), so a restarted component goes on too.
//!
//! **No token on disk.** The state keeps each token's SHA-256 ([`value_digest`]), never the token:
//! enough to tell it from the ones the files hold now.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::git::{Git, Repo};
use crate::leaks::MAX_TOKENS;
use crate::report::{Issue, IssueKind, marked_on, token_id, value_digest};
use crate::shapes;

/// Commits read by one `git log`.
pub const BATCH: usize = 100;

/// How long one `scan` reads the history before it answers with what it has.
pub const BUDGET: Duration = Duration::from_secs(60);

/// The state file's format; another one is read as no state (the history is read again).
const VERSION: u32 = 1;

/// The state file, inside the common git directory.
pub const STATE_FILE: &str = "papote-security/history.json";

/// Files that hold no text: `-G` never matches one, yet git inflates every version to find out.
const BINARY_FILES: &[&str] = &[
    ":(exclude,glob,icase)**/*.exe",
    ":(exclude,glob,icase)**/*.dll",
    ":(exclude,glob,icase)**/*.so",
    ":(exclude,glob,icase)**/*.dylib",
    ":(exclude,glob,icase)**/*.pdb",
    ":(exclude,glob,icase)**/*.wasm",
    ":(exclude,glob,icase)**/*.zip",
    ":(exclude,glob,icase)**/*.gz",
    ":(exclude,glob,icase)**/*.7z",
    ":(exclude,glob,icase)**/*.jar",
    ":(exclude,glob,icase)**/*.png",
    ":(exclude,glob,icase)**/*.jpg",
    ":(exclude,glob,icase)**/*.jpeg",
    ":(exclude,glob,icase)**/*.gif",
    ":(exclude,glob,icase)**/*.ico",
    ":(exclude,glob,icase)**/*.pdf",
    ":(exclude,glob,icase)**/*.woff2",
];

/// Separates commits in the log; a control character no diff line starts with.
const RECORD: char = '\u{1e}';

/// What the history has been read for, kept between calls and on disk.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub version: u32,
    /// The tips (every ref and HEAD, sorted) the last finished pass read up to.
    pub tips: Vec<String>,
    /// The tips of the pass under way; empty when none is.
    pub target: Vec<String>,
    /// The commits of the pass under way still to read, newest first.
    pub pending: Vec<String>,
    /// How many commits the pass under way has in all.
    pub total: usize,
    /// The number of the pass under way, or of the last one.
    pub pass: u32,
    pub found: Vec<Found>,
    /// How many changed files of the commits read had a path git quotes (a tab, a newline, a
    /// quote), whose tokens were not read.
    #[serde(default)]
    pub unreadable: usize,
}

/// A token a commit added: its digest, the pass that found it, and the finding.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub digest: String,
    pub pass: u32,
    pub issue: Issue,
}

/// What a read gives `scan`.
#[derive(Debug, Default)]
pub struct Outcome {
    pub findings: Vec<Issue>,
    pub truncated: bool,
    pub notes: Vec<String>,
}

/// The state file's path, under the real folder `root` that `/workspace` names.
pub fn state_path(root: &Path, repo: &Repo) -> PathBuf {
    repo.common_dir.split('/').chain(STATE_FILE.split('/')).fold(root.to_path_buf(), |path, part| path.join(part))
}

/// The state on disk; none when there is no file, or one that cannot be read or is of another
/// format (the history is then read again: nothing is lost but time).
pub fn load(path: &Path) -> State {
    std::fs::read_to_string(path).ok().and_then(|text| serde_json::from_str::<State>(&text).ok()).filter(|state| state.version == VERSION).unwrap_or_default()
}

/// Writes the state through a file beside it renamed over it.
fn save(path: &Path, state: &State) -> Result<(), String> {
    crate::store::write_json(path, state).map_err(|error| format!("the history's progress could not be saved in {}: {error}", path.display()))
}

/// Reads on in the history, `batch` commits per `git log`, until it is read to its end or
/// `deadline` passes, saving the state at `path` after each batch, and answers the tokens found
/// whose digest is not in `current`.
pub fn read(git: &mut Git, repo: &Repo, path: &Path, state: &mut State, current: &HashSet<String>, deadline: Instant, batch: usize) -> Result<Outcome, String> {
    if repo.unborn {
        return Ok(Outcome::default());
    }
    state.version = VERSION;
    let tips = tips(git)?;
    let mut unsaved = begin_pass(git, path, state, tips)?;
    crate::activity::history(progress(state));
    let mut stopped: Option<String> = None;
    while !state.pending.is_empty() {
        if Instant::now() >= deadline {
            break;
        }
        let take = state.pending.len().min(batch.max(1));
        let commits: Vec<String> = state.pending[..take].to_vec();
        match read_batch(git, &commits) {
            Ok(added) => {
                state.unreadable += added.unreadable;
                merge(state, added.found);
            }
            Err(error) => {
                stopped = Some(error);
                break;
            }
        }
        state.pending.drain(..take);
        if state.pending.is_empty() {
            state.tips = std::mem::take(&mut state.target);
        }
        if let Err(note) = save(path, state) {
            unsaved = Some(note);
        }
        crate::activity::history(progress(state));
    }

    let mut outcome = answer(state, current, stopped);
    if let Some(note) = unsaved {
        outcome.notes.push(format!("{note}. The progress is kept until the plugin stops."));
    }
    Ok(outcome)
}

/// What the history has been read for so far, from `state` alone (no git): the tokens whose digest
/// is not in `current`, and a note while a pass is under way (`stopped`: why the read stopped).
pub fn answer(state: &State, current: &HashSet<String>, stopped: Option<String>) -> Outcome {
    let mut outcome = Outcome::default();
    let mut findings: Vec<Issue> = state.found.iter().filter(|found| !current.contains(&found.digest)).map(|found| found.issue.clone()).collect();
    outcome.truncated = findings.len() > MAX_TOKENS;
    findings.truncate(MAX_TOKENS);
    outcome.findings = findings;
    if !state.pending.is_empty() {
        outcome.notes.push(progress_note(state, stopped));
    }
    if state.unreadable > 0 {
        outcome.notes.push(format!(
            "{} changed files in the history have a path git quotes (a tab, a newline or a quote in the name): their tokens were not read.",
            state.unreadable
        ));
    }
    outcome
}

/// How far the pass under way is: commits read, and in all; None when none is under way.
pub fn progress(state: &State) -> Option<(usize, usize)> {
    (!state.pending.is_empty()).then(|| (state.total - state.pending.len(), state.total))
}

/// Decides whether the refs call for a new pass, and starts it; the note when its state could not
/// be saved.
fn begin_pass(git: &mut Git, path: &Path, state: &mut State, tips: Vec<String>) -> Result<Option<String>, String> {
    if state.tips == tips && !state.pending.is_empty() {
        // The refs went back to where the last finished pass read: the pass under way is moot.
        state.pending.clear();
        state.target.clear();
    } else if state.tips != tips && state.target != tips {
        start_pass(git, state, tips)?;
        return Ok(save(path, state).err());
    }
    Ok(None)
}

/// What to tell of a pass that is not finished: where it stopped, and why.
fn progress_note(state: &State, stopped: Option<String>) -> String {
    let read = state.total - state.pending.len();
    match stopped {
        Some(error) => {
            format!("The history was read in part ({read} of {} commits) and the read stopped: {error}. Call scan again to try the rest.", state.total)
        }
        None => format!(
            "The history is being read in parts: {read} of {} commits so far. Call scan again to read on; the history findings are those of the commits read so far.",
            state.total
        ),
    }
}

/// Lists the commits up to `tips` that the last finished pass did not read: all of them when
/// there was none, or when a commit it read is gone (a rebase, then a gc).
fn start_pass(git: &mut Git, state: &mut State, tips: Vec<String>) -> Result<(), String> {
    let commits = if state.tips.is_empty() {
        None
    } else {
        let stdin = format!("--not\n{}\n", state.tips.join("\n"));
        let output = git.run_stdin(&["rev-list", "--all", "HEAD", "--stdin"], stdin.as_bytes())?;
        (output.exit_code == Some(0)).then(|| String::from_utf8_lossy(&output.stdout).into_owned())
    };
    let commits = match commits {
        Some(listed) => listed,
        None => {
            // From the start: what was found is found again.
            state.tips.clear();
            state.found.clear();
            git.ok(&["rev-list", "--all", "HEAD"])?
        }
    };
    state.pending = commits.lines().map(str::trim).filter(|commit| !commit.is_empty()).map(str::to_owned).collect();
    state.total = state.pending.len();
    state.target = tips;
    state.pass += 1;
    Ok(())
}

/// The commits every ref and HEAD point at, sorted: the history changes only when one moves.
fn tips(git: &mut Git) -> Result<Vec<String>, String> {
    let refs = git.ok(&["for-each-ref", "--format=%(objectname)"])?;
    let head = git.ok(&["rev-parse", "HEAD"])?;
    let mut tips: Vec<String> =
        refs.lines().chain(head.lines()).map(str::trim).filter(|tip| !tip.is_empty()).map(str::to_owned).collect::<HashSet<_>>().into_iter().collect();
    tips.sort();
    Ok(tips)
}

/// The tokens the commits of `batch` add, each with its digest; from one `git log` that reads
/// only those commits (`--no-walk`), named on its standard input.
fn read_batch(git: &mut Git, batch: &[String]) -> Result<Added, String> {
    let any = shapes::patterns().map(|pattern| format!("({pattern})")).collect::<Vec<_>>().join("|");
    let pattern = format!("-G{any}");
    let mut arguments = vec![
        "log",
        "-p",
        "-U0",
        "--no-color",
        "--no-ext-diff",
        "--no-renames",
        "--no-walk=unsorted",
        "--format=%x1e%h",
        pattern.as_str(),
        "--stdin",
        "--",
        ".",
    ];
    arguments.extend(BINARY_FILES);
    let stdin = format!("{}\n", batch.join("\n"));
    let output = git.run_stdin(&arguments, stdin.as_bytes())?;
    if output.exit_code != Some(0) {
        return Err(crate::git::failure("log", &output));
    }
    Ok(added_tokens(&String::from_utf8_lossy(&output.stdout)))
}

/// Adds a batch's tokens to the state. One found before keeps its entry; within the pass under
/// way (whose commits come newest first) a later batch names an older commit, which is the one
/// that added it.
fn merge(state: &mut State, found: Vec<(String, Issue)>) {
    for (value, issue) in found {
        match state.found.iter_mut().find(|kept| kept.issue.id == issue.id) {
            Some(kept) => {
                if kept.pass == state.pass {
                    kept.issue.commit = issue.commit;
                }
            }
            None => state.found.push(Found { digest: value_digest(&value), pass: state.pass, issue }),
        }
    }
}

/// What the added lines of a log add: each token with its value, and how many files' paths could
/// not be read.
#[derive(Debug, Default)]
pub struct Added {
    pub found: Vec<(String, Issue)>,
    pub unreadable: usize,
}

/// Reads a line of a file's header; whether the header goes on after it. Sets `path` from the
/// `+++ ` line and counts a quoted one in `unreadable`.
fn read_header_line<'a>(line: &'a str, path: &mut Option<&'a str>, unreadable: &mut usize) -> bool {
    if line.starts_with("@@") {
        return false;
    }
    if let Some(name) = line.strip_prefix("+++ ") {
        // `+++ /dev/null` for a deleted file: nothing is added to it.
        *path = name.strip_prefix("b/");
        *unreadable += usize::from(name.starts_with('"'));
    }
    true
}

/// Adds the token found on the `added` line of `path`, or moves the commit of the one already found.
fn record_token(found: &mut Vec<(String, Issue)>, commit: &str, path: &str, added: &str, token: &shapes::Found<'_>) {
    let id = token_id(path, token.value);
    // The log is newest first, so the last commit seen adding it is the oldest.
    if let Some((_, issue)) = found.iter_mut().find(|(_, issue)| issue.id == id) {
        issue.commit = Some(commit.to_owned());
        return;
    }
    let mut issue = Issue::new(id, IssueKind::History, path.to_owned(), token.what.to_owned());
    issue.commit = Some(commit.to_owned());
    issue.accepted = marked_on(added);
    found.push((token.value.to_owned(), issue));
}

/// The tokens the added lines of `git log -p -U0 --format=%x1e%h` add, each once per file and
/// value, with its value and the oldest commit of the log that added it. A file's header runs from
/// its `diff --git` line to its first `@@`: only there is `+++ ` the file's name, so an added line
/// that starts with `++ ` is read as one. A path git quotes is counted, not read.
pub fn added_tokens(log: &str) -> Added {
    let mut found: Vec<(String, Issue)> = Vec::new();
    let mut unreadable = 0;
    for record in log.split(RECORD).filter(|record| !record.is_empty()) {
        let mut lines = record.lines();
        let commit = lines.next().unwrap_or_default().trim();
        let mut path: Option<&str> = None;
        let mut header = false;
        for line in lines {
            if line.starts_with("diff --git ") {
                (header, path) = (true, None);
                continue;
            }
            if header {
                header = read_header_line(line, &mut path, &mut unreadable);
                continue;
            }
            let (Some(path), Some(added)) = (path, line.strip_prefix('+')) else {
                continue;
            };
            for token in shapes::find(added) {
                record_token(&mut found, commit, path, added, &token);
            }
        }
    }
    Added { found, unreadable }
}
