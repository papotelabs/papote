//! **End and merge into the current branch** through the protocol on real temporary repositories
//! (wiki: Git plugin › End and merge): a squash taking the uncommitted files, a merge commit, a
//! rebase, and the refusals, after which the main checkout is byte for byte as it was.

use std::path::Path;

use serde_json::json;

use super::branch_tests::commit;
use super::finish_tests::{assert_buried, blockers, branches, end, end_raw, ended, lab, option, plan, refused, worktree};
use super::{plugin, sh, write};

/// The main checkout as it stands: HEAD, the status and every file's bytes outside `.git`
/// and `.papote`.
fn snapshot(ws: &Path) -> (String, String, Vec<(String, Vec<u8>)>) {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name == ".git" || name == ".papote" {
                continue;
            }
            if path.is_dir() {
                walk(&path, base, out);
            } else {
                out.push((path.strip_prefix(base).unwrap().display().to_string(), std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    walk(ws, ws, &mut files);
    files.sort();
    (sh(ws, &["rev-parse", "HEAD"]), sh(ws, &["status", "--porcelain"]), files)
}

#[test]
fn a_squash_takes_the_uncommitted_files_into_its_one_commit() {
    let lab = lab();
    let ws = lab.ws();
    let base = sh(&ws, &["rev-parse", "HEAD"]);
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");
    let plan = plan(&mut p, "merge", json!({}));
    assert!(blockers(&plan).is_empty(), "{plan}");
    assert_eq!(option(&plan, "how").unwrap()["value"], "squash");
    assert_eq!(option(&plan, "how").unwrap()["choices"].as_array().unwrap().len(), 3);
    assert!(option(&plan, "commitMessage").is_none(), "a squash has one message field");
    let draft = option(&plan, "message").unwrap()["value"].as_str().unwrap().to_owned();
    assert!(draft.starts_with("Fix\n\nCommits:\n- ") && draft.contains("Add b") && draft.contains("Uncommitted files:\n- c.txt"), "{draft}");
    let summary = plan["summary"].as_str().unwrap();
    assert!(summary.contains("`main`") && summary.contains("**1 uncommitted file** goes into the squash commit"), "{summary}");

    let message = ended(&end(&mut p, "merge", json!({ "message": "Fix it\n\nPapote-Conversation: c_1" })));
    assert!(message.contains("into main") && message.contains("squash"), "{message}");
    assert_eq!(sh(&ws, &["rev-list", "--count", &format!("{base}..HEAD")]), "1");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD^"]), base);
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s|%an"]), "Fix it|Ada");
    assert_eq!(std::fs::read_to_string(ws.join("b.txt")).unwrap(), "b\n");
    assert_eq!(std::fs::read_to_string(ws.join("c.txt")).unwrap(), "c\n");
    assert_eq!(sh(&ws, &["status", "--porcelain"]), "");
    assert!(!folder.exists());
    assert_eq!(branches(&ws), "");
    assert_buried(&lab, "fix", "merged");
}

#[test]
fn a_file_listed_but_unchanged_to_git_add_does_not_stop_the_end() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, ".gitattributes", "* text=auto eol=lf\n", "Normalise endings");
    commit(&folder, "x.txt", "x\n", "Add x");
    // Rewritten with CRLF endings: listed, yet git add stages nothing.
    write(&folder, "x.txt", "x\r\n");
    ended(&end(&mut p, "merge", json!({ "message": "Add x" })));
    assert_eq!(std::fs::read_to_string(ws.join("x.txt")).unwrap().replace("\r\n", "\n"), "x\n");
    assert!(!folder.exists());
}

#[test]
fn a_clean_squash_keeps_the_persons_unrelated_changes_in_the_main_checkout() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&ws, "a.txt", "mine\n");
    ended(&end(&mut p, "merge", json!({ "message": "Add b" })));
    assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "mine\n");
    assert_eq!(std::fs::read_to_string(ws.join("b.txt")).unwrap(), "b\n");
}

