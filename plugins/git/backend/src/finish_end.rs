//! What the end actions do once the checks passed (`finish.rs`): discard and push, and the
//! steps every action shares: the "commit first" of the uncommitted files, the removal of the
//! folder and the branch, and the record's tombstone. The merge itself is `merge.rs`; the pull
//! request, which pushes as push does, `finish_pr.rs`.

use serde_json::{Value, json};

use crate::edit::{self, CommitArgs, Targets};
use crate::finish::{Facts, Inputs, commit_of, hidden_edits, ignored, in_folder, lost_commits};
use crate::git::{Git, WORKSPACE, open_repo, short};
use crate::limits::Limits;
use crate::network;
use crate::paths::clip;
use crate::sweep::Stuck;
use crate::switch::{not_run, refusal};
use crate::worktree;

/// Commits every uncommitted file of the worktree as the person, with `message`: its full hash.
/// A refusal keeps git's `no-identity`, `empty-message` and `invalid-message`; any other is
/// `commit-failed`.
pub fn commit_first(git: &mut Git, limits: &Limits, facts: &Facts, message: &str) -> Result<Option<String>, Value> {
    let Some(folder) = facts.folder.as_ref().filter(|f| !f.dirty.is_empty()) else { return Ok(None) };
    in_folder(git, &folder.cwd, &folder.host, &facts.workspace, |git| {
        let repo = open_repo(git, &facts.workspace, &folder.host).map_err(|r| refusal(r.kind.name(), r.message))?;
        let answer = match edit::stage(git, &Targets { paths: Vec::new(), all: true }) {
            Ok(_) => edit::commit(git, &repo, limits, &CommitArgs { message, amend: false, conversation: None }).unwrap_or_else(|refusal| refusal),
            Err(refusal) => refusal,
        };
        // A file git status lists whose content git add finds unchanged (only its line endings
        // or stat differ): nothing to commit, and nothing lost, as long as the branch is still at
        // the tip the end request recorded: another git process may have committed the files.
        if answer["reason"] == "nothing-staged" {
            if commit_of(git, "HEAD")? != facts.tip {
                return Err(refusal(
                    "tip-changed",
                    "the branch moved while the end was prepared (the uncommitted files were committed elsewhere), so nothing was done: press the action again",
                ));
            }
            return Ok(None);
        }
        if answer["ok"] != json!(true) {
            let reason = answer["reason"].as_str().unwrap_or("failed");
            let said = answer["message"].as_str().unwrap_or_default();
            return Err(match reason {
                "no-identity" | "empty-message" | "invalid-message" => answer,
                _ => refusal("commit-failed", format!("the uncommitted files could not be committed, so nothing else was done: {said}")),
            });
        }
        commit_of(git, "HEAD").map(|hash| hash.or_else(|| answer["commit"].as_str().map(str::to_owned)))
    })
}

/// Adds to a refusal that the uncommitted files were committed first, as `commit`.
pub fn after_commit(mut answer: Value, facts: &Facts, commit: Option<&str>) -> Value {
    if let Some(commit) = commit {
        let said = answer["message"].as_str().unwrap_or_default().trim_end().trim_end_matches('.').to_owned();
        answer["message"] = json!(format!("{said}. The uncommitted files were committed first, on {} as {}: nothing is lost.", facts.branch, short(commit)));
        answer["committed"] = json!(commit);
    }
    answer
}

