//! The one change **End and merge** makes to the main checkout (`merge.rs`): the fast-forward of
//! its current branch to the merged commit, bound to that branch and tip at the mutation.
//!
//! - A file the commit adds where the main checkout has an untracked or ignored file or folder is
//!   refused `overwrite` (git's two-tree `read-tree`, like `merge`, would delete an ignored one).
//! - A file it changes that has staged changes is refused `overwrite` too: `read-tree` keeps one
//!   staged as the commit has it, and moving the files back would then throw that away.
//! - `read-tree -m -u` moves the index and the files from the tip to the commit, refusing to
//!   overwrite the person's changes; it writes the index last, once every file is written.
//! - `update-ref refs/heads/<target> <commit> <tip>` moves that branch only while it is still at
//!   the tip: never another branch, whatever HEAD names by then.
//!
//! What could not finish is put back with its own time ([`CLEANUP_MS`]), from the state git left
//! as read again, never assumed: when even that fails the refusal is `partial`, which says what
//! state the folder is in and the commands that put it back.

use std::collections::BTreeSet;
use std::time::Duration;

use serde_json::{Value, json};

use crate::finish::{commit_of, failed};
use crate::git::{Git, Kind, WORKSPACE, deadline_in, failure, short};
use crate::switch::{MAX_FILES, not_run, refusal};
use crate::worktree;

/// The least of the call's time the fast-forward starts with.
const START_MS: u64 = 5_000;
/// The time putting things back has, of its own.
const CLEANUP_MS: u64 = 4_000;
/// The most files a refusal's message names; `files` lists up to [`MAX_FILES`].
const NAMED: usize = 10;

/// What the fast-forward changes, from `diff-tree` of the tip and the commit.
struct Changes {
    /// Every path it adds, changes or deletes.
    all: Vec<String>,
    added: Vec<String>,
    deleted: BTreeSet<String>,
}

/// Fast-forwards the main checkout's `target` from `target_tip` to `commit`.
pub fn fast_forward(git: &mut Git, target: &str, target_tip: &str, commit: &str) -> Result<(), Value> {
    on_target(git, target, target_tip)?;
    let changes = changes(git, target_tip, commit)?;
    let in_the_way = in_the_way(git, &changes)?;
    if !in_the_way.is_empty() {
        return Err(overwrite(in_the_way.into_iter().map(|path| (path, true)).collect()));
    }
    let staged = staged(git, target_tip).map_err(|m| not_run(git, m))?;
    let staged: Vec<(String, bool)> = changes.all.iter().filter(|p| staged.contains(*p)).map(|p| (p.clone(), false)).collect();
    if !staged.is_empty() {
        return Err(overwrite(staged));
    }
    refresh(git);
    // Never started short of time: a read-tree stopped halfway leaves the files half moved.
    if git.time_left().is_some_and(|left| left < Duration::from_millis(START_MS)) {
        return Err(refusal("timeout", "too little of the call's time is left to move the workspace folder's files: nothing was changed; try again"));
    }
    let output = match git.run(&["read-tree", "-m", "-u", target_tip, commit], None) {
        Ok(output) => output,
        Err(message) if git.refused == Some(Kind::Timeout) => {
            return Err(after_stopped_checkout(git, target, target_tip, commit, &changes, refusal("timeout", message)));
        }
        Err(message) => return Err(not_run(git, message)),
    };
    if output.exit_code != Some(0) {
        // A refusal of its checks wrote nothing; any other failure (a disk full, a file too
        // large) may have written files before it stopped.
        return Err(match read_tree_refused(&output) {
            Some(refused) => refused,
            None => after_stopped_checkout(git, target, target_tip, commit, &changes, refusal("failed", failure("read-tree", &output))),
        });
    }
    let full = format!("refs/heads/{target}");
    if let Err(refused) = on_target(git, target, target_tip) {
        return Err(undo(git, target, target_tip, commit, refused));
    }
    let message = format!("merge {commit}: Fast-forward (Papote)");
    let said = match git.run(&["update-ref", "-m", &message, &full, commit, target_tip], None) {
        Ok(output) if output.exit_code == Some(0) => return Ok(()),
        Ok(_) => moved(target),
        Err(message) => not_run(git, message),
    };
    // It may have written the ref before it failed or was stopped: what the branch is now decides.
    git.set_deadline(Some(deadline_in(CLEANUP_MS)));
    match commit_of(git, &full) {
        Ok(Some(now)) if now == commit => Ok(()),
        Ok(_) => Err(undo(git, target, target_tip, commit, said)),
        Err(_) => Err(partial(
            &said,
            format!(
                "Git cannot tell whether {target} moved: the workspace folder's files and index hold the merge. If git rev-parse {target} gives {commit}, the merge is done; if it gives {target_tip}, run there: git read-tree -m -u {commit} {target_tip} (your own changes stay)"
            ),
            &[],
        )),
    }
}

