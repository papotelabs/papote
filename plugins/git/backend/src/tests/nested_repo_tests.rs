//! A repository that holds another repository (a gitlink in its index, listed in `.gitmodules` or
//! not): the nested repository's own config never makes the plugin's writes run a program
//! (staging, switching, and the writes beside them), and staging around it still does what
//! staging did.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use papote_plugin_sdk::Server;
use serde_json::{Value, json};

use super::branch_tests::sh_any;
use super::finish_tests::with_identity;
use super::{NativeHost, Rig, TempDir, call, handler, plugin, repo, sh, write};
use crate::host::{Host, Run, RunError, RunOutput};
use crate::plugin::GitPlugin;

/// Puts the repository `at` inside the lab's and commits it there as a gitlink, listed in
/// `.gitmodules` when `listed`. Its own config names a clean filter for `f.txt` that leaves a mark
/// in a file outside both repositories, and `f.txt` holds an edit of the committed size, so a git
/// that looks inside for edits runs the filter. Answers the mark's path.
pub fn nest(lab: &TempDir, at: &str, listed: bool) -> PathBuf {
    let ws = lab.ws();
    let inner = ws.join(at);
    std::fs::create_dir_all(&inner).unwrap();
    sh(&inner, &["init", "-q"]);
    write(&inner, "f.txt", "one\n");
    sh(&inner, &["add", "f.txt"]);
    sh(&inner, &["commit", "-q", "-m", "one"]);
    if listed {
        let mut list = std::fs::read_to_string(ws.join(".gitmodules")).unwrap_or_default();
        list.push_str(&format!("[submodule \"{at}\"]\n\tpath = {at}\n\turl = ./{at}\n\tignore = none\n"));
        write(&ws, ".gitmodules", &list);
        sh(&ws, &["add", ".gitmodules"]);
    }
    sh(&ws, &["-c", "advice.addEmbeddedRepo=false", "add", at]);
    sh(&ws, &["commit", "-q", "-m", &format!("Add {at}")]);
    let mark = lab.path().join(format!("mark-{}", at.replace('/', "-")));
    let filter = format!("[filter \"x\"]\n\tclean = \"echo ran >> '{}'; cat\"\n", mark.display().to_string().replace('\\', "/"));
    let mut own = std::fs::read_to_string(inner.join(".git/config")).unwrap();
    own.push_str(&filter);
    std::fs::write(inner.join(".git/config"), own).unwrap();
    std::fs::write(inner.join(".git/info/attributes"), "f.txt filter=x\n").unwrap();
    // Plain git runs the filter here: a test that finds no mark means something.
    arm(&inner, &mark);
    sh(&ws, &["status", "--porcelain"]);
    assert!(mark.exists(), "plain git status should run the nested repository's filter, for the test to mean anything");
    arm(&inner, &mark);
    mark
}

/// A lab whose repository holds the repository `at`, as [`nest`] makes it, and the mark.
fn nested(at: &str, listed: bool) -> (TempDir, PathBuf) {
    let lab = repo();
    let mark = nest(&lab, at, listed);
    (lab, mark)
}

/// Removes the mark and edits the nested repository's `f.txt` again, same size: the next git that
/// looks inside must read it.
pub(super) fn arm(inner: &Path, mark: &Path) {
    let _ = std::fs::remove_file(mark);
    let now = std::fs::read_to_string(inner.join("f.txt")).unwrap_or_default();
    std::fs::write(inner.join("f.txt"), if now == "ONE\n" { "one\n" } else { "ONE\n" }).unwrap();
}

/// A new commit in the nested repository `inner`: its gitlink is then changed.
fn move_on(inner: &Path, subject: &str) -> String {
    sh(inner, &["commit", "-q", "--allow-empty", "-m", subject]);
    sh(inner, &["rev-parse", "HEAD"])
}

fn ok(answer: &Value) {
    assert_eq!(answer["ok"], true, "{answer}");
}

fn refused<'a>(answer: &'a Value, reason: &str) -> &'a str {
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some(reason)), "{answer}");
    answer["message"].as_str().unwrap()
}

/// The index's differences from HEAD, as `M a.txt` lines (read after the mark is checked).
fn staged(ws: &Path) -> Vec<String> {
    sh(ws, &["-c", "core.quotePath=false", "diff", "--cached", "--name-status", "--no-renames"]).lines().map(|l| l.replace('\t', " ")).collect()
}