/// Removes the worktree's folder (`--force` for discard, which throws its files away), then git's
/// entries of folders already gone. The links git would walk into go first ([`unlink_first`]).
///
/// `git worktree remove` unregisters the worktree even when it cannot delete every file (on
/// Windows, a `node_modules` of pnpm's junctions stops it with "Directory not empty"), and leaves
/// the folder. So what git gave up on, what it left behind, and a folder git no longer lists (a
/// retry: `stray`) are deleted here, without following a link ([`crate::sweep`]), only
/// `.papote/work/<slug>`. A worktree git still lists after a failure was refused before anything
/// was deleted (files a removal without `--force` would lose): git's refusal is answered. Refused
/// `remove-failed`, naming the file a program holds open when that is what stops it.
pub fn remove_folder(git: &mut Git, facts: &Facts, force: bool) -> Result<(), Value> {
    let folder = worktree::folder(&facts.slug);
    let work = crate::activity::begin("worktree-remove", format!("Removing the worktree {}", facts.slug));
    let mut git_said = None;
    if facts.folder.is_some() {
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        args.extend(["--end-of-options", folder.as_str()]);
        unlink_first(git, facts, force)?;
        let output = git.run(&args, None).map_err(|m| not_run(git, m))?;
        if output.exit_code != Some(0) {
            let said = crate::git::failure("worktree remove", &output);
            let listed = worktree::list(git).map_err(crate::finish::failed)?;
            if worktree::listed(&listed, &facts.workspace, &facts.slug).is_some_and(|l| !l.prunable) {
                return Err(refusal("remove-failed", format!("the folder {folder} could not be removed: {said}")));
            }
            git_said = Some(said);
        }
    }
    let inside = format!("{WORKSPACE}/{folder}");
    if (facts.folder.is_some() || facts.stray) && worktree::is_slug(&facts.slug) && git.host().exists(&inside) {
        git.host().remove_tree(&inside).map_err(|stuck| refusal("remove-failed", stuck_message(&folder, &stuck, git_said.as_deref())))?;
    }
    if let Err(message) = git.ok(&["worktree", "prune"]) {
        eprintln!("git: worktree prune after ending {}: {message}", facts.slug);
    }
    work.done();
    Ok(())
}

/// How many paths one `git check-ignore --stdin` is given.
const CHECK_BATCH: usize = 500;

/// Removes, before git deletes the worktree's folder, the links git would walk into: git for
/// Windows walks a junction as a folder and deletes what it points to, outside the worktree too
/// (seen with git 2.45). With `force` (discard) every link goes; otherwise only the ignored ones
/// (pnpm's `node_modules`), since git refuses a removal that would lose an untracked file before
/// deleting anything, and a tracked link is git's own, a real symbolic link it unlinks.
fn unlink_first(git: &mut Git, facts: &Facts, force: bool) -> Result<(), Value> {
    let Some(folder) = &facts.folder else { return Ok(()) };
    let name = worktree::folder(&facts.slug);
    let failed = |stuck: &Stuck| refusal("remove-failed", stuck_message(&name, stuck, None));
    let links = git.host().links(&folder.cwd).map_err(|stuck| failed(&stuck))?;
    if links.is_empty() {
        return Ok(());
    }
    let total = links.len();
    let doomed = if force { links } else { in_folder(git, &folder.cwd, &folder.host, &facts.workspace, |git| ignored_of(git, &links))? };
    eprintln!("git: ending {}: {} of its {total} links removed before git deletes the folder", facts.slug, doomed.len());
    git.host().remove_links(&folder.cwd, &doomed).map_err(|stuck| failed(&stuck))
}

/// The paths of `paths` git ignores, asked in batches of [`CHECK_BATCH`]; a tracked path is never
/// one.
fn ignored_of(git: &mut Git, paths: &[String]) -> Result<Vec<String>, Value> {
    let mut out = Vec::new();
    for batch in paths.chunks(CHECK_BATCH) {
        let mut stdin = Vec::new();
        for path in batch {
            stdin.extend_from_slice(path.as_bytes());
            stdin.push(0);
        }
        let output = git.run(&["check-ignore", "-z", "--stdin"], Some(&stdin)).map_err(|m| not_run(git, m))?;
        match output.exit_code {
            Some(0) => out.extend(String::from_utf8_lossy(&output.stdout).split('\0').filter(|p| !p.is_empty()).map(str::to_owned)),
            Some(1) => {}
            _ => return Err(refusal("remove-failed", crate::git::failure("check-ignore", &output))),
        }
    }
    Ok(out)
}

/// Why the folder is still there: the file a program holds, or the entry that could not be
/// deleted and why, then what git said when its own removal failed.
fn stuck_message(folder: &str, stuck: &Stuck, git_said: Option<&str>) -> String {
    let at = |name: &str| if name.is_empty() { folder.to_owned() } else { format!("{folder}/{name}") };
    let mut message = match stuck {
        Stuck::Held(name) => format!(
            "the folder {folder} could not be removed: a program holds {} open (a terminal, a dev server): close it and press the action again",
            at(name)
        ),
        Stuck::Denied(name) => format!(
            "the folder {folder} could not be removed: deleting {} was refused, so a program may hold it open (a terminal, a dev server) or it is read-only: close it and press the action again",
            at(name)
        ),
        Stuck::Failed(name, why) => format!("the folder {folder} could not be removed: {} could not be deleted ({why})", at(name)),
    };
    if let Some(said) = git_said {
        message.push_str(&format!(". {said}"));
    }
    clip(&message)
}

