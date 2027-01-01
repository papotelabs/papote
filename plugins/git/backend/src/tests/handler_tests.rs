//! The Git tab's handlers through the protocol on real temporary repositories: the Changes
//! pane's groups, cap and filter, the badge, a file's diff on each side and the sides `ui-diff`
//! reads, and the edge states the pane draws (wiki: Git plugin › Edge states).

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::{NativeHost, Rig, TempDir, handler, plugin, repo, sh, write};
use crate::changes::{group, matches};
use crate::host::RunError;
use crate::plugin::GitPlugin;
use crate::sides::{Object, parse_batch_check, read_answer, side_text};
use crate::status;

fn names(rows: &Value) -> Vec<String> {
    rows.as_array().unwrap().iter().map(|r| format!("{} {}", r["letter"].as_str().unwrap(), r["path"].as_str().unwrap())).collect()
}

/// A repository with one file staged and changed again, one changed, one deleted and one new.
fn busy_repo() -> TempDir {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    write(&ws, "gone.txt", "bye\n");
    sh(&ws, &["add", "."]);
    sh(&ws, &["commit", "-q", "-m", "Second"]);
    write(&ws, "a.txt", "one\ntwo\nthree\nfour\n");
    sh(&ws, &["add", "a.txt"]);
    write(&ws, "a.txt", "one\ntwo\nthree\nfour\nfive\n");
    write(&ws, "b.txt", "bee two\n");
    std::fs::remove_file(ws.join("gone.txt")).unwrap();
    write(&ws, "src/new.rs", "fn main() {}\n");
    lab
}

#[test]
fn changes_groups_rows_with_letters_and_counts() {
    let lab = busy_repo();
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(answer["state"], "ok");
    assert_eq!(answer["branch"], "main");
    assert_eq!(answer["detached"], false);
    assert_eq!(names(&answer["staged"]), ["M a.txt"]);
    assert_eq!(names(&answer["unstaged"]), ["M a.txt", "M b.txt", "D gone.txt"]);
    assert_eq!(names(&answer["untracked"]), ["? src/new.rs"]);
    assert_eq!(answer["files"], 4);
    assert_eq!(answer["truncated"], false);
    assert_eq!(answer["staged"][0]["added"], 1);
    assert_eq!(answer["unstaged"][0]["added"], 1);
    assert_eq!(answer["unstaged"][2]["removed"], 1);
    // The first read tells the views; the same state read again does not.
    assert_eq!(p.outbox().messages().iter().filter(|m| m.contains("\"name\":\"changes\"")).count(), 1);
    // The rail's badge is told to ask again with it.
    assert!(p.outbox().messages().iter().any(|m| m.contains("\"name\":\"badge.changed\"")));
    handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(p.outbox().messages().iter().filter(|m| m.contains("\"name\":\"changes\"")).count(), 1);
}

#[test]
fn changes_lists_at_most_max_status_files_and_filters_first() {
    let lab = busy_repo();
    let mut p = plugin(&lab);
    p.plugin.limits.apply(&json!({ "maxStatusFiles": 2 }));
    let answer = handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!((answer["files"].as_u64(), answer["listed"].as_u64(), answer["truncated"].as_bool()), (Some(4), Some(2), Some(true)));
    let filtered = handler(&mut p, "changes", json!({ "filter": "NEW" })).unwrap();
    assert_eq!(names(&filtered["untracked"]), ["? src/new.rs"]);
    assert_eq!((filtered["matched"].as_u64(), filtered["truncated"].as_bool()), (Some(1), Some(false)));
}

#[test]
fn badge_counts_changed_files() {
    let lab = busy_repo();
    assert_eq!(handler(&mut plugin(&lab), "badge", json!({ "pane": "changes" })).unwrap(), json!({ "text": "4", "tone": "primary" }));
    let clean = repo();
    assert_eq!(handler(&mut plugin(&clean), "badge", json!({ "pane": "changes" })).unwrap(), json!({ "text": "" }));
}

#[test]
fn a_folder_made_a_repository_is_read_as_one_by_the_same_plugin() {
    let lab = TempDir::new();
    let mut p = plugin(&lab);
    assert_eq!(handler(&mut p, "changes", json!({})).unwrap()["state"], "not-repository");
    sh(&lab.ws(), &["init", "-q", "-b", "main"]);
    let answer = handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!((answer["state"].as_str(), answer["branch"].as_str(), answer["unborn"].as_bool()), (Some("ok"), Some("main"), Some(true)), "{answer}");
}