/// Refuses `target-moved` unless the main checkout is on `target` at `target_tip`.
pub fn on_target(git: &mut Git, target: &str, target_tip: &str) -> Result<(), Value> {
    let now = worktree::current_branch(git).map_err(failed)?;
    let tip = commit_of(git, &format!("refs/heads/{target}"))?;
    if now.as_deref() != Some(target) || tip.as_deref() != Some(target_tip) {
        return Err(moved(target));
    }
    Ok(())
}

/// The paths whose index entry differs from `tip`'s: the person's staged changes, or what a
/// `read-tree` that stopped wrote.
fn staged(git: &mut Git, tip: &str) -> Result<BTreeSet<String>, String> {
    let out = git.ok(&["diff-index", "--cached", "--name-only", "-z", tip])?;
    Ok(String::from_utf8_lossy(&out).split('\0').filter(|p| !p.is_empty()).map(str::to_owned).collect())
}

/// Refreshes the main checkout's index stat data (never its content): a file whose time changed
/// but not its bytes would else be `not uptodate` to `read-tree`. Its failure is only logged:
/// `read-tree`'s own checks still hold.
fn refresh(git: &mut Git) {
    match git.run(&["update-index", "-q", "--refresh"], None) {
        Ok(output) if output.exit_code == Some(0) => {}
        Ok(output) => eprintln!("git: refreshing the main checkout's index: {}", failure("update-index", &output)),
        Err(message) => eprintln!("git: refreshing the main checkout's index: {message}"),
    }
}

fn changes(git: &mut Git, from: &str, commit: &str) -> Result<Changes, Value> {
    let out = git.ok(&["diff-tree", "-r", "-z", "--no-renames", "--name-status", from, commit]).map_err(|m| not_run(git, m))?;
    let text = String::from_utf8_lossy(&out);
    let fields: Vec<&str> = text.split('\0').filter(|f| !f.is_empty()).collect();
    let mut changes = Changes { all: Vec::new(), added: Vec::new(), deleted: BTreeSet::new() };
    for pair in fields.chunks(2) {
        let [status, path] = pair else { continue };
        match *status {
            "A" => changes.added.push((*path).to_owned()),
            "D" => {
                changes.deleted.insert((*path).to_owned());
            }
            _ => {}
        }
        changes.all.push((*path).to_owned());
    }
    Ok(changes)
}

/// The paths where the main checkout has something git does not track in the way of a file the
/// fast-forward adds: the file's own path, or a file where it needs a folder.
fn in_the_way(git: &mut Git, changes: &Changes) -> Result<Vec<String>, Value> {
    let mut found: Vec<String> = Vec::new();
    for path in &changes.added {
        let mut parents = path.match_indices('/').map(|(i, _)| &path[..i]);
        let blocking = parents.find(|p| !changes.deleted.contains(*p) && git.host().file_size(&format!("{WORKSPACE}/{p}")).is_some());
        let there = git.host().exists(&format!("{WORKSPACE}/{path}"));
        let hit = if there && !replaced_folder_is_clean(git, path, &changes.deleted)? { Some(path.as_str()) } else { blocking };
        if let Some(hit) = hit
            && !found.iter().any(|f| f == hit)
        {
            found.push(hit.to_owned());
        }
    }
    Ok(found)
}