/// Deletes the branch; a warning when it cannot (the folder is gone all the same).
pub fn delete_branch(git: &mut Git, facts: &Facts, warnings: &mut Vec<String>) {
    if facts.tip.is_none() {
        return;
    }
    match git.ok(&["branch", "-D", "--end-of-options", &facts.branch]) {
        Ok(_) => crate::events::branch(git, "branch.deleted", &facts.branch, None),
        Err(message) => warnings.push(clip(&format!("the branch {} could not be deleted: {message}", facts.branch))),
    }
}

/// What [`update_record`] writes on the worktree's entry.
pub enum Mark {
    /// The merge is in and only the removal is left: `merged`.
    Merged,
    /// The worktree was removed, ended as said (`merged`, `pushed`, `discarded`): a tombstone,
    /// which keeps the slug from being handed out again.
    Removed(&'static str),
}

/// Marks the worktree's entry in the record; a warning when the record cannot be written. A
/// record that cannot be read now is left as it is (written over, it would lose every other
/// conversation's entry and the slugs they hold), with a warning.
pub fn update_record(git: &mut Git, facts: &Facts, mark: Mark, warnings: &mut Vec<String>) {
    // The folder is gone whatever the record says now.
    if let Mark::Removed(how) = &mark {
        crate::events::worktree(git, "worktree.removed", &facts.slug, &facts.branch, Some(how), facts.entry["conversation"].as_str());
    }
    let Ok(mut record) = worktree::read_checked(git) else {
        warnings.push(format!(
            "Git's record of its worktrees ({}) could not be read, so it was left as it was: it still names {} as there",
            worktree::RECORD,
            facts.slug
        ));
        return;
    };
    let entry = record.entry(facts.slug.clone()).or_insert_with(|| facts.entry.clone());
    match mark {
        Mark::Merged => entry["merged"] = json!(true),
        Mark::Removed(how) => worktree::bury(entry, how),
    }
    if let Err(why) = worktree::write_record(git, &record) {
        warnings.push(clip(&format!("the worktrees' record could not be written: {why}")));
    }
}

/// A success: the folder is gone.
pub fn done(message: String, warnings: Vec<String>) -> Value {
    json!({ "ok": true, "removed": true, "message": message, "warnings": warnings })
}

/// Whether discarding loses anything: a commit no other ref holds, an uncommitted file, or an
/// ignored file the folder takes with it.
pub fn discard_loses(git: &mut Git, facts: &Facts) -> Result<bool, Value> {
    Ok(facts.stray || lost_commits(git, facts)?.1 > 0 || !facts.dirty().is_empty() || ignored(git, facts)?.1 > 0 || hidden_edits(git, facts)?)
}

/// The option of **End and clean up**: discard only while nothing would be lost.
pub const ONLY_IF_NOTHING_LOST: &str = "onlyIfNothingLost";

/// Discard, run at once with no dialog (the manifest marks it `immediate`). One option is read:
/// with `onlyIfNothingLost: true` (the shell's **End and clean up**), a folder that holds work
/// [`discard_loses`] counts, at the moment of the act, is refused (`would-lose`) and nothing is
/// removed; any other option (an older shell's `understand`, `state`) changes nothing. The checks
/// of `finish.rs` (the record names the conversation, `branch-changed`, `config`, `gone`) ran before.
pub fn discard(git: &mut Git, facts: &Facts, only_if_nothing_lost: bool) -> Result<Value, Value> {
    if only_if_nothing_lost && discard_loses(git, facts)? {
        return Err(refusal(
            "would-lose",
            "This worktree now holds unsaved work (a commit kept on no other branch, or an uncommitted or ignored file): End and discard deletes it. Nothing was removed.",
        ));
    }
    // Counted before the folder and the branch go, for the toast.
    let lost = match facts.tip {
        Some(_) => lost_commits(git, facts)?.1,
        None => 0,
    };
    let dirty = facts.dirty().len();
    remove_folder(git, facts, true)?;
    let mut warnings = Vec::new();
    delete_branch(git, facts, &mut warnings);
    // A branch git would not delete is still there, said in the warnings: the message names only
    // the worktree, and no restore is needed.
    let branch_gone = warnings.is_empty();
    update_record(git, facts, Mark::Removed("discarded"), &mut warnings);
    Ok(done(discarded(facts, dirty, lost, branch_gone), warnings))
}

/// The toast of a discard: what was removed, the uncommitted files that went with it, and, when
/// the branch was deleted and its commits are on no other branch, the command that restores it.
pub fn discarded(facts: &Facts, dirty: usize, lost: usize, branch_gone: bool) -> String {
    let Some(tip) = &facts.tip else {
        return format!("Removed what was left of the worktree {}.", facts.slug);
    };
    let mut message = match branch_gone {
        true => format!("Removed the worktree {} and its branch {}.", facts.slug, facts.branch),
        false => format!("Removed the worktree {}.", facts.slug),
    };
    if dirty > 0 {
        message.push_str(&format!(" {} went with it.", crate::finish_plan::plural(dirty, "uncommitted file")));
    }
    if branch_gone && lost > 0 {
        message.push_str(&format!(" To get its commits back: git branch {} {tip}", facts.branch));
    }
    message
}

/// The remote the end pushes to, and the uncommitted files committed first: refused before
/// anything is done when there is no remote or the commit message is empty.
pub fn commit_for_push(git: &mut Git, limits: &Limits, facts: &Facts, inputs: &Inputs) -> Result<(String, Option<String>), Value> {
    let Some(remote) = inputs.remote.clone() else {
        return Err(refusal("no-remote", "this repository has no remote to push to: add one (git remote add origin <https URL>) first"));
    };
    if !facts.dirty().is_empty() && inputs.commit_message.trim().is_empty() {
        return Err(refusal("empty-message", "the commit message of the uncommitted files is empty: say what the change does"));
    }
    let committed = commit_first(git, limits, facts, &inputs.commit_message)?;
    Ok((remote, committed))
}

/// Pushes the worktree's branch to `remote` as `name`, never forced, and sets it as the branch's
/// upstream; `committed` is the "commit first" a refusal names. Waits `timeout_ms` at most.
pub fn push_branch(git: &mut Git, facts: &Facts, remote: &str, name: &str, committed: Option<&str>, timeout_ms: u32) -> Result<(), Value> {
    let urls = network::urls(git, remote, true).map_err(|m| after_commit(not_run(git, m), facts, committed))?;
    let refspec = format!("refs/heads/{}:refs/heads/{name}", facts.branch);
    let command = ["-c", "push.followTags=false", "push", "--porcelain", "--no-verify", "--recurse-submodules=no", "-u", "--end-of-options", remote, &refspec];
    git.set_timeout(timeout_ms);
    let work = crate::activity::begin(&format!("push:{remote}"), format!("Pushing {} to {remote}", facts.branch));
    let output = match network::run(git, &urls, true, &command) {
        Ok(output) => output,
        Err(message) if git.refused == Some(crate::git::Kind::Timeout) => {
            return Err(after_commit(edit::push_timed_out(&message, remote, &facts.branch), facts, committed));
        }
        Err(message) => return Err(after_commit(not_run(git, message), facts, committed)),
    };
    if output.exit_code != Some(0) {
        return Err(after_commit(network::failed("push", &output, remote), facts, committed));
    }
    work.done();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let flag = stdout.lines().find(|l| l.contains('\t')).and_then(|l| l.chars().next());
    if flag != Some('=') {
        crate::events::push(git, remote, &facts.branch, &format!("refs/heads/{name}"), flag == Some('*'), &stdout);
    }
    Ok(())
}

pub fn push(git: &mut Git, limits: &Limits, facts: &Facts, inputs: &Inputs) -> Result<Value, Value> {
    let (remote, committed) = commit_for_push(git, limits, facts, inputs)?;
    push_branch(git, facts, &remote, &inputs.name, committed.as_deref(), edit::PUSH_TOOL_MS)?;
    let pushed = format!("Pushed {} to {remote}/{}", facts.branch, inputs.name);
    remove_folder(git, facts, false).map_err(|refusal| {
        let mut refusal = refusal;
        let said = refusal["message"].as_str().unwrap_or_default().to_owned();
        refusal["message"] = json!(format!("{pushed}, but {said}"));
        refusal
    })?;
    let mut warnings = Vec::new();
    update_record(git, facts, Mark::Removed("pushed"), &mut warnings);
    let mut message = format!("{pushed} and removed the worktree; the local branch {} stays", facts.branch);
    if let Some(commit) = &committed {
        message.push_str(&format!(" (the uncommitted files were committed as {})", short(commit)));
    }
    Ok(done(message, warnings))
}