#[test]
fn the_fingerprint_moves_with_what_status_does_not_print() {
    let lab = repo();
    let mut p = plugin(&lab);
    let before = handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(before["hasRemote"], false);
    // A remote added in a terminal: git's status prints the same, the pane's Push does not.
    sh(&lab.ws(), &["remote", "add", "origin", "../elsewhere.git"]);
    let after = handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(after["hasRemote"], true);
    assert_ne!(before["fingerprint"], after["fingerprint"]);
    // A merge begun: its state file alone says so.
    write(&lab.ws(), ".git/MERGE_HEAD", &format!("{}\n", after["head"].as_str().unwrap()));
    let merging = handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(merging["operation"], "merge");
    assert_ne!(after["fingerprint"], merging["fingerprint"]);
    // A branch made, then deleted (an End and merge removes the worktree's): the History's labels move.
    sh(&lab.ws(), &["branch", "papote/second-try"]);
    let made = handler(&mut p, "changes", json!({})).unwrap();
    assert_ne!(merging["fingerprint"], made["fingerprint"]);
    sh(&lab.ws(), &["branch", "-D", "papote/second-try"]);
    let deleted = handler(&mut p, "changes", json!({})).unwrap();
    assert_ne!(made["fingerprint"], deleted["fingerprint"]);
    assert_eq!(merging["fingerprint"], deleted["fingerprint"]);
}

#[test]
fn edge_states_are_answers_the_pane_draws() {
    let lab = TempDir::new();
    let answer = handler(&mut plugin(&lab), "changes", json!({})).unwrap();
    assert_eq!(answer["state"], "not-repository");
    assert!(answer["message"].as_str().unwrap().contains("is not a Git repository"));
    assert_eq!(handler(&mut plugin(&lab), "badge", json!({})).unwrap(), json!({ "text": "" }));

    let lab = repo();
    let mut host = NativeHost::new(&lab);
    host.refuse = Some(RunError::ProgramMissing("git".into()));
    let answer = handler(&mut Server::new(GitPlugin::new(Box::new(host))), "changes", json!({})).unwrap();
    assert_eq!(answer["state"], "git-missing");

    // The workspace is a subfolder of the repository: its top and .git are outside the grant.
    let lab = repo();
    write(&lab.ws(), "pkg/x.txt", "x\n");
    let mut host = NativeHost::new(&lab);
    host.set_workspace(lab.ws().join("pkg"));
    let answer = handler(&mut Server::new(GitPlugin::new(Box::new(host))), "changes", json!({})).unwrap();
    assert_eq!(answer["state"], "outside");
}

#[test]
fn a_linked_worktree_of_a_repository_outside_is_said_with_the_repositorys_folder() {
    let lab = repo();
    sh(&lab.ws(), &["worktree", "add", "-q", "-b", "side", "../linked"]);
    let mut host = NativeHost::new(&lab);
    host.set_workspace(lab.path().join("linked"));
    let mut p = Server::new(GitPlugin::new(Box::new(host)));
    let own = lab.ws().display().to_string().replace('\\', "/");
    for method in ["changes", "branches"] {
        let answer = handler(&mut p, method, json!({})).unwrap();
        assert_eq!(answer["state"], "linked-worktree", "{method}: {answer}");
        let message = answer["message"].as_str().unwrap();
        assert!(message.contains(&format!("is a linked worktree of the repository in {own}, which Git cannot reach")), "{message}");
    }
    assert_eq!(crate::git::repository_folder("C:/r/.git"), Some("C:/r"));
    assert_eq!(crate::git::repository_folder("C:/r.git"), None);
}

/// The workspace on `folder`: what `changes` and `branches` answer, both the same refusal.
fn refused_at(lab: &TempDir, folder: &std::path::Path) -> Value {
    let mut host = NativeHost::new(lab);
    host.set_workspace(folder.to_path_buf());
    let mut p = Server::new(GitPlugin::new(Box::new(host)));
    let answer = handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(handler(&mut p, "branches", json!({})).unwrap()["state"], answer["state"]);
    answer
}