/// Whether `path`, which a file replaces, is a tracked folder the fast-forward deletes and which
/// holds no untracked or ignored file: read-tree then replaces it with nothing lost (a changed
/// tracked file in it, read-tree refuses itself).
fn replaced_folder_is_clean(git: &mut Git, path: &str, deleted: &BTreeSet<String>) -> Result<bool, Value> {
    let inside = format!("{path}/");
    if !deleted.iter().any(|d| d.starts_with(&inside)) {
        return Ok(false);
    }
    // No `--exclude-standard`: ignored files are listed too.
    let out = git.ok(&["ls-files", "-z", "--others", "--", path]).map_err(|m| not_run(git, m))?;
    Ok(out.is_empty())
}

/// A `read-tree -m -u` refused by its own checks, before it wrote anything: the files it would
/// overwrite (`Entry '<path>' not uptodate`, `Untracked working tree file '<path>' would be
/// overwritten`, `would lose untracked files`), or another git's index lock. None for any other
/// failure, which may have written files.
pub(crate) fn read_tree_refused(output: &crate::host::RunOutput) -> Option<Value> {
    let stderr = String::from_utf8_lossy(&output.stderr).replace('\r', "");
    let checks = ["not uptodate", "would be overwritten", "would lose untracked"];
    let mut files: Vec<(String, bool)> = Vec::new();
    for line in stderr.lines().filter(|l| l.starts_with("error:") && checks.iter().any(|c| l.contains(c))) {
        if let (Some(start), Some(end)) = (line.find('\''), line.rfind('\''))
            && start < end
        {
            let untracked = line.contains("Untracked") || line.contains("untracked");
            files.push((line[start + 1..end].to_owned(), untracked));
        }
    }
    if !files.is_empty() {
        return Some(overwrite(files));
    }
    // Only git's own lock diagnostic: a tracked file named `index.lock` that could not be written
    // is a failure partway, which may have written other files.
    let locked = stderr.lines().any(|l| l.starts_with("fatal: Unable to create '") && l.contains("index.lock': "));
    locked.then(|| {
        refusal(
            "locked",
            format!("another git is writing in the workspace folder (its index.lock is there): try again once it ends. {}", failure("read-tree", output)),
        )
    })
}

/// After a `read-tree` that stopped or failed partway: when it wrote the index (it does so last)
/// the files went through and [`undo`] moves both back; else the index and the branch are as they
/// were and only some files may hold the merge's content, which `partial` names.
fn after_stopped_checkout(git: &mut Git, target: &str, target_tip: &str, commit: &str, changes: &Changes, refused: Value) -> Value {
    git.set_deadline(Some(deadline_in(CLEANUP_MS)));
    // None of them was staged before (`fast_forward` refuses that): one staged now was written.
    if let Ok(staged) = staged(git, target_tip)
        && changes.all.iter().any(|p| staged.contains(p))
    {
        return undo(git, target, target_tip, commit, refused);
    }
    let had: Vec<&String> = changes.all.iter().filter(|p| !changes.added.contains(p)).collect();
    let added: Vec<&String> = changes.added.iter().collect();
    partial(&refused, put_back(target, target_tip, commit, &had, &added), &changes.all)
}

/// What `partial` says after a `read-tree` that stopped before it wrote the index: the commands
/// that put back the files it may have written (`had`, which the tip has) and delete those it
/// may have added (`added`, where nothing was before: `in_the_way` saw to it).
pub(crate) fn put_back(target: &str, target_tip: &str, commit: &str, had: &[&String], added: &[&String]) -> String {
    let mut steps = format!("HEAD, {target} and the index are as they were, at {}, but files the merge touches may hold its content.", short(target_tip));
    let mut then = " To put them back, run there:";
    if !had.is_empty() {
        let checkout = format!("git --literal-pathspecs checkout {target_tip}");
        steps.push_str(&format!("{then} {}", on_paths(&checkout, had, target_tip, commit, "a")));
        then = "; and";
    }
    if !added.is_empty() {
        steps.push_str(&format!("{then} {} (the files the merge adds, now untracked)", on_paths("rm -f", added, target_tip, commit, "A")));
    }
    steps
}