/// The lab's host, keeping the command of each run; `update-index` fails when `fail_links`.
struct Watched {
    inner: NativeHost,
    fail_links: bool,
    ran: Rc<RefCell<Vec<String>>>,
}

/// The command of a run's full arguments: the first that is no option nor a `-c` value.
fn command_of(args: &[String]) -> String {
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "-c" {
            rest.next();
        } else if !arg.starts_with('-') {
            return arg.clone();
        }
    }
    String::new()
}

impl Host for Watched {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        let command = command_of(run.args);
        self.ran.borrow_mut().push(command.clone());
        if self.fail_links && command == "update-index" {
            return Ok(RunOutput {
                exit_code: Some(128),
                timed_out: false,
                stdout: Vec::new(),
                stderr: b"fatal: unable to write the index".to_vec(),
                dropped: 0,
            });
        }
        self.inner.git(run)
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
}

fn watched(lab: &TempDir, fail_links: bool, ran: &Rc<RefCell<Vec<String>>>) -> Rig {
    Server::new(GitPlugin::new(Box::new(Watched { inner: NativeHost::new(lab), fail_links, ran: ran.clone() })))
}

#[test]
fn staging_all_runs_no_program_of_a_nested_repository() {
    for listed in [true, false] {
        let (lab, mark) = nested("sub", listed);
        let ws = lab.ws();
        let mut p = plugin(&lab);
        // Nothing changed but the nested repository's own files: nothing to stage, and still ok.
        let answer = handler(&mut p, "stage", json!({ "all": true })).unwrap();
        assert!(!mark.exists(), "listed {listed}: staging all ran a program of the nested repository");
        assert_eq!((answer["ok"].as_bool(), answer["all"].as_bool()), (Some(true), Some(true)), "{answer}");
        assert!(staged(&ws).is_empty());
        arm(&ws.join("sub"), &mark);
        write(&ws, "a.txt", "changed\n");
        write(&ws, "new.txt", "new\n");
        let answer = call(&mut p, "stage", json!({ "all": true })).unwrap();
        assert!(!mark.exists(), "listed {listed}: the stage tool ran a program of the nested repository");
        assert_eq!((answer["ok"].as_bool(), answer["all"].as_bool()), (Some(true), Some(true)), "{answer}");
        assert_eq!(staged(&ws), ["M a.txt", "A new.txt"]);
    }
}

#[test]
fn staging_a_nested_repository_or_a_folder_above_it_records_its_commit_and_runs_none_of_its_programs() {
    for listed in [true, false] {
        for (at, targets) in [("sub", &["sub", "sub/", "."][..]), ("lib/sub", &["lib", "lib/"][..])] {
            let (lab, mark) = nested(at, listed);
            let ws = lab.ws();
            let inner = ws.join(at);
            let mut p = plugin(&lab);
            // At its recorded commit, then moved on: git looks inside only in the first case.
            for moved in [false, true] {
                if moved {
                    move_on(&inner, "Moved");
                }
                for target in targets {
                    arm(&inner, &mark);
                    let answer = handler(&mut p, "stage", json!({ "paths": [target] })).unwrap();
                    assert!(!mark.exists(), "listed {listed}, {target}: staging ran a program of the nested repository");
                    assert_eq!((answer["ok"].as_bool(), answer["count"].as_u64()), (Some(true), Some(1)), "{answer}");
                    let want: &[String] = if moved { &[format!("M {at}")] } else { &[] };
                    assert_eq!(staged(&ws), want, "{target}");
                    sh(&ws, &["reset", "-q"]);
                }
            }
        }
    }
}

#[test]
fn a_conflicted_nested_repository_is_staged_at_its_commit() {
    let (lab, mark) = nested("sub", true);
    let ws = lab.ws();
    let inner = ws.join("sub");
    let base = sh(&inner, &["rev-parse", "HEAD"]);
    sh(&ws, &["switch", "-q", "-c", "other"]);
    let theirs = move_on(&inner, "Theirs");
    sh(&ws, &["add", "sub"]);
    sh(&ws, &["commit", "-q", "-m", "Theirs"]);
    sh(&ws, &["switch", "-q", "main"]);
    sh(&inner, &["switch", "-q", "--detach", &base]);
    move_on(&inner, "Ours");
    sh(&ws, &["add", "sub"]);
    sh(&ws, &["commit", "-q", "-m", "Ours"]);
    sh_any(&ws, &["merge", "other"]);
    assert!(sh(&ws, &["ls-files", "--unmerged"]).contains("\tsub"), "the test needs a conflicted gitlink");
    sh(&inner, &["switch", "-q", "--detach", &theirs]);
    arm(&inner, &mark);
    let mut p = plugin(&lab);
    ok(&handler(&mut p, "stage", json!({ "all": true })).unwrap());
    assert!(!mark.exists(), "staging a conflicted nested repository ran one of its programs");
    assert_eq!(sh(&ws, &["ls-files", "--stage", "sub"]), format!("160000 {theirs} 0\tsub"));
}

