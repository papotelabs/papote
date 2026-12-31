//! The git the tests run and the repository each starts from, so that a run of the suite starts
//! few processes: the real git rather than Git for Windows' launcher, and a first commit made once
//! per test process, then copied.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use super::{Lab, sh, write};

/// A command of the git the tests run: the `git` on PATH, but on Windows the program behind it.
/// There, `git` is Git for Windows' launcher (`cmd\git.exe`), which starts the real one
/// (`mingw64\bin\git.exe`) as a second process each time: half the processes of a run. The real
/// one is found once per test process and started directly.
pub fn git_command() -> Command {
    static GIT: OnceLock<PathBuf> = OnceLock::new();
    Command::new(GIT.get_or_init(|| real_git().unwrap_or_else(|| PathBuf::from("git"))))
}

/// The real git behind the launcher: the launcher says where git's programs are
/// (`<root>/libexec/git-core`), and the real one is `<root>/bin/git.exe`. Kept only when it runs a
/// shell by itself, as it does behind the launcher (it puts `sh` and its tools on PATH): what a
/// repository's config or hooks would run must stay able to run. None: the tests run plain `git`.
#[cfg(windows)]
fn real_git() -> Option<PathBuf> {
    let out = Command::new("git").arg("--exec-path").output().ok().filter(|out| out.status.success())?;
    let programs = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let real = programs.parent()?.parent()?.join("bin").join("git.exe");
    let shell = Command::new(&real).args(["-c", "alias.papote-shell=!echo shell", "papote-shell"]).output().ok()?;
    shell.stdout.starts_with(b"shell").then_some(real)
}

#[cfg(not(windows))]
fn real_git() -> Option<PathBuf> {
    None
}

/// A file or a folder of a repository, by its path from the workspace: a file's bytes and
/// permissions (git's objects are read-only), nothing for a folder.
type Entry = (PathBuf, Option<(Vec<u8>, std::fs::Permissions)>);

/// Lists `dir` of the workspace `ws` into `entries`, a folder before what it holds.
fn snapshot(ws: &Path, dir: &Path, entries: &mut Vec<Entry>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let inside = path.strip_prefix(ws).unwrap().to_owned();
        if path.is_dir() {
            entries.push((inside, None));
            snapshot(ws, &path, entries);
        } else {
            entries.push((inside, Some((std::fs::read(&path).unwrap(), std::fs::metadata(&path).unwrap().permissions()))));
        }
    }
}

/// A lab whose workspace is a repository with one commit of `README.md`. Git makes that repository
/// once per test process (init, add, commit); each lab gets its own copy of its files, then one git
/// run reads the copies' times into the index, which `git add` had left up to date.
pub fn repo() -> Lab {
    static FIRST: OnceLock<Vec<Entry>> = OnceLock::new();
    let first = FIRST.get_or_init(|| {
        let lab = Lab::new();
        sh(&lab, &["init", "-q"]);
        write(&lab, "README.md", "hello\n");
        sh(&lab, &["add", "README.md"]);
        // No automatic maintenance: with a recent git (2.56 on CI) the commit ends while the
        // `git maintenance run --auto --detach` it started may still hold
        // `.git/objects/maintenance.lock`, which the snapshot below would list and then not find.
        sh(&lab, &["-c", "maintenance.auto=false", "commit", "-q", "-m", "First"]);
        let mut entries = Vec::new();
        snapshot(&lab.ws(), &lab.ws(), &mut entries);
        entries
    });
    let lab = Lab::new();
    let ws = lab.ws();
    for (inside, file) in first {
        let path = ws.join(inside);
        match file {
            Some((bytes, permissions)) => {
                std::fs::write(&path, bytes).unwrap();
                std::fs::set_permissions(&path, permissions.clone()).unwrap();
            }
            None => std::fs::create_dir(&path).unwrap(),
        }
    }
    sh(&lab, &["update-index", "-q", "--refresh"]);
    lab
}
