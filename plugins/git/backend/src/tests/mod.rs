//! The backend's tests, natively: the parsers on git's real output formats, and the tools through
//! the protocol against real temporary repositories, with a host that runs the `git` on PATH the
//! way the runner does (`/workspace` and `/data` mapped to temporary folders, `${workspace}` and
//! `${data}` replaced in the arguments, a clean environment with its own home).

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod activity_tests;
mod auto_merge_tests;
mod branch_tests;
mod compare_tests;
mod config_tests;
mod deadline_tests;
mod decoration_tests;
mod edit_tests;
mod event_tests;
mod explore_tests;
mod fastforward_tests;
mod finish_pr_meta_tests;
mod finish_pr_tests;
mod finish_tests;
mod fold_glob_tests;
mod github_api;
mod gutter_tests;
mod handler_tests;
mod hostile_tests;
mod linechange_tests;
mod merge_tests;
mod nested_repo_tests;
mod nested_stage_tests;
mod observe_turns_tests;
mod parse_tests;
mod paths_tests;
mod pr_meta_tests;
mod pr_states_tests;
mod pr_turns_tests;
mod pull_request_remote_tests;
mod pull_request_tests;
mod pull_tests;
mod pulls_tests;
mod push_tests;
mod repo_tests;
mod repo_tests_more;
mod review_ahead_tests;
mod review_commit_tests;
mod review_fold_tests;
mod review_list_tests;
mod review_pull_base_tests;
mod review_started_tests;
mod review_tests;
mod review_worktree_tests;
mod shallow_tests;
mod show_exact_tests;
mod show_tests;
mod show_tool_tests;
mod sweep_tests;
mod switch_tests;
mod viewed_tests;
mod worktree_tests;
mod worktree_title_tests;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use crate::host::{Host, Run, RunError, RunOutput};
use crate::plugin::GitPlugin;

/// The plugin behind the protocol, as a test talks to it.
pub type Rig = Server<GitPlugin>;

/// The system's temp folder under its long name. A CI runner's is an 8.3 short name
/// (`C:\Users\RUNNER~1\...`) that git never prints back, so every repository made there would
/// seem outside its workspace. `canonicalize` gives Windows' verbatim form (`\\?\C:\...`),
/// which git does not print either: the prefix goes.
fn temp_root() -> PathBuf {
    let tmp = std::env::temp_dir();
    let long = std::fs::canonicalize(&tmp).unwrap_or(tmp);
    match long.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(plain) if !plain.starts_with("UNC") => PathBuf::from(plain),
        _ => long,
    }
}