#[test]
fn a_merge_commit_has_both_parents_and_commits_the_files_first() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");
    commit(&ws, "d.txt", "d\n", "Main moves on");
    let main = sh(&ws, &["rev-parse", "HEAD"]);
    let plan = plan(&mut p, "merge", json!({ "how": "merge" }));
    assert!(option(&plan, "commitMessage").is_some() && option(&plan, "message").is_some(), "{plan}");
    ended(&end(&mut p, "merge", json!({ "how": "merge", "message": "Merge the fix", "commitMessage": "Add c" })));
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Merge the fix");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD^1"]), main);
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s", "HEAD^2"]), "Add c");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s", "HEAD^2^"]), "Add b");
    assert!(ws.join("c.txt").exists() && ws.join("d.txt").exists());
    assert_eq!(branches(&ws), "");
}

#[test]
fn a_merge_commit_sent_the_squash_draft_untouched_gets_a_message_about_the_merge() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");
    // The dialog drafted for a squash first; How then changed, and the shell sends that draft back.
    let squash = option(&plan(&mut p, "merge", json!({})), "message").unwrap()["value"].as_str().unwrap().to_owned();
    assert!(squash.contains("Uncommitted files:"), "{squash}");
    let merge = option(&plan(&mut p, "merge", json!({ "how": "merge" })), "message").unwrap()["value"].as_str().unwrap().to_owned();
    assert!(merge.contains("Commits:") && !merge.contains("Uncommitted files"), "{merge}");
    ended(&end(&mut p, "merge", json!({ "how": "merge", "message": squash.replace('\n', "\r\n"), "commitMessage": "Add c" })));
    let body = sh(&ws, &["log", "-1", "--format=%B"]);
    assert!(body.contains("Add b") && !body.contains("Uncommitted files"), "{body}");
}

#[test]
fn a_rebase_replays_the_commits_onto_the_target_and_fast_forwards_it() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    commit(&ws, "d.txt", "d\n", "Main moves on");
    let main = sh(&ws, &["rev-parse", "HEAD"]);
    let plan = plan(&mut p, "merge", json!({ "how": "rebase" }));
    assert!(option(&plan, "message").is_none(), "a rebase keeps its commits: {plan}");
    ended(&end(&mut p, "merge", json!({ "how": "rebase" })));
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Add b");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD^"]), main);
    assert_eq!(sh(&ws, &["rev-list", "--merges", "--count", "HEAD"]), "0");
}

/// A worktree whose commit and the main checkout's both change `a.txt`'s first line.
fn conflicting() -> (super::TempDir, super::Rig, std::path::PathBuf) {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "a.txt", "theirs\ntwo\nthree\n", "Theirs");
    commit(&ws, "a.txt", "ours\ntwo\nthree\n", "Ours");
    write(&ws, "notes.txt", "uncommitted, mine\n");
    (lab, p, folder)
}

#[test]
fn a_rebase_that_conflicts_is_aborted_and_leaves_both_checkouts_as_they_were() {
    let (lab, mut p, folder) = conflicting();
    let ws = lab.ws();
    write(&folder, "c.txt", "c\n");
    let before = snapshot(&ws);
    let message = refused(&end(&mut p, "merge", json!({ "how": "rebase", "commitMessage": "Add c" })), "conflicts");
    assert!(message.contains("a.txt") && message.contains("aborted") && message.contains("committed first"), "{message}");
    assert_eq!(snapshot(&ws), before, "the main checkout is untouched");
    assert_eq!(sh(&folder, &["log", "-1", "--format=%s"]), "Add c", "the commit first stays on the branch");
    assert_eq!(sh(&folder, &["status", "--porcelain"]), "");
    assert!(!lab.ws().join(".git").join("worktrees").join("fix").join("rebase-merge").exists());
    assert_eq!(std::fs::read_to_string(folder.join("a.txt")).unwrap(), "theirs\ntwo\nthree\n");
    assert_eq!(branches(&ws), "papote/fix");
}