#[test]
fn a_repository_that_keeps_its_data_in_no_working_folder_is_said_with_that_folder() {
    let lab = repo();
    let at = |p: &std::path::Path| p.display().to_string().replace('\\', "/");
    // A linked worktree of a bare repository.
    sh(lab.path(), &["clone", "-q", "--bare", "ws", "bare.git"]);
    sh(&lab.path().join("bare.git"), &["worktree", "add", "-q", "-b", "side", "../barewt"]);
    // A repository made with --separate-git-dir: its main checkout, then a linked worktree of it.
    let (sep, data) = (lab.path().join("sep"), lab.path().join("sepdata"));
    sh(lab.path(), &["init", "-q", "--separate-git-dir", &at(&data), "sep"]);
    write(&sep, "a.txt", "one\n");
    sh(&sep, &["add", "a.txt"]);
    sh(&sep, &["commit", "-q", "-m", "First"]);
    sh(&sep, &["worktree", "add", "-q", "-b", "side", "../sepwt"]);
    for (folder, dir, linked) in [("barewt", "bare.git", true), ("sepwt", "sepdata", true), ("sep", "sepdata", false)] {
        let answer = refused_at(&lab, &lab.path().join(folder));
        assert_eq!(answer["state"], "git-dir-elsewhere", "{folder}: {answer}");
        let message = answer["message"].as_str().unwrap();
        assert!(
            message.contains(&format!("keeps its data in {}, outside this workspace's folder and with no working folder", at(&lab.path().join(dir)))),
            "{message}"
        );
        assert_eq!(message.contains("is a linked worktree"), linked, "{message}");
    }
}

#[test]
fn changes_says_whether_there_is_a_remote_to_push_to() {
    let lab = repo();
    let mut p = plugin(&lab);
    assert_eq!(handler(&mut p, "changes", json!({})).unwrap()["hasRemote"], false);
    sh(&lab.ws(), &["remote", "add", "origin", "https://example.com/x.git"]);
    assert_eq!(handler(&mut p, "changes", json!({})).unwrap()["hasRemote"], true);
}

