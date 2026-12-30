//! Staging beside a repository nested in the workspace's, against plain git: each working folder
//! below is staged by the plugin, which must run no program of any nested repository, then by
//! plain `git add --all` from the same index into a copy of it, and both indexes must match, as
//! must what each leaves unstaged. A tracked gitlink `sub` is always there, so the plugin takes
//! its nested path. Where plain git refuses, the plugin must refuse too and stage the same.

use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::OnceLock;

use serde_json::{Value, json};

use super::branch_tests::sh_any;
use super::nested_repo_tests::{arm, nest};
use super::{TempDir, git_command, handler, plugin, repo, sh, write};

/// A lab with the gitlink `sub`, and the nested repositories whose programs must not run: each
/// repository's folder and the mark its filter leaves.
struct Lab {
    lab: TempDir,
    traps: Vec<(PathBuf, PathBuf)>,
    moved: u32,
}

impl Lab {
    fn new() -> Self {
        let lab = repo();
        sh(&lab.ws(), &["config", "core.symlinks", "true"]);
        let mark = nest(&lab, "sub", true);
        let inner = lab.ws().join("sub");
        Self { lab, traps: vec![(inner, mark)], moved: 0 }
    }

    fn ws(&self) -> PathBuf {
        self.lab.ws()
    }

    fn file(&self, at: &str, text: &str) {
        write(&self.ws(), at, text);
    }

    fn link(&self, at: &str, target: &str, dir: bool) {
        make_link(Path::new(target), &self.ws().join(at), dir).unwrap();
    }

    /// A repository at `at` committed in the lab's as a gitlink.
    fn gitlink(&mut self, at: &str) {
        let mark = nest(&self.lab, at, false);
        self.traps.push((self.ws().join(at), mark));
    }

    /// A repository at `at` the lab's index does not hold, with one commit or none, whose own
    /// config names a filter that leaves a mark when a git looks inside for edits.
    fn repo_at(&mut self, at: &str, commit: bool) {
        let inner = self.ws().join(at);
        std::fs::create_dir_all(&inner).unwrap();
        sh(&inner, &["init", "-q"]);
        write(&inner, "f.txt", "one\n");
        if commit {
            sh(&inner, &["add", "f.txt"]);
            sh(&inner, &["commit", "-q", "-m", "one"]);
        }
        let mark = self.lab.path().join(format!("mark-new-{}", at.replace('/', "-")));
        let filter = format!("[filter \"x\"]\n\tclean = \"echo ran >> '{}'; cat\"\n", mark.display().to_string().replace('\\', "/"));
        let mut own = std::fs::read_to_string(inner.join(".git/config")).unwrap();
        own.push_str(&filter);
        std::fs::write(inner.join(".git/config"), own).unwrap();
        std::fs::create_dir_all(inner.join(".git/info")).unwrap();
        std::fs::write(inner.join(".git/info/attributes"), "f.txt filter=x\n").unwrap();
        if commit {
            // A git inside runs the filter: a test that finds no mark means something.
            arm(&inner, &mark);
            sh(&inner, &["status", "--porcelain"]);
            assert!(mark.exists(), "a git inside {at} should run its filter, for the test to mean anything");
        }
        arm(&inner, &mark);
        self.traps.push((inner, mark));
    }

    fn commit(&self, subject: &str) {
        sh(&self.ws(), &["add", "-A"]);
        sh(&self.ws(), &["commit", "-q", "--allow-empty", "-m", subject]);
    }

    /// Takes `at` out of the working folder: a folder is moved out of the workspace (git's objects
    /// are read-only), with the nested repositories in it.
    fn remove(&mut self, at: &str) {
        let path = self.ws().join(at);
        let meta = std::fs::symlink_metadata(&path).unwrap();
        if meta.file_type().is_symlink() {
            std::fs::remove_file(&path).or_else(|_| std::fs::remove_dir(&path)).unwrap();
        } else if meta.is_dir() {
            self.moved += 1;
            std::fs::rename(&path, self.lab.path().join(format!("moved-{}", self.moved))).unwrap();
            self.traps.retain(|(inner, _)| !inner.starts_with(&path));
        } else {
            std::fs::remove_file(&path).unwrap();
        }
    }
}