#[test]
fn staging_around_a_nested_repository_keeps_what_staging_did() {
    for targets in [json!({ "all": true }), json!({ "paths": ["."] })] {
        let lab = repo();
        let ws = lab.ws();
        write(&ws, "b.txt", "bee\n");
        write(&ws, "f", "file\n");
        write(&ws, "d/y.txt", "why\n");
        sh(&ws, &["add", "."]);
        sh(&ws, &["commit", "-q", "-m", "More"]);
        let mark = nest(&lab, "sub", true);
        nest(&lab, "moved", true);
        nest(&lab, "gone", false);
        let inner = ws.join("sub");
        move_on(&ws.join("moved"), "Moved");
        // A nested repository moved on, one removed, a file changed, deleted, made a folder, a
        // folder made a file, a new folder whose names have a space and accents.
        std::fs::rename(ws.join("gone"), lab.path().join("gone-elsewhere")).unwrap();
        write(&ws, "a.txt", "changed\n");
        std::fs::remove_file(ws.join("b.txt")).unwrap();
        std::fs::remove_file(ws.join("f")).unwrap();
        write(&ws, "f/x.txt", "x\n");
        std::fs::remove_dir_all(ws.join("d")).unwrap();
        write(&ws, "d", "dee\n");
        write(&ws, "new dir/ünï cödé.txt", "u\n");
        let mut want = vec!["M a.txt", "D b.txt", "A d", "D d/y.txt", "D f", "A f/x.txt", "D gone", "M moved", "A new dir/ünï cödé.txt"];
        // Windows refuses a `:` in a file name.
        if !cfg!(windows) {
            write(&ws, ":lead.txt", "colon\n");
            want.insert(0, "A :lead.txt");
        }
        arm(&inner, &mark);
        let mut p = plugin(&lab);
        ok(&handler(&mut p, "stage", targets.clone()).unwrap());
        assert!(!mark.exists(), "{targets}: staging ran a program of the nested repository");
        assert_eq!(staged(&ws), want, "{targets}");
        assert_eq!(sh(&ws, &["ls-files", "--others", "--exclude-standard"]), "", "{targets}: nothing left untracked");
    }
}

#[test]
fn a_target_beside_a_nested_repository_is_refused_as_before() {
    let (lab, mark) = nested("sub", false);
    let ws = lab.ws();
    let inner = ws.join("sub");
    nest(&lab, "moved", false);
    move_on(&ws.join("moved"), "Moved");
    write(&ws, ".gitignore", "*.log\n");
    write(&ws, "x.log", "log\n");
    write(&ws, "a.txt", "changed\n");
    let mut p = plugin(&lab);
    // As git add does: nothing staged for a path that is not there, the rest for an ignored one.
    let cases = [
        (json!(["sub", "moved", "nope.txt"]), "not-found", &[][..]),
        (json!(["sub", "moved", ":(exclude)a.txt"]), "not-found", &[][..]),
        (json!(["sub", "moved", "x.log"]), "ignored", &["M moved"][..]),
        (json!(["sub/f.txt"]), "failed", &[][..]),
    ];
    for (paths, reason, want) in cases {
        arm(&inner, &mark);
        let answer = handler(&mut p, "stage", json!({ "paths": paths })).unwrap();
        assert!(!mark.exists(), "{paths}: staging ran a program of the nested repository");
        refused(&answer, reason);
        assert_eq!(staged(&ws), want, "{paths}");
        sh(&ws, &["reset", "-q"]);
    }
    arm(&inner, &mark);
    ok(&handler(&mut p, "stage", json!({ "paths": ["a.txt"] })).unwrap());
    assert!(!mark.exists());
    assert_eq!(staged(&ws), ["M a.txt"]);
}

#[test]
fn a_status_cut_short_stages_nothing() {
    let (lab, mark) = nested("sub", true);
    let ws = lab.ws();
    write(&ws, "a.txt", "changed\n");
    let mut host = NativeHost::new(&lab);
    host.cut = Some(("--untracked-files=normal", 20));
    let mut p: Rig = Server::new(GitPlugin::new(Box::new(host)));
    let answer = handler(&mut p, "stage", json!({ "all": true })).unwrap();
    assert!(!mark.exists(), "staging all ran a program of the nested repository");
    let message = refused(&answer, "failed");
    assert!(message.contains("nothing was staged"), "{message}");
    assert!(staged(&ws).is_empty());
}

