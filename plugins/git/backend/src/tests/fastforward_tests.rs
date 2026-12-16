//! The fast-forward of **End and merge** (`fastforward.rs`) on real temporary repositories: a
//! stale stat is no change, staged changes on its files refuse it, a checkout switched under it is
//! never moved back, and the commands of a `partial` refusal.

use std::path::PathBuf;

use serde_json::json;

use papote_plugin_sdk::Server;

use super::branch_tests::commit;
use super::finish_tests::{end, ended, lab, refused, worktree};
use super::{NativeHost, TempDir, sh, write};
use crate::fastforward::put_back;
use crate::host::{Host, Run, RunError, RunOutput};
use crate::plugin::GitPlugin;

#[test]
fn a_file_whose_time_changed_but_not_its_bytes_is_fast_forwarded() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = super::plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "a.txt", "theirs\ntwo\nthree\n", "Theirs");
    // Same bytes, another time: the index's stat data no longer matches.
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    std::fs::File::options().write(true).open(ws.join("a.txt")).unwrap().set_modified(old).unwrap();
    ended(&end(&mut p, "merge", json!({ "message": "Theirs" })));
    assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "theirs\ntwo\nthree\n");
    assert_eq!(sh(&ws, &["status", "--porcelain"]), "");
}

#[test]
fn staged_changes_on_a_file_the_merge_changes_refuse_it_and_unrelated_ones_stay() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = super::plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "a.txt", "theirs\ntwo\nthree\n", "Theirs");
    // Staged as the commit has it: read-tree would keep it, and moving back would lose it.
    write(&ws, "a.txt", "theirs\ntwo\nthree\n");
    sh(&ws, &["add", "a.txt"]);
    let answer = end(&mut p, "merge", json!({ "message": "Theirs" }));
    assert!(refused(&answer, "overwrite").contains("a.txt"), "{answer}");
    assert_eq!(answer["files"], json!([{ "path": "a.txt", "untracked": false }]));
    assert_eq!(sh(&ws, &["diff", "--cached", "--name-only"]), "a.txt");
    assert!(folder.exists());

    sh(&ws, &["reset", "-q", "--hard"]);
    write(&ws, "c.txt", "mine\n");
    sh(&ws, &["add", "c.txt"]);
    ended(&end(&mut p, "merge", json!({ "message": "Theirs" })));
    assert_eq!(sh(&ws, &["diff", "--cached", "--name-only"]), "c.txt");
    assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "theirs\ntwo\nthree\n");
}

/// A native host that, once the fast-forward's `read-tree` moved the files, switches the main
/// checkout to a new branch `other` at the merged commit, as a terminal would.
struct Interloper {
    inner: NativeHost,
    ws: PathBuf,
    switched: bool,
}

impl Host for Interloper {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        let out = self.inner.git(run)?;
        let at = run.args.iter().position(|a| a == "read-tree");
        if let Some(at) = at
            && !self.switched
            && run.args[at..].len() == 5
        {
            self.switched = true;
            sh(&self.ws, &["switch", "-q", "-c", "other", &run.args[at + 4]]);
        }
        Ok(out)
    }
    fn file_size(&self, path: &str) -> Option<u64> {
        self.inner.file_size(path)
    }
    fn exists(&self, path: &str) -> bool {
        self.inner.exists(path)
    }
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.inner.read(path)
    }
    fn modified(&self, path: &str) -> Option<u64> {
        self.inner.modified(path)
    }
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.inner.write(path, bytes)
    }
    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.inner.put(path, bytes)
    }
    fn links(&self, path: &str) -> Result<Vec<String>, crate::sweep::Stuck> {
        self.inner.links(path)
    }
    fn remove_links(&self, path: &str, names: &[String]) -> Result<(), crate::sweep::Stuck> {
        self.inner.remove_links(path, names)
    }
}

#[test]
fn a_checkout_switched_after_the_files_moved_is_never_moved_back() {
    let lab: TempDir = lab();
    let ws = lab.ws();
    let host = Interloper { inner: NativeHost::new(&lab), ws: ws.clone(), switched: false };
    let mut p = Server::new(GitPlugin::new(Box::new(host)));
    let folder = worktree(&mut p, &lab);
    commit(&folder, "a.txt", "theirs\ntwo\nthree\n", "Theirs");
    let main = sh(&ws, &["rev-parse", "main"]);
    let message = refused(&end(&mut p, "merge", json!({ "message": "Theirs" })), "partial");
    assert!(message.contains("HEAD changed meanwhile"), "{message}");
    // `other` is at the merged commit with its files: nothing staged in reverse there.
    assert_eq!(sh(&ws, &["symbolic-ref", "--short", "HEAD"]), "other");
    assert_eq!(sh(&ws, &["status", "--porcelain"]), "");
    assert_eq!(sh(&ws, &["rev-parse", "main"]), main);
    assert!(folder.exists());
}

#[test]
fn a_partial_refusal_gives_complete_commands_with_quoted_paths() {
    let tip = "1".repeat(40);
    let commit = "2".repeat(40);
    let had = ["docs/setup guide.md".to_owned(), "it's.txt".to_owned()];
    let added = ["new file.txt".to_owned()];
    let steps = put_back("main", &tip, &commit, &had.iter().collect::<Vec<_>>(), &added.iter().collect::<Vec<_>>());
    assert!(steps.contains(&format!("git --literal-pathspecs checkout {tip} -- 'docs/setup guide.md' 'it'\\''s.txt'")), "{steps}");
    assert!(steps.contains("rm -f -- 'new file.txt'"), "{steps}");

    // Past ten paths, the command lists them itself: none left out, no prose inside it.
    let many: Vec<String> = (0..12).map(|n| format!("f{n}.txt")).collect();
    let steps = put_back("main", &tip, &commit, &many.iter().collect::<Vec<_>>(), &[]);
    let pipeline =
        format!("git diff-tree -r -z --no-renames --name-only --diff-filter=a {tip} {commit} | xargs -0 -r git --literal-pathspecs checkout {tip} --");
    assert!(steps.contains(&pipeline), "{steps}");
    assert!(!steps.contains("more") && !steps.contains("f0.txt"), "{steps}");
}