#[test]
fn a_squash_or_merge_that_conflicts_changes_nothing() {
    let (lab, mut p, folder) = conflicting();
    let ws = lab.ws();
    let before = snapshot(&ws);
    let tip = sh(&folder, &["rev-parse", "HEAD"]);
    for how in ["squash", "merge"] {
        let answer = end(&mut p, "merge", json!({ "how": how, "message": "Fix" }));
        let message = refused(&answer, "conflicts");
        // A sentence the dialog shows as it is: a capital, what to do next, a final period.
        assert!(message.starts_with("Merging papote/fix into main would conflict in a.txt. Nothing was changed: "), "{message}");
        assert!(message.contains("then end again") && message.ends_with('.'), "{message}");
        assert_eq!(answer["files"], json!(["a.txt"]));
        assert_eq!(snapshot(&ws), before, "{how}");
        assert_eq!(sh(&folder, &["rev-parse", "HEAD"]), tip);
    }
}

#[test]
fn a_fast_forward_that_would_overwrite_the_persons_changes_is_refused() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "a.txt", "theirs\ntwo\nthree\n", "Theirs");
    write(&ws, "a.txt", "mine, not committed\n");
    let before = snapshot(&ws);
    let answer = end(&mut p, "merge", json!({ "message": "Fix" }));
    let message = refused(&answer, "overwrite");
    assert!(message.contains("a.txt"), "{message}");
    assert_eq!(snapshot(&ws), before);
    assert!(folder.exists());
}

#[test]
fn nothing_to_merge_no_target_and_a_moved_target_are_refused() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    let nothing = plan(&mut p, "merge", json!({}));
    assert_eq!(blockers(&nothing), ["nothing-to-merge"]);
    let said = nothing["blockers"][0]["message"].as_str().unwrap();
    assert!(said.starts_with("The branch papote/fix has no commit that main lacks") && said.ends_with("removes the worktree)."), "{said}");
    let message = refused(&end(&mut p, "merge", json!({ "message": "x" })), "nothing-to-merge");
    assert_eq!(message, said);

    commit(&folder, "b.txt", "b\n", "Add b");
    refused(&end(&mut p, "merge", json!({ "message": "  " })), "empty-message");
    // The plan named main at its tip; the person switches to another branch at the same commit
    // before confirming: the dialog sends back what it showed.
    let main = sh(&ws, &["rev-parse", "main"]);
    let into = option(&plan(&mut p, "merge", json!({})), "target").unwrap().clone();
    assert_eq!(into["value"], format!("main {main}"));
    assert_eq!(into["kind"], "choice");
    assert_eq!(into["choices"], json!([{ "id": format!("main {main}"), "title": format!("main at {}", &main[..7]) }]));
    sh(&ws, &["switch", "-q", "-c", "dev"]);
    let message = refused(&end_raw(&mut p, "merge", json!({ "message": "Add b", "target": into["value"] })), "target-moved");
    assert!(message.contains("now dev, not main"), "{message}");
    assert_eq!(sh(&ws, &["rev-parse", "dev"]), main);
    assert_eq!(sh(&ws, &["rev-parse", "main"]), main);
    sh(&ws, &["switch", "-q", "main"]);

    sh(&ws, &["switch", "-q", "--detach"]);
    assert!(blockers(&plan(&mut p, "merge", json!({}))).contains(&"no-target"));
    refused(&end(&mut p, "merge", json!({ "message": "Add b" })), "no-target");
    assert!(folder.exists());
}

#[test]
fn the_merge_is_bound_to_the_target_and_tip_the_plan_named() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let into = option(&plan(&mut p, "merge", json!({})), "target").unwrap()["value"].clone();
    // A later plan (another client, after main moved) does not change what this one confirmed.
    commit(&ws, "d.txt", "d\n", "Main moves on");
    let moved = sh(&ws, &["rev-parse", "main"]);
    plan(&mut p, "merge", json!({}));
    let message = refused(&end_raw(&mut p, "merge", json!({ "message": "Add b", "target": into })), "target-moved");
    assert!(message.contains("main moved since the plan"), "{message}");
    assert_eq!(sh(&ws, &["rev-parse", "main"]), moved);
    // No target at all is no confirmation of one.
    let message = refused(&end_raw(&mut p, "merge", json!({ "message": "Add b" })), "target-moved");
    assert!(message.contains("not confirmed"), "{message}");
    // A target the person never saw.
    refused(&end_raw(&mut p, "merge", json!({ "message": "Add b", "target": format!("main {}", "0".repeat(40)) })), "target-moved");
    assert_eq!(sh(&ws, &["rev-parse", "main"]), moved);
    assert!(folder.exists());
    // The fresh plan's target is the one that merges.
    ended(&end(&mut p, "merge", json!({ "message": "Add b" })));
    assert_eq!(sh(&ws, &["rev-parse", "main^"]), moved);
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s", "main"]), "Add b");
}