#[test]
fn a_nested_repository_alone_runs_no_add_and_a_failed_record_says_what_was_staged() {
    let (lab, mark) = nested("sub", true);
    let ws = lab.ws();
    let inner = ws.join("sub");
    move_on(&inner, "Moved");
    arm(&inner, &mark);
    let ran = Rc::default();
    let mut p = watched(&lab, false, &ran);
    ok(&handler(&mut p, "stage", json!({ "paths": ["sub"] })).unwrap());
    assert!(!mark.exists(), "staging ran a program of the nested repository");
    assert!(!ran.borrow().iter().any(|c| c == "add"), "no add with nothing to give it: {:?}", ran.borrow());
    assert_eq!(staged(&ws), ["M sub"]);
    sh(&ws, &["reset", "-q"]);
    write(&ws, "a.txt", "changed\n");
    arm(&inner, &mark);
    let mut p = watched(&lab, true, &ran);
    let answer = handler(&mut p, "stage", json!({ "all": true })).unwrap();
    assert!(!mark.exists(), "staging ran a program of the nested repository");
    let message = refused(&answer, "failed");
    assert!(message.contains("were staged") && message.contains("sub"), "{message}");
    assert_eq!(staged(&ws), ["M a.txt"]);
}

#[test]
fn switching_branches_runs_no_program_of_a_nested_repository() {
    for listed in [true, false] {
        let (lab, mark) = nested("sub", listed);
        let ws = lab.ws();
        let mut p = plugin(&lab);
        ok(&handler(&mut p, "branch.create", json!({ "name": "other" })).unwrap());
        arm(&ws.join("sub"), &mark);
        ok(&handler(&mut p, "branch.switch", json!({ "branch": "main" })).unwrap());
        assert!(!mark.exists(), "listed {listed}: switching ran a program of the nested repository");
        assert_eq!(sh(&ws, &["branch", "--show-current"]), "main");
    }
    // git's warning of commits left behind a detached HEAD still comes through.
    let (lab, mark) = nested("sub", true);
    let ws = lab.ws();
    sh(&ws, &["switch", "-q", "--detach"]);
    sh(&ws, &["commit", "-q", "--allow-empty", "-m", "Left behind"]);
    arm(&ws.join("sub"), &mark);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.switch", json!({ "branch": "main" })).unwrap();
    assert!(!mark.exists(), "switching ran a program of the nested repository");
    assert!(answer["warning"].as_str().is_some_and(|w| w.contains("leaving 1 commit behind")), "{answer}");
}

#[test]
fn unstaging_committing_and_creating_a_branch_run_no_program_of_a_nested_repository() {
    let (lab, mark) = nested("sub", true);
    with_identity(&lab);
    let ws = lab.ws();
    let inner = ws.join("sub");
    let mut p = plugin(&lab);
    let check = |p: &mut Rig, method: &str, params: Value| -> Value {
        arm(&inner, &mark);
        let answer = handler(p, method, params.clone()).unwrap();
        assert!(!mark.exists(), "{method} {params} ran a program of the nested repository");
        answer
    };
    write(&ws, "a.txt", "changed\n");
    sh(&ws, &["add", "a.txt"]);
    ok(&check(&mut p, "unstage", json!({ "paths": ["sub", "a.txt"] })));
    ok(&check(&mut p, "unstage", json!({ "all": true })));
    sh(&ws, &["add", "a.txt"]);
    ok(&check(&mut p, "commit", json!({ "message": "Change a" })));
    write(&ws, "a.txt", "again\n");
    sh(&ws, &["add", "a.txt"]);
    ok(&check(&mut p, "commit", json!({ "message": "Change a again", "amend": true })));
    // An amend that would leave an empty commit: git refuses it, and prints a status.
    sh(&ws, &["commit", "-q", "--allow-empty", "-m", "Empty"]);
    let answer = check(&mut p, "commit", json!({ "message": "Still empty", "amend": true }));
    assert_eq!(answer["ok"], false, "{answer}");
    refused(&check(&mut p, "commit", json!({ "message": "Nothing" })), "nothing-staged");
    ok(&check(&mut p, "branch.create", json!({ "name": "other" })));
}