/// What a case does to its lab's working folder.
type Change = fn(&mut Lab);

#[cfg(unix)]
fn make_link(target: &Path, at: &Path, _dir: bool) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(windows)]
fn make_link(target: &Path, at: &Path, dir: bool) -> std::io::Result<()> {
    if dir { std::os::windows::fs::symlink_dir(target, at) } else { std::os::windows::fs::symlink_file(target, at) }
}

/// Whether this system lets a test make symlinks: Windows does only with the right privilege or
/// developer mode. Elsewhere they must work.
fn symlinks() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        let lab = TempDir::new();
        let ok = make_link(Path::new("ws"), &lab.path().join("probe"), true).is_ok();
        assert!(ok || cfg!(windows), "this system refuses symlinks");
        ok
    })
}

/// Runs git in the workspace `ws` with the index `index` (the lab's own when None).
fn git(ws: &Path, index: Option<&Path>, args: &[&str]) -> Output {
    let home = ws.parent().unwrap().join("home");
    let mut command = git_command();
    command.args(["-c", "core.autocrlf=false"]).args(args).current_dir(ws);
    command.env("HOME", &home).env("USERPROFILE", &home).env("GIT_CONFIG_NOSYSTEM", "1");
    if let Some(index) = index {
        command.env("GIT_INDEX_FILE", index);
    }
    command.output().unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The index whole, and what stays unstaged: tracked files that differ (a nested repository's
/// own edits left out) and untracked paths.
fn state(ws: &Path, index: Option<&Path>) -> (String, String) {
    let staged = text(&git(ws, index, &["ls-files", "--stage"]));
    let diff = text(&git(ws, index, &["diff", "--name-status", "--no-renames", "--ignore-submodules=dirty"]));
    let others = text(&git(ws, index, &["ls-files", "--others", "--exclude-standard", "--directory"]));
    (staged, format!("{diff}{others}"))
}

/// Stages the lab all at once, as `.`, and as each of `covering`, each time from the same index,
/// and compares with plain git.
fn check(name: &str, lab: &Lab, covering: &[&str]) {
    let ws = lab.ws();
    let index = ws.join(".git/index");
    let start = std::fs::read(&index).unwrap();
    let copy = lab.lab.path().join("plain-index");
    let mut runs = vec![(json!({ "all": true }), None), (json!({ "paths": ["."] }), Some("."))];
    runs.extend(covering.iter().map(|p| (json!({ "paths": [p] }), Some(*p))));
    for (params, spec) in runs {
        std::fs::write(&index, &start).unwrap();
        for (inner, mark) in &lab.traps {
            arm(inner, mark);
        }
        let answer: Value = handler(&mut plugin(&lab.lab), "stage", params.clone()).unwrap();
        for (inner, mark) in &lab.traps {
            assert!(!mark.exists(), "{name}, {params}: staging ran a program of {}", inner.display());
        }
        let ours = state(&ws, None);
        std::fs::write(&copy, &start).unwrap();
        let mut args = vec!["add", "--all"];
        args.extend(spec.iter().flat_map(|p| ["--", *p]));
        let plain = git(&ws, Some(&copy), &args);
        let theirs = state(&ws, Some(&copy));
        if plain.status.success() {
            assert_eq!(answer["ok"], true, "{name}, {params}: plain git staged it: {answer}");
        } else {
            eprintln!("{name}, {spec:?}: plain git refused: {}", String::from_utf8_lossy(&plain.stderr).trim());
            assert_eq!(answer["ok"], false, "{name}, {params}: plain git refused it, the plugin said it staged it");
        }
        assert_eq!(ours.0, theirs.0, "{name}, {params}: the index differs from plain git's ({answer})");
        assert_eq!(ours.1, theirs.1, "{name}, {params}: what is left unstaged differs from plain git's");
        if !theirs.1.is_empty() {
            eprintln!("{name}, {spec:?}: plain git leaves unstaged: {}", theirs.1.trim().replace('\n', "; "));
        }
    }
}

/// Builds a lab, lets `build` commit a state and change it, then [`check`]s it; a case that needs
/// symlinks is skipped, with a line saying so, where the system refuses them.
fn case(name: &str, links: bool, covering: &[&str], build: impl FnOnce(&mut Lab)) {
    if links && !symlinks() {
        eprintln!("skipped {name}: this system refuses symlinks");
        return;
    }
    let mut lab = Lab::new();
    build(&mut lab);
    check(name, &lab, covering);
}

#[test]
fn a_folder_or_file_replaced_by_a_symlink_stages_as_plain_git_does() {
    for (name, target) in [("folder to symlink", "../outside"), ("folder to dangling symlink", "nowhere")] {
        case(name, true, &[], |lab| {
            std::fs::create_dir_all(lab.lab.path().join("outside")).unwrap();
            lab.file("x/f", "f\n");
            lab.commit("x");
            lab.remove("x");
            lab.link("x", target, true);
        });
    }
    // Where the symlink leads, a file or a folder has the name of the tracked file: that one is
    // gone all the same, and `status` does not list the ignored symlink.
    for (name, kept) in [("folder to ignored symlink, a file there", "kept/f"), ("folder to ignored symlink, a folder there", "kept/f/g")] {
        case(name, true, &[], |lab| {
            lab.file("x/f", "f\n");
            lab.commit("x");
            lab.file(".gitignore", "x\n");
            lab.commit("ignore x");
            lab.remove("x");
            lab.file(kept, "kept\n");
            lab.link("x", "kept", true);
        });
    }
    case("file to symlink", true, &[], |lab| {
        lab.file("x", "x\n");
        lab.commit("x");
        lab.remove("x");
        lab.link("x", "a.txt", false);
    });
}

#[test]
fn a_symlink_replaced_by_a_file_a_folder_or_a_repository_stages_as_plain_git_does() {
    let cases: [(&str, Change); 3] = [
        ("symlink to file", |lab| lab.file("x", "file\n")),
        ("symlink to folder", |lab| lab.file("x/f", "f\n")),
        ("symlink to nested repository", |lab| lab.repo_at("x", true)),
    ];
    for (name, change) in cases {
        case(name, true, &[], |lab| {
            lab.link("x", "a.txt", false);
            lab.commit("x");
            lab.remove("x");
            change(lab);
        });
    }
}

#[test]
fn a_file_replaced_by_a_nested_repository_records_its_commit() {
    case("file to nested repository", false, &[], |lab| {
        lab.file("x", "x\n");
        lab.commit("x");
        lab.remove("x");
        lab.repo_at("x", true);
    });
    case("file to folder holding a nested repository", false, &[], |lab| {
        lab.file("x", "x\n");
        lab.commit("x");
        lab.remove("x");
        lab.repo_at("x/inner", true);
        lab.file("x/k.txt", "k\n");
    });
}

#[test]
fn a_folder_of_tracked_files_replaced_by_a_nested_repository_stages_as_plain_git_does() {
    // The repository's own files have the name of a tracked one, or not.
    for (name, tracked) in [("folder to repository, same name", "x/f.txt"), ("folder to repository, other names", "x/h.txt")] {
        case(name, false, &[], |lab| {
            // Not the size of the repository's `f.txt`, so the change never hangs on file times.
            lab.file(tracked, "tracked\n");
            lab.file("x/g.txt", "g\n");
            lab.commit("x");
            lab.remove("x");
            lab.repo_at("x", true);
        });
    }
}

#[test]
fn a_nested_repository_replaced_or_gone_stages_as_plain_git_does() {
    let cases: [(&str, bool, Change); 5] = [
        ("repository to file", false, |lab| lab.file("n", "file\n")),
        ("repository to symlink", true, |lab| lab.link("n", "a.txt", false)),
        ("repository to plain folder", false, |lab| lab.file("n/f.txt", "plain\n")),
        ("repository to another repository", false, |lab| lab.repo_at("n", true)),
        ("repository gone", false, |_| {}),
    ];
    for (name, links, change) in cases {
        case(name, links, &["n"], |lab| {
            lab.gitlink("n");
            lab.remove("n");
            change(lab);
        });
    }
}

#[test]
fn a_folder_holding_a_nested_repository_replaced_stages_as_plain_git_does() {
    let cases: [(&str, bool, Change); 3] = [
        ("folder of a gitlink to file", false, |lab| lab.file("lib", "file\n")),
        ("folder of a gitlink to symlink", true, |lab| lab.link("lib", "a.txt", false)),
        ("folder of a gitlink to nested repository", false, |lab| lab.repo_at("lib", true)),
    ];
    for (name, links, change) in cases {
        case(name, links, &["lib"], |lab| {
            lab.gitlink("lib/m");
            lab.file("lib/k.txt", "k\n");
            lab.commit("lib");
            lab.remove("lib");
            change(lab);
        });
    }
}

#[test]
fn what_is_outside_a_sparse_checkout_is_left_as_plain_git_leaves_it() {
    let cases: [(&str, Change); 2] = [
        ("deleted outside a sparse checkout", |lab| lab.remove("outside/f")),
        ("changed outside a sparse checkout", |lab| lab.file("outside/f", "changed again\n")),
    ];
    for (name, change) in cases {
        case(name, false, &[], |lab| {
            let ws = lab.ws();
            lab.file("inside/f", "f\n");
            lab.file("outside/f", "f\n");
            lab.commit("both");
            // Edited, so git keeps it in the working folder when the checkout leaves it out.
            lab.file("outside/f", "edited\n");
            sh(&ws, &["sparse-checkout", "set", "--cone", "--skip-checks", "inside", "sub"]);
            assert!(ws.join("outside/f").exists(), "{name}: the test needs a file kept outside the sparse checkout");
            change(lab);
            lab.file("inside/f", "inside changed\n");
            // Staged after `git add`, so what it leaves out does not stop the runs after it.
            sh(&ws.join("sub"), &["commit", "-q", "--allow-empty", "-m", "Moved"]);
        });
    }
}

#[test]
fn a_nested_repository_with_no_commit_in_place_of_a_file_is_no_success() {
    case("file to repository with no commit", false, &[], |lab| {
        lab.file("x", "x\n");
        lab.commit("x");
        lab.remove("x");
        lab.repo_at("x", false);
    });
}

#[test]
fn a_changed_file_named_like_a_pattern_does_not_reach_the_nested_repository() {
    // `[s]ub` names a file, and as a pattern would also match the gitlink `sub`.
    case("file named like a pattern", false, &[], |lab| {
        lab.file("[s]ub", "one\n");
        lab.commit("pattern");
        lab.file("[s]ub", "changed\n");
    });
}

#[test]
fn a_conflicted_file_deleted_or_whose_folder_became_a_file_stages_as_plain_git_does() {
    let cases: [(&str, &str, Change); 2] = [
        ("conflicted file deleted", "c.txt", |lab| lab.remove("c.txt")),
        ("conflicted file's folder to file", "d/c.txt", |lab| {
            lab.remove("d");
            lab.file("d", "file\n");
        }),
    ];
    for (name, at, change) in cases {
        case(name, false, &[], |lab| {
            let ws = lab.ws();
            lab.file(at, "base\n");
            lab.commit("base");
            sh(&ws, &["switch", "-q", "-c", "other"]);
            lab.file(at, "theirs\n");
            lab.commit("theirs");
            sh(&ws, &["switch", "-q", "main"]);
            lab.file(at, "ours\n");
            lab.commit("ours");
            sh_any(&ws, &["merge", "other"]);
            assert!(sh(&ws, &["ls-files", "--unmerged"]).contains(at), "{name}: the test needs a conflict");
            change(lab);
        });
    }
}