#[test]
fn the_fast_forward_keeps_an_ignored_file_of_the_main_checkout() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    write(&folder, "local.cfg", "theirs\n");
    sh(&folder, &["add", "-f", "local.cfg"]);
    sh(&folder, &["commit", "-q", "-m", "Track local.cfg"]);
    // Ignored in the main checkout, and there: the person's own settings.
    std::fs::write(ws.join(".git").join("info").join("exclude"), "/.papote/work/\nlocal.cfg\n").unwrap();
    write(&ws, "local.cfg", "mine\n");
    let before = snapshot(&ws);
    let answer = end(&mut p, "merge", json!({ "message": "Track it" }));
    let message = refused(&answer, "overwrite");
    assert!(message.contains("local.cfg") && message.contains("ignored"), "{message}");
    assert_eq!(answer["files"], json!([{ "path": "local.cfg", "untracked": true }]));
    assert_eq!(snapshot(&ws), before);
    assert_eq!(std::fs::read_to_string(ws.join("local.cfg")).unwrap(), "mine\n");
    // A file where the commit needs a folder is in the way too.
    let lab = lab_with_ignored_file_where_a_folder_comes();
    assert_eq!(lab.1["reason"], "overwrite", "{}", lab.1);
}

/// A worktree whose commit adds `cfg/app.toml` while the main checkout has an ignored file `cfg`:
/// the end's answer.
fn lab_with_ignored_file_where_a_folder_comes() -> (super::TempDir, serde_json::Value) {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "cfg/app.toml", "x = 1\n", "Add cfg");
    std::fs::write(ws.join(".git").join("info").join("exclude"), "/.papote/work/\n/cfg\n").unwrap();
    write(&ws, "cfg", "mine\n");
    let answer = end(&mut p, "merge", json!({ "message": "Add cfg" }));
    assert_eq!(std::fs::read_to_string(ws.join("cfg")).unwrap(), "mine\n");
    (lab, answer)
}

#[test]
fn a_fast_forward_moves_only_the_target_branch() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    sh(&ws, &["branch", "twin"]);
    let twin = sh(&ws, &["rev-parse", "twin"]);
    ended(&end(&mut p, "merge", json!({ "message": "Add b" })));
    assert_eq!(sh(&ws, &["rev-parse", "twin"]), twin);
    assert_eq!(sh(&ws, &["symbolic-ref", "--short", "HEAD"]), "main");
    assert_eq!(sh(&ws, &["status", "--porcelain"]), "");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%gs", "-g", "HEAD"]), format!("merge {}: Fast-forward (Papote)", sh(&ws, &["rev-parse", "HEAD"])));
}

#[test]
fn the_setting_preselects_how_and_the_plan_names_the_current_branch() {
    let lab = lab();
    let ws = lab.ws();
    sh(&ws, &["switch", "-q", "-c", "develop"]);
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let message =
        json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": ["worktreeMerge"], "settings": { "worktreeMerge": "rebase" } } });
    p.handle(&message.to_string());
    let plan = plan(&mut p, "merge", json!({}));
    assert_eq!(option(&plan, "how").unwrap()["value"], "rebase", "{plan}");
    assert!(plan["summary"].as_str().unwrap().contains("`develop`"));
    ended(&end(&mut p, "merge", json!({})));
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s", "develop"]), "Add b");
    assert_eq!(sh(&ws, &["rev-parse", "main"]), sh(&ws, &["rev-parse", "develop^"]));
}