/// `command` run on every one of `paths`, for a POSIX shell (Git Bash): the paths named, quoted,
/// when there are at most [`NAMED`]; else fed from the `diff-tree` of `from` and `to` that lists
/// them (`filter`, its `--diff-filter`), so none is left out of the command.
fn on_paths(command: &str, paths: &[&String], from: &str, to: &str, filter: &str) -> String {
    if paths.len() <= NAMED {
        let quoted: Vec<String> = paths.iter().map(|p| format!("'{}'", p.replace('\'', r"'\''"))).collect();
        return format!("{command} -- {}", quoted.join(" "));
    }
    format!("git diff-tree -r -z --no-renames --name-only --diff-filter={filter} {from} {to} | xargs -0 -r {command} --")
}

/// Moves the main checkout's files and index back from `commit` to `target_tip` after the
/// fast-forward could not finish while the branch is still at `target_tip`: `refused` when that
/// worked (the person's own changes stay, as read-tree kept them), else `partial`. Only while
/// `HEAD` is still at `target_tip`: once a terminal switched or committed, moving the files back
/// would stage the reverse of the merge on what it is at now, so they are left as they are.
fn undo(git: &mut Git, target: &str, target_tip: &str, commit: &str, refused: Value) -> Value {
    git.set_deadline(Some(deadline_in(CLEANUP_MS)));
    let head = commit_of(git, "HEAD");
    if !matches!(&head, Ok(Some(head)) if head == target_tip) {
        let now = match &head {
            Ok(Some(head)) => format!("at {}", short(head)),
            _ => "unreadable".to_owned(),
        };
        return partial(
            &refused,
            format!(
                "the workspace folder's HEAD changed meanwhile (it is now {now}, not {}), so its files and index were left as they are: they hold the merge's changes, which are no change if HEAD is at {}. Look at git status there",
                short(target_tip),
                short(commit)
            ),
            &[],
        );
    }
    let why = match git.run(&["read-tree", "-m", "-u", commit, target_tip], None) {
        Ok(output) if output.exit_code == Some(0) => return refused,
        Ok(output) => failure("read-tree", &output),
        Err(message) => message,
    };
    eprintln!("git: moving the main checkout's files back to {target}: {why}");
    partial(
        &refused,
        format!(
            "the workspace folder's files and index could not be moved back ({why}): they may hold the merge's changes, staged, while {target} is still at {}. To put them back, run there: git read-tree -m -u {commit} {target_tip} (your own changes stay)",
            short(target_tip)
        ),
        &[],
    )
}

/// `partial`: `refused`'s message, then what state the folder is in and how to put it back.
fn partial(refused: &Value, state: String, files: &[String]) -> Value {
    let said = refused["message"].as_str().unwrap_or_default();
    let mut answer = refusal("partial", format!("{said}. But {state}"));
    if !files.is_empty() {
        answer["files"] = json!(files.iter().take(MAX_FILES).collect::<Vec<_>>());
    }
    answer
}

fn overwrite(files: Vec<(String, bool)>) -> Value {
    let names: Vec<&str> = files.iter().take(NAMED).map(|(path, _)| path.as_str()).collect();
    let mut answer = refusal(
        "overwrite",
        format!(
            "the merge would overwrite files in the workspace folder that are not committed, ignored ones included ({}): commit them, discard them or move them away there first (Git never stashes them). Nothing was changed",
            names.join(", ")
        ),
    );
    answer["files"] = json!(files.iter().take(MAX_FILES).map(|(path, untracked)| json!({ "path": path, "untracked": untracked })).collect::<Vec<_>>());
    answer
}

fn moved(target: &str) -> Value {
    refusal("target-moved", format!("the branch {target} moved while the merge was prepared: nothing was changed; try again"))
}