/// A new empty folder under the system's temp folder, removed when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let dir = temp_root().join(format!("papote-git-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("ws")).unwrap();
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::create_dir_all(dir.join("home")).unwrap();
        Self(dir)
    }

    pub fn ws(&self) -> PathBuf {
        self.0.join("ws")
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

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
/// shell by itself, as it does behind the launcher (it puts `sh` and its tools on PATH): a test of
/// a hook that must not run would else pass for the wrong reason. None: the tests run plain `git`.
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

/// Runs git as the runner would: `/workspace` and `/data` are the lab's folders.
pub struct NativeHost {
    workspace: PathBuf,
    data: PathBuf,
    home: PathBuf,
    /// When set, every run answers this instead (git missing, not granted).
    pub refuse: Option<RunError>,
    /// When set, a run with this argument keeps only that many bytes of its output and says the
    /// rest was dropped, as the runner does past its cap.
    pub cut: Option<(&'static str, usize)>,
}

impl NativeHost {
    pub fn new(lab: &TempDir) -> Self {
        Self { workspace: lab.ws(), data: lab.path().join("data"), home: lab.path().join("home"), refuse: None, cut: None }
    }

    /// Points `/workspace` elsewhere (a folder inside another repository).
    pub fn set_workspace(&mut self, folder: PathBuf) {
        self.workspace = folder;
    }

    fn map(&self, path: &str) -> Option<PathBuf> {
        let (root, rest) = if let Some(rest) = path.strip_prefix("/workspace") {
            (&self.workspace, rest)
        } else if let Some(rest) = path.strip_prefix("/data") {
            (&self.data, rest)
        } else {
            return None;
        };
        if !(rest.is_empty() || rest.starts_with('/')) {
            return None;
        }
        Some(rest.split('/').filter(|s| !s.is_empty()).fold(root.clone(), |p, s| p.join(s)))
    }
}

impl Host for NativeHost {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        if let Some(refusal) = &self.refuse {
            return Err(refusal.clone());
        }
        let cwd = self.map(run.cwd).ok_or_else(|| RunError::CwdRefused(run.cwd.to_owned()))?;
        let workspace = self.workspace.display().to_string();
        let data = self.data.display().to_string();
        let args: Vec<String> = run.args.iter().map(|a| a.replace("${workspace}", &workspace).replace("${data}", &data)).collect();
        let mut command = git_command();
        // A null stdin when there is nothing to write, so git never waits on one left open.
        let stdin = if run.stdin.is_some() { Stdio::piped() } else { Stdio::null() };
        command.args(&args).current_dir(cwd).env_clear().stdin(stdin).stdout(Stdio::piped()).stderr(Stdio::piped());
        // `SystemDrive` too: without it a Windows program may make a `%SystemDrive%` folder in its cwd.
        for key in ["PATH", "SystemRoot", "SystemDrive", "windir"] {
            if let Ok(value) = std::env::var(key) {
                command.env(key, value);
            }
        }
        command.env("HOME", &self.home).env("USERPROFILE", &self.home).env("GIT_CONFIG_NOSYSTEM", "1");
        for (key, value) in run.env {
            command.env(key, value);
        }
        let mut child = command.spawn().map_err(|e| RunError::Failed(e.to_string()))?;
        if let Some(bytes) = run.stdin {
            use std::io::Write;
            // Written, then closed as the handle goes out of scope.
            child.stdin.take().unwrap().write_all(bytes).unwrap();
        }
        let mut out = child.wait_with_output().map_err(|e| RunError::Failed(e.to_string()))?;
        let keep = self.cut.filter(|(flag, keep)| args.iter().any(|a| a == flag) && out.stdout.len() > *keep).map(|(_, keep)| keep);
        let dropped = keep.map_or(0, |keep| (out.stdout.len() - keep) as u64);
        out.stdout.truncate(keep.unwrap_or(usize::MAX));
        Ok(RunOutput { exit_code: out.status.code(), timed_out: false, stdout: out.stdout, stderr: out.stderr, dropped })
    }

    fn file_size(&self, path: &str) -> Option<u64> {
        std::fs::metadata(self.map(path)?).ok().filter(|m| m.is_file()).map(|m| m.len())
    }

    fn exists(&self, path: &str) -> bool {
        self.map(path).is_some_and(|p| p.exists())
    }

    fn is_link(&self, path: &str) -> bool {
        self.map(path).is_some_and(|p| p.is_symlink())
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        std::fs::read(self.map(path)?).ok()
    }

    fn modified(&self, path: &str) -> Option<u64> {
        let time = std::fs::metadata(self.map(path)?).ok()?.modified().ok()?;
        u64::try_from(time.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis()).ok()
    }

    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        crate::host::write_file(&self.map(path).ok_or("outside the workspace")?, bytes)
    }

    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        crate::host::put_file(&self.map(path).ok_or("outside the workspace")?, bytes)
    }

    fn remove_tree(&self, path: &str) -> Result<(), crate::sweep::Stuck> {
        let mapped = self.map(path).ok_or_else(|| crate::sweep::Stuck::Failed(String::new(), "outside the workspace".to_owned()))?;
        crate::sweep::remove_tree(&mapped)
    }

    fn links(&self, path: &str) -> Result<Vec<String>, crate::sweep::Stuck> {
        let mapped = self.map(path).ok_or_else(|| crate::sweep::Stuck::Failed(String::new(), "outside the workspace".to_owned()))?;
        crate::sweep::links(&mapped)
    }

    fn remove_links(&self, path: &str, names: &[String]) -> Result<(), crate::sweep::Stuck> {
        let mapped = self.map(path).ok_or_else(|| crate::sweep::Stuck::Failed(String::new(), "outside the workspace".to_owned()))?;
        crate::sweep::remove_links(&mapped, names)
    }

    fn event(&mut self, event: &papote_plugin_sdk::events::Event) {
        EVENTS.with_borrow_mut(|events| events.push(event.params().expect("a test's event is well formed")));
    }
}