#[test]
fn no_commit_yet_and_detached_head_are_said() {
    let lab = TempDir::new();
    sh(&lab.ws(), &["init", "-q"]);
    write(&lab.ws(), "first.txt", "hello\n");
    sh(&lab.ws(), &["add", "first.txt"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!((answer["unborn"].as_bool(), answer["detached"].as_bool()), (Some(true), Some(false)));
    assert_eq!(names(&answer["staged"]), ["A first.txt"]);
    let file = handler(&mut p, "file", json!({ "path": "first.txt", "side": "staged" })).unwrap();
    assert_eq!((file["a"]["ref"].as_str(), file["b"]["ref"].as_str(), file["added"].as_u64()), (Some("empty"), Some("index"), Some(1)));

    let lab = repo();
    sh(&lab.ws(), &["checkout", "-q", "--detach"]);
    let answer = handler(&mut plugin(&lab), "changes", json!({})).unwrap();
    assert_eq!((answer["detached"].as_bool(), answer["branch"].is_null(), answer["head"].as_str().map(str::len)), (Some(true), true, Some(7)));
}

#[test]
fn file_names_the_two_sides_of_each_change() {
    let lab = busy_repo();
    let mut p = plugin(&lab);
    let sides = |p: &mut Rig, path: &str, side: &str| {
        let f = handler(p, "file", json!({ "path": path, "side": side })).unwrap();
        (f["a"]["ref"].as_str().unwrap().to_owned(), f["b"]["ref"].as_str().unwrap().to_owned(), f["added"].as_u64().unwrap(), f["removed"].as_u64().unwrap())
    };
    assert_eq!(sides(&mut p, "a.txt", "staged"), ("head".into(), "index".into(), 1, 0));
    assert_eq!(sides(&mut p, "a.txt", "unstaged"), ("index".into(), "worktree".into(), 1, 0));
    assert_eq!(sides(&mut p, "gone.txt", "unstaged"), ("index".into(), "empty".into(), 0, 1));
    assert_eq!(sides(&mut p, "src/new.rs", "untracked"), ("empty".into(), "worktree".into(), 1, 0));
}

#[test]
fn file_says_binary_too_large_and_whitespace_only() {
    let lab = repo();
    let ws = lab.ws();
    std::fs::write(ws.join("pic.bin"), [0u8, 1, 2, 3, 0, 9]).unwrap();
    write(&ws, "a.txt", "one\n  two\nthree\n");
    write(&ws, "big.txt", &"line of text\n".repeat(200));
    let mut p = plugin(&lab);
    p.plugin.limits.apply(&json!({ "maxDiffKB": 1 }));
    let bin = handler(&mut p, "file", json!({ "path": "pic.bin", "side": "untracked" })).unwrap();
    assert_eq!(bin["binary"], true);
    let big = handler(&mut p, "file", json!({ "path": "big.txt", "side": "untracked" })).unwrap();
    assert_eq!((big["tooLarge"].as_bool(), big["maxDiffKB"].as_u64()), (Some(true), Some(1)));
    let shown = handler(&mut p, "file", json!({ "path": "a.txt", "side": "unstaged" })).unwrap();
    assert_eq!(shown["noChange"], false);
    let ignored = handler(&mut p, "file", json!({ "path": "a.txt", "side": "unstaged", "whitespace": "ignore-all" })).unwrap();
    assert_eq!((ignored["noChange"].as_bool(), ignored["whitespace"].as_str()), (Some(true), Some("ignore-all")));
}

#[test]
fn side_open_reads_head_index_and_working_folder() {
    let lab = busy_repo();
    let mut p = plugin(&lab);
    let text = |p: &mut Rig, r: &str| handler(p, "side.open", json!({ "path": "a.txt", "ref": r })).unwrap()["text"].as_str().unwrap().to_owned();
    assert_eq!(text(&mut p, "head"), "one\ntwo\nthree\n");
    assert_eq!(text(&mut p, "index"), "one\ntwo\nthree\nfour\n");
    assert_eq!(text(&mut p, "worktree"), "one\ntwo\nthree\nfour\nfive\n");
    assert_eq!(text(&mut p, "empty"), "");
    let opened = handler(&mut p, "side.open", json!({ "path": "a.txt", "ref": "worktree" })).unwrap();
    assert_eq!((opened["lines"].as_u64(), opened["readOnly"].as_bool(), opened["mode"].as_str()), (Some(6), Some(true), Some("buffer")));
    let part = handler(&mut p, "side.read", json!({ "path": "a.txt", "ref": "worktree", "version": opened["version"], "from": 2, "to": 3 })).unwrap();
    assert_eq!(part["text"], "two\nthree");
    let stale = handler(&mut p, "side.read", json!({ "path": "a.txt", "ref": "head", "version": "nope", "from": 1, "to": 1 })).unwrap_err();
    assert!(stale.starts_with("changed:"), "{stale}");
    assert!(handler(&mut p, "side.open", json!({ "path": "../x", "ref": "head" })).unwrap_err().contains("leaves the repository"));
}

#[test]
fn grouping_matching_and_parts_alone() {
    let raw = b"# branch.oid abc\0# branch.head main\x001 MM N... 100644 100644 100644 h h a.txt\0? new.txt\0u UU N... 1 2 3 4 h1 h2 h3 c.txt\0";
    let parsed = status::parse(raw);
    let groups = group(&parsed, None, None, "", 10);
    assert_eq!((groups.conflicts.len(), groups.staged.len(), groups.unstaged.len(), groups.untracked.len(), groups.files), (1, 1, 1, 1, 3));
    assert_eq!(groups.conflicts[0].letter, "UU");
    assert_eq!(group(&parsed, None, None, "", 1).listed, 1);
    assert!(matches("src/Main.rs", "main SRC"));
    assert!(!matches("src/main.rs", "lib"));
    assert_eq!(parse_batch_check(b"blob 12\nHEAD:x missing\ncommit 240\n"), [Object::Blob(12), Object::Missing, Object::Other]);
    assert!(side_text(b"a\0b").binary);
    assert_eq!(side_text(b"a\r\nb\r\n").text.as_deref(), Some("a\r\nb\r\n"));
    let side = side_text(b"1\n2\n3\n4");
    assert_eq!(read_answer(&side, 3, 9)["text"], "3\n4");
    assert_eq!(read_answer(&side, 3, 9)["to"], 4);
}