/// An ignored file of the worktree held open without sharing delete (a dev server's log) stops
/// its removal on Windows: the merge is done, and pressing the action again finishes the removal.
#[cfg(windows)]
#[test]
fn a_removal_that_failed_after_the_merge_is_finished_by_a_retry() {
    use std::os::windows::fs::OpenOptionsExt;
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    std::fs::write(ws.join(".git").join("info").join("exclude"), "/.papote/work/\n*.log\n").unwrap();
    write(&folder, "server.log", "running\n");
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(folder.join("server.log")).unwrap();
    let message = refused(&end(&mut p, "merge", json!({ "message": "Add b" })), "remove-failed");
    assert!(message.starts_with("Merged papote/fix into main"), "{message}");
    assert!(message.contains("a program holds .papote/work/fix/server.log open"), "{message}");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Add b");
    assert_eq!(super::finish_tests::record(&lab)["fix"]["merged"], true);
    drop(held);
    let message = ended(&end(&mut p, "merge", json!({ "message": "Add b" })));
    assert!(message.contains("already"), "{message}");
    assert_eq!(sh(&ws, &["rev-list", "--count", "HEAD"]), "2", "no second commit");
    assert_eq!(branches(&ws), "");
}

#[test]
fn a_file_may_replace_a_clean_tracked_folder_but_not_one_holding_local_files() {
    let lab = lab();
    let ws = lab.ws();
    commit(&ws, "cfg/app.toml", "x = 1\n", "Track cfg/app.toml");
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    sh(&folder, &["rm", "-q", "-r", "cfg"]);
    commit(&folder, "cfg", "a file now\n", "cfg becomes a file");
    // An untracked file in the folder would be lost: refused.
    write(&ws, "cfg/local.txt", "mine\n");
    let before = snapshot(&ws);
    let answer = end(&mut p, "merge", json!({ "message": "cfg becomes a file" }));
    assert!(refused(&answer, "overwrite").contains("cfg"), "{answer}");
    assert_eq!(snapshot(&ws), before);
    // Without it, the tracked folder is replaced.
    std::fs::remove_file(ws.join("cfg").join("local.txt")).unwrap();
    ended(&end(&mut p, "merge", json!({ "message": "cfg becomes a file" })));
    assert_eq!(std::fs::read_to_string(ws.join("cfg")).unwrap(), "a file now\n");
    assert_eq!(sh(&ws, &["status", "--porcelain"]), "");
}

#[test]
fn a_merged_record_skips_the_target_check_only_for_the_pure_removal() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    // `merged` set, but the branch still adds something: a real merge, bound to what was confirmed.
    let file = lab.path().join("data").join("worktrees.json");
    let mut record: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    record["fix"]["merged"] = json!(true);
    std::fs::write(&file, record.to_string()).unwrap();
    let message = refused(&end_raw(&mut p, "merge", json!({ "message": "Add b" })), "target-moved");
    assert!(message.contains("not confirmed"), "{message}");
    assert_eq!(sh(&ws, &["rev-list", "--count", "HEAD"]), "1");
    ended(&end(&mut p, "merge", json!({ "message": "Add b" })));
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Add b");
}

#[test]
fn only_a_read_tree_refused_by_its_checks_wrote_nothing() {
    use crate::fastforward::read_tree_refused;
    let output =
        |stderr: &str| crate::host::RunOutput { exit_code: Some(128), timed_out: false, stdout: Vec::new(), stderr: stderr.as_bytes().to_vec(), dropped: 0 };
    let refused = read_tree_refused(&output("error: Entry 'a.txt' not uptodate. Cannot merge.\n")).unwrap();
    assert_eq!(refused["reason"], "overwrite");
    let refused = read_tree_refused(&output("error: Untracked working tree file 'b' would be overwritten by merge.\n")).unwrap();
    assert_eq!(refused["files"], json!([{ "path": "b", "untracked": true }]));
    assert_eq!(read_tree_refused(&output("fatal: Unable to create '/w/.git/index.lock': File exists.\n")).unwrap()["reason"], "locked");
    // A write that failed partway is no such refusal: the files may have changed.
    assert!(read_tree_refused(&output("error: unable to write file 'big.bin': File too large\nfatal: cannot write\n")).is_none());
    // Nor is one of a tracked file named index.lock, whatever its message names.
    assert!(read_tree_refused(&output("error: unable to write file index.lock\nfatal: cannot write\n")).is_none());
}