thread_local! {
    /// The Activity events the plugin reported on this test's thread, as the core's request takes
    /// them (`kind`, `summary`, `target`, `data`, `conversation`).
    static EVENTS: std::cell::RefCell<Vec<Value>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Takes the events reported so far on this thread.
pub fn events() -> Vec<Value> {
    EVENTS.with_borrow_mut(std::mem::take)
}

/// Runs git in `dir` for the test's own setup, with an identity and no global config.
pub fn sh(dir: &Path, args: &[&str]) -> String {
    let home = dir.ancestors().find(|p| p.join("home").is_dir()).map(|p| p.join("home")).unwrap_or_else(std::env::temp_dir);
    let out = git_command()
        .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_DATE", "2026-11-20T10:00:00+01:00")
        .env("GIT_COMMITTER_DATE", "2026-11-20T10:00:00+01:00")
        .output()
        .expect("git is on PATH");
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

pub fn write(dir: &Path, path: &str, text: &str) {
    let file = dir.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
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

/// A lab whose workspace is a repository with one commit of `a.txt`. Git makes that repository
/// once per test process (init, config, add, commit); each lab gets its own copy of its files, then
/// one git run reads the copies' times into the index, which `git add` had left up to date.
pub fn repo() -> TempDir {
    static FIRST: OnceLock<Vec<Entry>> = OnceLock::new();
    let first = FIRST.get_or_init(|| {
        let lab = TempDir::new();
        let ws = lab.ws();
        sh(&ws, &["init", "-q"]);
        sh(&ws, &["config", "core.autocrlf", "false"]);
        write(&ws, "a.txt", "one\ntwo\nthree\n");
        sh(&ws, &["add", "a.txt"]);
        sh(&ws, &["commit", "-q", "-m", "First"]);
        let mut entries = Vec::new();
        snapshot(&ws, &ws, &mut entries);
        entries
    });
    let lab = TempDir::new();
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
    sh(&ws, &["update-index", "-q", "--refresh"]);
    lab
}

pub fn plugin(lab: &TempDir) -> Rig {
    Server::new(GitPlugin::new(Box::new(NativeHost::new(lab))))
}

/// Calls a tool through the protocol; answers its parsed JSON, or Err with an error's text.
pub fn call(plugin: &mut Rig, name: &str, arguments: Value) -> Result<Value, String> {
    call_meta(plugin, name, arguments, json!({}))
}

pub fn call_meta(plugin: &mut Rig, name: &str, arguments: Value, meta: Value) -> Result<Value, String> {
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments, "_meta": meta } });
    let answer: Value = serde_json::from_str(&plugin.handle(&message.to_string()).unwrap()).unwrap();
    let result = &answer["result"];
    let text = result["content"][0]["text"].as_str().unwrap().to_owned();
    if result["isError"] == json!(true) { Err(text) } else { Ok(serde_json::from_str(&text).unwrap()) }
}

/// Calls a handler; its result, or Err with the error's message.
pub fn handler(p: &mut Rig, method: &str, params: Value) -> Result<Value, String> {
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let answer: Value = serde_json::from_str(&p.handle(&message.to_string()).unwrap()).unwrap();
    match answer.get("result") {
        Some(result) => Ok(result.clone()),
        None => Err(answer["error"]["message"].as_str().unwrap().to_owned()),
    }
}
