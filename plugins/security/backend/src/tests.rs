//! The backend's tests, natively: the tools through the protocol against real temporary
//! repositories, with a host that runs the `git` on PATH the way the runner does (`/workspace` and
//! `/data` mapped to temporary folders, `${workspace}` and `${data}` replaced in the arguments, a clean
//! environment with its own home). Tokens are put together here, so this file holds none.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU32, Ordering};

mod activity;
mod allow;
mod docker;
mod fixture;
mod hardening;
mod hostile;
mod inspection;
mod limits;
mod moved;
mod paging;
mod panel;
mod tab;

use papote_plugin_sdk::Server;
use serde_json::{Value, json};

use crate::host::{Ended, Host, Run, RunError, RunOutput, Spawn};
use crate::leaks::{credential_file, has_credentials};
use crate::literals::in_file;
use crate::plugin::SecurityPlugin;
use crate::report::fingerprint;
use crate::scanner::Scanner;
use crate::shapes;
use crate::tools;
use fixture::{git_command, repo};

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

struct Lab(PathBuf);

impl Lab {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::SeqCst);
        let dir = temp_root().join(format!("papote-security-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for sub in ["ws", "data", "home"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        Self(dir)
    }

    fn ws(&self) -> PathBuf {
        self.0.join("ws")
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct NativeHost {
    workspace: PathBuf,
    data: PathBuf,
    home: PathBuf,
    /// Scanner programs, faked: what each prints when it ends; `None`, it never ends.
    fakes: std::collections::HashMap<String, Option<Ended>>,
    /// Every program started, for a test to read.
    spawned: std::rc::Rc<std::cell::RefCell<Vec<Spawn>>>,
    /// Every probe run (`<program> --version`) and every git command's arguments, for a test to read.
    runs: Runs,
    children: std::collections::HashMap<u64, Option<Ended>>,
    /// The Docker plugin, faked: what the slot `security.container` answers.
    docker: Docker,
}

type Docker = std::rc::Rc<std::cell::RefCell<docker::FakeDocker>>;

/// What a host ran: the probes, and each git command's arguments.
#[derive(Default)]
struct Ran {
    probes: Vec<Spawn>,
    gits: Vec<Vec<String>>,
}

type Runs = std::rc::Rc<std::cell::RefCell<Ran>>;

impl Ran {
    /// Whether a git command named `command` ran: the first argument after the `-c` pairs and the
    /// other options (`--no-pager`).
    fn git_ran(&self, command: &str) -> bool {
        self.gits.iter().any(|args| {
            let mut rest = args.iter().map(String::as_str);
            while let Some(arg) = rest.next() {
                match arg {
                    "-c" => {
                        rest.next();
                    }
                    option if option.starts_with('-') => {}
                    found => return found == command,
                }
            }
            false
        })
    }
}

impl NativeHost {
    fn map(&self, path: &str) -> Option<PathBuf> {
        let (root, rest) = if let Some(rest) = path.strip_prefix("/workspace") {
            (&self.workspace, rest)
        } else if let Some(rest) = path.strip_prefix("/data") {
            (&self.data, rest)
        } else {
            return None;
        };
        Some(rest.split('/').filter(|s| !s.is_empty()).fold(root.clone(), |p, s| p.join(s)))
    }
}

impl NativeHost {
    fn fake(&self, spawn: &Spawn) -> Option<&Option<Ended>> {
        let first = spawn.args.first().map(String::as_str).unwrap_or_default();
        self.fakes.get(&format!("{} {first}", spawn.program)).or_else(|| self.fakes.get(&spawn.program))
    }
}

impl Host for NativeHost {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        let cwd = self.map(run.cwd).ok_or_else(|| RunError::CwdRefused(run.cwd.to_owned()))?;
        let workspace = self.workspace.display().to_string();
        let data = self.data.display().to_string();
        let args: Vec<String> = run.args.iter().map(|a| a.replace("${workspace}", &workspace).replace("${data}", &data)).collect();
        self.runs.borrow_mut().gits.push(args.clone());
        let mut command = git_command();
        command
            .args(&args)
            .current_dir(cwd)
            .env_clear()
            .stdin(if run.stdin.is_some() { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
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
            // A writer thread, so a large list cannot fill the pipe while git fills stdout.
            let mut pipe = child.stdin.take().unwrap();
            let bytes = bytes.to_vec();
            std::thread::spawn(move || {
                let _ = pipe.write_all(&bytes);
            });
        }
        let out = child.wait_with_output().map_err(|e| RunError::Failed(e.to_string()))?;
        Ok(RunOutput { exit_code: out.status.code(), timed_out: false, stdout: out.stdout, stderr: out.stderr, dropped: 0 })
    }

    fn root(&self) -> PathBuf {
        self.workspace.clone()
    }

    fn data(&self) -> PathBuf {
        self.data.clone()
    }

    /// A probe: the fake for `<program> <first argument>`, else for the program. A program that
    /// hangs when spawned (`None`) still answers its version.
    fn run(&mut self, spawn: &Spawn) -> Result<Ended, RunError> {
        self.runs.borrow_mut().probes.push(spawn.clone());
        match self.fake(spawn) {
            Some(Some(ended)) => Ok(ended.clone()),
            Some(None) => Ok(Ended { exit_code: Some(0), ..Ended::default() }),
            None => Err(RunError::NotGranted(spawn.program.clone())),
        }
    }

    fn spawn(&mut self, spawn: &Spawn) -> Result<u64, RunError> {
        let Some(fake) = self.fake(spawn).cloned() else {
            return Err(RunError::ProgramMissing(spawn.program.clone()));
        };
        self.spawned.borrow_mut().push(spawn.clone());
        let handle = self.children.len() as u64 + 1;
        self.children.insert(handle, fake);
        Ok(handle)
    }

    fn poll(&mut self, handle: u64) -> Option<Ended> {
        match self.children.get(&handle) {
            Some(Some(ended)) => Some(ended.clone()),
            Some(None) => None,
            None => Some(Ended { killed: true, ..Ended::default() }),
        }
    }

    fn kill(&mut self, handle: u64) {
        self.children.insert(handle, Some(Ended { killed: true, ..Ended::default() }));
    }

    fn container(&mut self, args: Value) -> Result<Value, String> {
        self.docker.borrow_mut().call(&args)
    }
}

fn sh(lab: &Lab, args: &[&str]) {
    let home = lab.0.join("home");
    let out = git_command()
        .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(lab.ws())
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git is on PATH");
    assert!(out.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&out.stderr));
}

fn write(lab: &Lab, path: &str, text: &str) {
    let file = lab.ws().join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

fn commit_all(lab: &Lab) {
    sh(lab, &["add", "-A"]);
    sh(lab, &["commit", "-q", "-m", "More"]);
}

fn plugin(lab: &Lab) -> Server<SecurityPlugin> {
    plugin_with_budget(lab, crate::history::BUDGET)
}

/// A plugin whose `scan` reads the history for `budget` at most; a new one is also what a
/// restarted component is: it starts from the state on disk.
fn plugin_with_budget(lab: &Lab, budget: std::time::Duration) -> Server<SecurityPlugin> {
    let mut plugin = SecurityPlugin::new(Box::new(native(lab, &[])));
    plugin.checks.history.budget = budget;
    Server::new(plugin)
}

fn native(lab: &Lab, fakes: &[(&str, Option<Ended>)]) -> NativeHost {
    NativeHost {
        workspace: lab.ws(),
        data: lab.0.join("data"),
        home: lab.0.join("home"),
        fakes: fakes.iter().map(|(program, ended)| ((*program).to_owned(), ended.clone())).collect(),
        spawned: Default::default(),
        runs: Default::default(),
        children: Default::default(),
        docker: std::rc::Rc::new(std::cell::RefCell::new(docker::FakeDocker::absent())),
    }
}

type Spawned = std::rc::Rc<std::cell::RefCell<Vec<Spawn>>>;

/// A plugin with `settings` and faked scanner programs; also answers the list of programs started.
/// The Docker plugin is not added to its workspace.
fn plugin_with(lab: &Lab, settings: Value, fakes: &[(&str, Option<Ended>)]) -> (Server<SecurityPlugin>, Spawned) {
    let (plugin, spawned, _) = plugin_docker(lab, settings, fakes, docker::FakeDocker::absent());
    (plugin, spawned)
}

/// A plugin as `plugin_with`; also answers what its host ran (probes, git commands).
fn plugin_runs(lab: &Lab, settings: Value, fakes: &[(&str, Option<Ended>)]) -> (Server<SecurityPlugin>, Spawned, Runs) {
    let host = native(lab, fakes);
    let (spawned, runs) = (host.spawned.clone(), host.runs.clone());
    let mut plugin = SecurityPlugin::new(Box::new(host));
    plugin.settings = settings;
    (Server::new(plugin), spawned, runs)
}

/// A plugin as `plugin_with`, with a fake Docker plugin; also answers it, to read what it was asked.
fn plugin_docker(lab: &Lab, settings: Value, fakes: &[(&str, Option<Ended>)], docker: docker::FakeDocker) -> (Server<SecurityPlugin>, Spawned, Docker) {
    let mut host = native(lab, fakes);
    host.docker = std::rc::Rc::new(std::cell::RefCell::new(docker));
    let (spawned, docker) = (host.spawned.clone(), host.docker.clone());
    let mut plugin = SecurityPlugin::new(Box::new(host));
    plugin.settings = settings;
    (Server::new(plugin), spawned, docker)
}

fn tick(plugin: &mut Server<SecurityPlugin>) {
    let message = json!({ "jsonrpc": "2.0", "method": "papote/timer", "params": { "id": "jobs" } });
    assert!(plugin.handle(&message.to_string()).is_none());
}

fn printed(stdout: &str) -> Option<Ended> {
    Some(Ended { exit_code: Some(0), stdout: stdout.as_bytes().to_vec(), ..Ended::default() })
}

/// Gitleaks's SARIF for one secret in `uri`.
fn leak_sarif(value: &str, uri: &str) -> String {
    format!(
        r#"{{"version":"2.1.0","runs":[{{"tool":{{"driver":{{"name":"gitleaks","rules":[]}}}},"results":[{{"ruleId":"github-pat","locations":[{{"physicalLocation":{{"artifactLocation":{{"uri":"{uri}"}},"region":{{"startLine":1,"snippet":{{"text":"{value}"}}}}}}}}],"partialFingerprints":{{"commitSha":"bb213ce978e9748ca8466aa1ee6797db940b56c3"}}}}]}}]}}"#
    )
}

fn scan_state<'a>(answer: &'a Value, id: &str) -> &'a Value {
    answer["scans"].as_array().unwrap().iter().find(|s| s["id"] == id).unwrap()
}

/// Calls a tool through the protocol; its parsed JSON, or Err with the error's text.
fn call(plugin: &mut Server<SecurityPlugin>, name: &str, arguments: Value) -> Result<Value, String> {
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": arguments } });
    let answer: Value = serde_json::from_str(&plugin.handle(&message.to_string()).unwrap()).unwrap();
    let result = &answer["result"];
    let text = result["content"][0]["text"].as_str().unwrap().to_owned();
    if result["isError"] == json!(true) { Err(text) } else { Ok(serde_json::from_str(&text).unwrap()) }
}

fn github_token() -> String {
    format!("github_pat_{}", "A1".repeat(40))
}

/// `(kind, path, line)` of each finding.
fn kinds(answer: &Value) -> Vec<(String, String, Option<u64>)> {
    answer["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| (f["kind"].as_str().unwrap().to_owned(), f["path"].as_str().unwrap().to_owned(), f["line"].as_u64()))
        .collect()
}

#[test]
fn the_tools_are_the_eight_the_agent_and_the_guide_name() {
    let names: Vec<String> = tools::tools().as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect();
    assert_eq!(names, tools::NAMES);
    for tool in tools::tools().as_array().unwrap() {
        assert_eq!(tool["inputSchema"]["additionalProperties"], json!(false), "{}", tool["name"]);
    }
}

#[test]
fn scanner_ids_match_the_manifest_settings() {
    let manifest: Value = serde_json::from_str(include_str!("../../plugin.json")).unwrap();
    for scanner in Scanner::ALL {
        assert_eq!(Scanner::from_id(scanner.id()), Some(scanner));
        assert_eq!(manifest["settings"][scanner.id()]["type"], "boolean", "{}", scanner.id());
        assert_eq!(manifest["settings"][scanner.timeout_key()]["default"], 20, "{}", scanner.timeout_key());
    }
    let mut declared: Vec<&str> = manifest["tools"].as_object().unwrap().keys().map(String::as_str).collect();
    let mut names = tools::NAMES.to_vec();
    declared.sort_unstable();
    names.sort_unstable();
    assert_eq!(declared, names);
}

#[test]
fn ids_are_the_first_16_hex_digits_of_a_sha256() {
    use sha2::{Digest as _, Sha256};
    let digest: String = Sha256::digest(b"file\0.env").iter().take(8).map(|b| format!("{b:02x}")).collect();
    assert_eq!(fingerprint(&["file", ".env"]), digest);
}

#[test]
fn every_shape_compiles_and_finds_a_token() {
    assert!(shapes::count() > 20);
    let token = github_token();
    let line = format!("token: {token} # ci");
    let found = shapes::find(&line);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].what, "GitHub token");
    assert!(shapes::find("postgres://app:${DB_PASSWORD}@db:5432/app").is_empty());
    assert!(shapes::find(&format!("postgres://app:{}@localhost/app", "Zq7".repeat(4))).is_empty());
    assert_eq!(shapes::find(&format!("postgres://app:{}@db.internal/app", "Zq7".repeat(4))).len(), 1);
}

#[test]
fn credential_files_and_remote_urls_are_known() {
    assert_eq!(credential_file("api/.env.local"), Some("environment file"));
    assert_eq!(credential_file(".env.example"), None);
    assert_eq!(credential_file(".ssh/id_ed25519"), Some("SSH private key"));
    assert_eq!(credential_file("db/migrations/0001.sql"), None);
    assert_eq!(credential_file("db/prod-dump.sql"), Some("database dump"));
    assert!(has_credentials(&format!("https://ada:{}@example.com/a.git", "Zq7".repeat(3))));
    assert!(!has_credentials("https://ada@example.com/a.git"));
    assert!(!has_credentials("git@github.com:acme/app.git"));
}

#[test]
fn literals_in_build_files_are_found_and_references_are_not() {
    let compose = "services:\n  db:\n    environment:\n      POSTGRES_PASSWORD: Zq7Zq7Zq7\n      API_TOKEN: ${API_TOKEN}\n      POSTGRES_PASSWORD_FILE: /run/secrets/db\n";
    let found: Vec<_> = in_file("compose.yml", compose).into_iter().map(|i| (i.line, i.what)).collect();
    assert_eq!(found, vec![(Some(4), "POSTGRES_PASSWORD set to a literal value".to_owned())]);
    assert!(in_file("compose.yml", "  PASSWORD: Zq7Zq7Zq7 # papote:allow-secret\n")[0].accepted.is_some());
}

#[test]
fn a_clean_repository_has_no_findings_and_says_what_was_not_checked() {
    let lab = repo();
    write(&lab, ".env.example", "TOKEN=\n");
    commit_all(&lab);
    let mut p = plugin(&lab);

    let answer = call(&mut p, "scan", json!({})).unwrap();

    assert_eq!(kinds(&answer), vec![]);
    // The history was read to its end: nothing to say about it.
    assert!(!answer["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains("history")), "{}", answer["notes"]);
    assert_eq!(answer["scans"].as_array().unwrap().len(), 7);

    let without = call(&mut p, "scan", json!({ "history": false })).unwrap();
    assert!(without["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains("history was not read")));
}

fn history_findings(answer: &Value) -> Vec<&Value> {
    answer["findings"].as_array().unwrap().iter().filter(|f| f["kind"] == "history").collect()
}

fn hash_of(lab: &Lab) -> String {
    let out = git_command().args(["rev-parse", "--short", "HEAD"]).current_dir(lab.ws()).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn a_token_removed_since_is_found_in_the_history_with_the_commit_that_added_it() {
    let lab = repo();
    let token = github_token();
    write(&lab, "a.txt", &format!("{token}\n"));
    commit_all(&lab);
    let added = hash_of(&lab);
    write(&lab, "a.txt", "gone\n");
    commit_all(&lab);
    let mut p = plugin(&lab);

    let answer = call(&mut p, "scan", json!({})).unwrap();

    let found = history_findings(&answer);
    assert_eq!(found.len(), 1, "{answer}");
    assert_eq!(found[0]["path"], "a.txt");
    assert_eq!(found[0]["what"], "GitHub token");
    assert!(added.starts_with(found[0]["commit"].as_str().unwrap()) || found[0]["commit"].as_str().unwrap().starts_with(&added));
    // Neither the answer nor the state on disk holds the token.
    assert!(!answer.to_string().contains(&token));
    let state = std::fs::read_to_string(lab.ws().join(".git/papote-security/history.json")).unwrap();
    assert!(!state.contains(&token));
    assert!(state.contains(&crate::report::value_digest(&token)));
}

#[test]
fn a_token_the_files_still_hold_is_left_to_the_built_in_checks() {
    let lab = repo();
    write(&lab, "a.txt", &format!("{}\n", github_token()));
    commit_all(&lab);
    let mut p = plugin(&lab);

    let answer = call(&mut p, "scan", json!({})).unwrap();

    assert_eq!(history_findings(&answer).len(), 0);
    assert_eq!(kinds(&answer), vec![("token".to_owned(), "a.txt".to_owned(), Some(1))]);
}

#[test]
fn new_commits_are_read_without_losing_what_was_found_before() {
    let lab = repo();
    let second = format!("github_pat_{}", "B2".repeat(40));
    write(&lab, "a.txt", &format!("{}\n", github_token()));
    commit_all(&lab);
    write(&lab, "a.txt", "gone\n");
    commit_all(&lab);
    let mut p = plugin(&lab);
    let first = call(&mut p, "scan", json!({})).unwrap();
    write(&lab, "b.txt", &format!("{second}\n"));
    commit_all(&lab);
    write(&lab, "b.txt", "gone too\n");
    commit_all(&lab);

    let after = call(&mut p, "scan", json!({})).unwrap();

    assert_eq!(history_findings(&first).len(), 1);
    let paths: Vec<&str> = history_findings(&after).iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(paths, ["a.txt", "b.txt"]);
}

#[test]
fn a_long_read_goes_on_at_the_next_scan_even_after_a_restart() {
    let lab = repo();
    write(&lab, "a.txt", &format!("{}\n", github_token()));
    commit_all(&lab);
    write(&lab, "a.txt", "gone\n");
    commit_all(&lab);

    let mut out_of_time = plugin_with_budget(&lab, std::time::Duration::ZERO);
    let waiting = call(&mut out_of_time, "scan", json!({})).unwrap();
    let mut restarted = plugin(&lab);
    let after = call(&mut restarted, "scan", json!({})).unwrap();

    assert_eq!(history_findings(&waiting).len(), 0);
    assert!(waiting["notes"].to_string().contains("The history is being read in parts: 0 of 3 commits"), "{}", waiting["notes"]);
    assert_eq!(history_findings(&after).len(), 1);
    assert!(!after["notes"].to_string().contains("being read"), "{}", after["notes"]);
}

#[test]
fn a_token_added_and_removed_on_a_merged_branch_is_found() {
    let lab = repo();
    sh(&lab, &["checkout", "-q", "-b", "side"]);
    write(&lab, "a.txt", &format!("{}\n", github_token()));
    commit_all(&lab);
    sh(&lab, &["rm", "-q", "a.txt"]);
    sh(&lab, &["commit", "-q", "-m", "remove"]);
    sh(&lab, &["checkout", "-q", "main"]);
    sh(&lab, &["merge", "-q", "--no-ff", "-m", "merge", "side"]);
    sh(&lab, &["branch", "-q", "-D", "side"]);
    let mut p = plugin(&lab);

    let answer = call(&mut p, "scan", json!({})).unwrap();

    assert_eq!(history_findings(&answer).len(), 1);
}

#[test]
fn a_binary_file_is_not_read() {
    let lab = repo();
    write(&lab, "bin/tool.EXE", &format!("{}\n", github_token()));
    commit_all(&lab);
    write(&lab, "bin/tool.EXE", "gone\n");
    commit_all(&lab);
    let mut p = plugin(&lab);

    let answer = call(&mut p, "scan", json!({})).unwrap();

    assert_eq!(history_findings(&answer).len(), 0);
}

#[test]
fn a_history_finding_marked_safe_says_why() {
    let lab = repo();
    let token = github_token();
    write(&lab, "fixtures/a.txt", &format!("{token}\n"));
    commit_all(&lab);
    write(&lab, "fixtures/a.txt", "gone\n");
    commit_all(&lab);
    let mut p = plugin(&lab);
    call(&mut p, "allow", json!({ "path": "fixtures/", "reason": "test data" })).unwrap();

    let answer = call(&mut p, "scan", json!({})).unwrap();

    assert_eq!(history_findings(&answer)[0]["accepted"]["reason"], "test data");
}

#[test]
fn a_repository_without_a_commit_has_no_history() {
    let lab = Lab::new();
    sh(&lab, &["init", "-q"]);
    let mut p = plugin(&lab);

    let answer = call(&mut p, "scan", json!({})).unwrap();

    assert_eq!(kinds(&answer), vec![]);
}

#[test]
fn the_oldest_commit_that_added_a_token_is_named() {
    let token = github_token();
    let log = format!(
        "\u{1e}bbbbbbb\n\ndiff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -1 +1 @@\n-x\n+again {token}\n\u{1e}aaaaaaa\n\ndiff --git a/a.txt b/a.txt\n--- /dev/null\n+++ b/a.txt\n@@ -0,0 +1 @@\n+{token}\n"
    );

    let found = crate::history::added_tokens(&log).found;

    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1.commit.as_deref(), Some("aaaaaaa"));
}

#[test]
fn an_added_line_that_starts_with_plus_plus_is_read_as_a_line_and_a_quoted_path_is_counted() {
    let token = github_token();
    // `++ x` added prints as `+++ x`: inside a hunk it is a line, not the file's name.
    let log = format!(
        "\u{1e}aaaaaaa\n\ndiff --git a/a.txt b/a.txt\n--- /dev/null\n+++ b/a.txt\n@@ -0,0 +1,2 @@\n+++ b/forged.txt\n+{token}\n\u{1e}bbbbbbb\n\ndiff --git \"a/t\\tb.txt\" \"b/t\\tb.txt\"\n--- /dev/null\n+++ \"b/t\\tb.txt\"\n@@ -0,0 +1 @@\n+{token}\n"
    );

    let added = crate::history::added_tokens(&log);

    let paths: Vec<&str> = added.found.iter().map(|(_, issue)| issue.path.as_str()).collect();
    assert_eq!(paths, vec!["a.txt"]);
    assert_eq!(added.unreadable, 1);
}

#[test]
fn gitleaks_runs_in_the_background_and_its_secret_joins_the_plugins_own_finding() {
    let lab = repo();
    let token = github_token();
    write(&lab, "a.txt", &format!("{token}\n"));
    commit_all(&lab);
    let (mut p, spawned) = plugin_with(&lab, json!({ "gitleaks": true }), &[("gitleaks", printed(&leak_sarif(&token, "a.txt")))]);

    let started = call(&mut p, "scan", json!({ "start": ["gitleaks"] })).unwrap();
    let timers = p.outbox().take_timers();
    tick(&mut p);
    tick(&mut p);
    let after = call(&mut p, "scan", json!({})).unwrap();

    // First, that Gitleaks has not read the commit yet; then that it started.
    assert!(started["notes"][0].as_str().unwrap().contains("Gitleaks (running)"), "{}", started["notes"]);
    assert_eq!(started["notes"][1], "Gitleaks started: it runs in the background, for minutes. Call scan later to read what it found.");
    assert_eq!(scan_state(&started, "gitleaks")["state"], "running");
    assert!(!timers.is_empty(), "the jobs timer is set");
    let calls = spawned.borrow();
    assert_eq!(calls.iter().map(|s| s.args[0].as_str()).collect::<Vec<_>>(), ["git", "dir"]);
    assert!(calls[0].args.contains(&"--log-opts=--all".to_owned()));
    let state = scan_state(&after, "gitleaks");
    assert_eq!((state["state"].clone(), state["fresh"].clone()), (json!("done"), json!(true)));
    // One finding: the plugin's token, found by Gitleaks too.
    let tokens: Vec<&Value> = after["findings"].as_array().unwrap().iter().filter(|f| f["path"] == "a.txt").collect();
    assert_eq!(tokens.len(), 1, "{after}");
    assert_eq!(tokens[0]["foundBy"], json!(["plugin", "gitleaks"]));
    // Nothing kept or answered holds the secret.
    let kept = std::fs::read_to_string(lab.ws().join(".git/papote-security/results/gitleaks.json")).unwrap();
    assert!(!kept.contains(&token) && !after.to_string().contains(&token));
}

#[test]
fn gitleaks_missing_runs_in_the_scanners_image_with_the_repository_at_src() {
    let lab = repo();
    let token = github_token();
    let docker = docker::FakeDocker::ready().prints("gitleaks", printed(&leak_sarif(&token, "/src/old.txt")));
    let (mut p, spawned, fake) = plugin_docker(&lab, json!({ "gitleaks": true }), &[], docker);

    call(&mut p, "scan", json!({ "start": ["gitleaks"] })).unwrap();
    tick(&mut p);
    tick(&mut p);
    let after = call(&mut p, "scan", json!({})).unwrap();

    // Security starts no program of its own, and never `docker`: Docker's plugin adds the flags.
    assert!(spawned.borrow().is_empty());
    let fake = fake.borrow();
    let run = fake.of("run")[0];
    assert_eq!(run["tag"], json!(crate::container::tag()));
    assert_eq!(run["argv"][0], "gitleaks");
    assert!(run["argv"].as_array().unwrap().contains(&json!("/src")), "{run}");
    assert_eq!(run["network"], false);
    assert!(run["timeoutMs"].as_u64().unwrap() > 0);
    assert_eq!(scan_state(&after, "gitleaks")["via"], "docker");
    let secret = after["findings"].as_array().unwrap().iter().find(|f| f["kind"] == "secret").unwrap();
    assert_eq!((secret["path"].clone(), secret["commit"].clone()), (json!("old.txt"), json!("bb213ce")));
}

#[test]
fn gitleaks_missing_with_docker_off_is_unavailable_and_says_why() {
    let lab = repo();
    let (mut p, spawned, fake) = plugin_docker(&lab, json!({ "gitleaks": true, "docker": "never" }), &[], docker::FakeDocker::ready());

    let started = call(&mut p, "scan", json!({ "start": ["gitleaks"] })).unwrap();
    let after = call(&mut p, "scan", json!({})).unwrap();

    assert!(started["notes"][0].as_str().unwrap().contains("Gitleaks (unavailable)"), "{}", started["notes"]);
    assert!(started["notes"][1].as_str().unwrap().starts_with("Gitleaks was not started: neither gitleaks"), "{}", started["notes"]);
    assert!(spawned.borrow().is_empty());
    assert!(fake.borrow().calls.is_empty(), "Docker is not asked when the setting says never");
    let state = scan_state(&after, "gitleaks");
    assert_eq!(state["state"], "unavailable");
    assert!(state["message"].as_str().unwrap().contains("Run scanners in Docker"), "{state}");
}

#[test]
fn the_audits_run_per_lockfile_in_its_folder_and_a_missing_tool_is_a_note() {
    let lab = repo();
    write(&lab, "Cargo.lock", "# lock\n");
    write(&lab, "web/package-lock.json", "{}\n");
    commit_all(&lab);
    let cargo = r#"{"vulnerabilities":{"list":[{"advisory":{"id":"RUSTSEC-2023-0071","title":"Marvin Attack"},"package":{"name":"rsa","version":"0.9.6"},"versions":{"patched":[">=0.9.7"]}}]}}"#;
    let (mut p, spawned) = plugin_with(&lab, json!({ "dependencies": true }), &[("cargo-audit", printed(cargo))]);

    call(&mut p, "scan", json!({ "start": ["dependencies"] })).unwrap();
    tick(&mut p);
    let after = call(&mut p, "scan", json!({})).unwrap();

    assert_eq!(spawned.borrow()[0].cwd, "/workspace");
    // cargo-audit itself, never `cargo audit`, which an alias in the repository could replace.
    assert_eq!((spawned.borrow()[0].program.as_str(), spawned.borrow()[0].args[0].as_str()), ("cargo-audit", "audit"));
    let found = after["findings"].as_array().unwrap().iter().find(|f| f["kind"] == "dependency").unwrap();
    assert_eq!(found["what"], "rsa 0.9.6: Marvin Attack (RUSTSEC-2023-0071)");
    assert_eq!(found["package"]["fixedVersion"], ">=0.9.7");
    assert_eq!(found["id"], fingerprint(&["dependency", "Cargo.lock", "RUSTSEC-2023-0071", "rsa@0.9.6"]));
    assert!(after["notes"].to_string().contains("web/package-lock.json: npm is not available here"), "{}", after["notes"]);
    assert!(after["notes"].to_string().contains("Docker plugin is not added"), "{}", after["notes"]);
    assert_eq!(scan_state(&after, "dependencies")["state"], "done");
}

#[test]
fn a_job_left_by_a_stopped_plugin_is_interrupted() {
    let lab = repo();
    let (mut first, _) = plugin_with(&lab, json!({ "gitleaks": true }), &[("gitleaks", None)]);
    let running = call(&mut first, "scan", json!({ "start": ["gitleaks"] })).unwrap();
    drop(first);

    let (mut restarted, _) = plugin_with(&lab, json!({ "gitleaks": true }), &[]);
    let after = call(&mut restarted, "scan", json!({})).unwrap();

    assert_eq!(scan_state(&running, "gitleaks")["state"], "running");
    assert_eq!(scan_state(&after, "gitleaks")["state"], "interrupted");
}

/// Starts `scanner`, ticks until it ends, and answers the next scan.
fn run_scanner(p: &mut Server<SecurityPlugin>, scanner: &str) -> Value {
    call(p, "scan", json!({ "start": [scanner] })).unwrap();
    for _ in 0..6 {
        tick(p);
    }
    call(p, "scan", json!({})).unwrap()
}

fn of_kind<'a>(answer: &'a Value, kind: &str) -> Vec<&'a Value> {
    answer["findings"].as_array().unwrap().iter().filter(|f| f["kind"] == kind).collect()
}

const SEMGREP: &str = r#"{"runs":[{"tool":{"driver":{"rules":[{"id":"python.lang.security.audit.subprocess-shell-true","shortDescription":{"text":"Found 'subprocess' function 'run' with 'shell=True'. This is dangerous."},"fullDescription":{"text":"Found 'subprocess' function with 'shell=True'. Use 'shell=False' instead."},"helpUri":"https://semgrep.dev/r/x","defaultConfiguration":{"level":"error"}}]}},"results":[{"ruleId":"python.lang.security.audit.subprocess-shell-true","ruleIndex":0,"message":{"text":"Found key 'AKIAIOSFODNN7EXAMPLE' here."},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"app.py"},"region":{"startLine":3,"snippet":{"text":"subprocess.run(cmd, shell=True)"}}}}]},{"ruleId":"dockerfile.security.missing-user","message":{"text":"m"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"Dockerfile"},"region":{"startLine":1}}}]}]}]}"#;

#[test]
fn semgrep_finds_code_flaws_in_its_rules_words_never_the_matched_text() {
    let lab = repo();
    let (mut p, spawned) = plugin_with(&lab, json!({ "semgrep": true }), &[("semgrep", printed(SEMGREP))]);

    let after = run_scanner(&mut p, "semgrep");

    assert!(spawned.borrow()[0].args.contains(&"p/default".to_owned()));
    let code = of_kind(&after, "code");
    assert_eq!(code.len(), 1, "the dockerfile rule is left to Trivy: {after}");
    assert_eq!(code[0]["what"], "Found 'subprocess' function 'run' with 'shell=True'.");
    assert_eq!(code[0]["fix"], "Use 'shell=False' instead.");
    assert_eq!((code[0]["severity"].clone(), code[0]["line"].clone()), (json!("high"), json!(3)));
    assert!(!after.to_string().contains("AKIAIOSFODNN7EXAMPLE"));
}

#[test]
fn osv_scanner_runs_in_the_image_on_the_lockfiles_the_audits_leave() {
    let lab = repo();
    write(&lab, "requirements.txt", "flask==0.12.2\n");
    write(&lab, "Cargo.lock", "# lock\n");
    commit_all(&lab);
    let output = r#"{"results":[{"source":{"path":"/src/requirements.txt"},"packages":[{"package":{"name":"flask","version":"0.12.2","ecosystem":"PyPI"},"groups":[{"ids":["PYSEC-2018-66","GHSA-562c-5r94-xh97"],"aliases":["CVE-2018-1000656"],"max_severity":"7.5"}],"vulnerabilities":[{"id":"GHSA-562c-5r94-xh97","affected":[{"package":{"name":"flask"},"ranges":[{"events":[{"introduced":"0"},{"fixed":"0.12.3"}]}]}]}]}]}]}"#;
    let ended = Some(Ended { exit_code: Some(1), stdout: output.as_bytes().to_vec(), ..Ended::default() });
    let (mut p, _, fake) = plugin_docker(&lab, json!({ "osv": true }), &[], docker::FakeDocker::ready().prints("osv-scanner", ended));

    let after = run_scanner(&mut p, "osv");

    let fake = fake.borrow();
    let run = fake.of("run")[0];
    let args: Vec<&str> = run["argv"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(args[..2], ["osv-scanner", "scan"]);
    assert_eq!(run["tag"], json!(crate::container::tag()));
    assert_eq!(run["network"], true, "osv asks osv.dev");
    assert!(args.contains(&"/src/requirements.txt") && !args.iter().any(|a| a.ends_with("Cargo.lock")), "{args:?}");
    let found = of_kind(&after, "dependency");
    assert_eq!(found[0]["path"], "requirements.txt");
    assert_eq!(found[0]["what"], "flask 0.12.2: PYSEC-2018-66, GHSA-562c-5r94-xh97, CVE-2018-1000656");
    assert_eq!((found[0]["severity"].clone(), found[0]["package"]["fixedVersion"].clone()), (json!("high"), json!("0.12.3")));
    assert_eq!(found[0]["id"], fingerprint(&["dependency", "requirements.txt", "GHSA-562c-5r94-xh97", "flask@0.12.2"]));
}

#[test]
fn trufflehog_lists_only_live_secrets_by_the_plugins_token_id() {
    let lab = repo();
    let token = github_token();
    let line = |verified: bool| {
        format!(
            r#"{{"SourceMetadata":{{"Data":{{"Git":{{"commit":"bb213ce978e9748ca8466aa1ee6797db940b56c3","file":"deploy.cfg","line":1}}}}}},"DetectorName":"Github","Verified":{verified},"Raw":"{token}","ExtraData":{{"token_type":"Personal Access Token (classic)","rotation_guide":"https://howtorotate.com/docs/tutorials/github/"}}}}"#
        )
    };
    let output = format!("{}\nlevel=info msg=scanning\n{}\n", line(true), line(false));
    let (mut p, spawned) = plugin_with(&lab, json!({ "trufflehog": true }), &[("trufflehog", printed(&output))]);

    let after = run_scanner(&mut p, "trufflehog");

    assert!(spawned.borrow()[0].args[1].starts_with("file://"), "{:?}", spawned.borrow()[0].args);
    let secrets = of_kind(&after, "secret");
    assert_eq!(secrets.len(), 1);
    assert_eq!(secrets[0]["verified"], true);
    assert_eq!(secrets[0]["what"], "Github credential: Personal Access Token (classic)");
    assert_eq!(secrets[0]["id"], crate::report::token_id("deploy.cfg", &token));
    assert!(!after.to_string().contains(&token));
}

#[test]
fn trivy_config_numbers_a_rules_findings_in_a_file_by_line() {
    let lab = repo();
    let result = |line: u32| {
        format!(
            r#"{{"ruleId":"DS-0002","ruleIndex":0,"message":{{"text":"Message: Specify a USER\nLink: [DS-0002](https://avd.aquasec.com/misconfig/ds-0002)"}},"locations":[{{"physicalLocation":{{"artifactLocation":{{"uri":"Dockerfile"}},"region":{{"startLine":{line}}}}}}}]}}"#
        )
    };
    let output = format!(
        r#"{{"runs":[{{"tool":{{"driver":{{"rules":[{{"id":"DS-0002","shortDescription":{{"text":"Image user should not be 'root'"}},"properties":{{"tags":["misconfiguration","HIGH"]}}}}]}}}},"results":[{},{}]}}]}}"#,
        result(9),
        result(3)
    );
    let (mut p, _) = plugin_with(&lab, json!({ "trivyConfig": true }), &[("trivy", printed(&output))]);

    let after = run_scanner(&mut p, "trivyConfig");

    let found = of_kind(&after, "misconfiguration");
    assert_eq!(found.len(), 2);
    let by_line = |line: u64| found.iter().find(|f| f["line"] == line).unwrap()["id"].clone();
    assert_eq!(by_line(3), fingerprint(&["misconfig", "DS-0002", "Dockerfile", "0"]));
    assert_eq!(by_line(9), fingerprint(&["misconfig", "DS-0002", "Dockerfile", "1"]));
    assert_eq!((found[0]["severity"].clone(), found[0]["fix"].clone()), (json!("high"), json!("Specify a USER")));
    assert_eq!(found[0]["link"], "https://avd.aquasec.com/misconfig/ds-0002");
}

#[test]
fn trivy_gets_ninety_percent_of_the_scanners_time_limit_and_skips_build_folders() {
    let lab = repo();
    let (mut p, spawned) = plugin_with(&lab, json!({ "trivyConfig": true, "trivyConfigTimeout": 10 }), &[("trivy", printed("{}"))]);

    run_scanner(&mut p, "trivyConfig");

    let calls = spawned.borrow();
    let args = &calls[0].args;
    assert!(args.windows(2).any(|w| w == ["--timeout", "540s"]), "{args:?}");
    assert!(args.windows(2).any(|w| w == ["--skip-dirs", "**/node_modules,**/target,**/dist,**/.git"]), "{args:?}");
    assert_eq!(args.last().map(String::as_str), Some("."));
}

#[test]
fn a_trufflehog_failure_says_the_error_of_its_json_log_not_the_raw_line() {
    let lab = repo();
    let log = r#"{"level":"error","ts":"2026-12-07T10:00:00Z","logger":"trufflehog","msg":"error running scan","error":"failed to scan Git: unable to read the repository"}"#;
    let (mut p, _) = plugin_with(&lab, json!({ "trufflehog": true }), &[("trufflehog", failing(1, &format!("{log}\n")))]);

    let after = run_scanner(&mut p, "trufflehog");

    let message = scan_state(&after, "trufflehog")["message"].as_str().unwrap().to_owned();
    assert!(message.contains("TruffleHog failed: error running scan: failed to scan Git: unable to read the repository"), "{message}");
    assert!(!message.contains("\"level\""), "{message}");
}

const MUSL: &str = r#"{"runs":[{"tool":{"driver":{"rules":[{"id":"CVE-2026-1","name":"OsPackageVulnerability","properties":{"tags":["vulnerability","HIGH"]}}]}},"results":[{"ruleId":"CVE-2026-1","ruleIndex":0,"message":{"text":"Package: musl\nInstalled Version: 1.2.6-r2\nFixed Version: 1.2.6-r3"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"x.tar"}}}]}]}]}"#;

#[test]
fn trivy_scans_each_image_the_compose_files_name_once_from_dockers_own_images() {
    let lab = repo();
    write(&lab, "compose.yml", "services: {}\n");
    write(&lab, "docker/docker-compose.prod.yaml", "services: {}\n");
    commit_all(&lab);
    let docker = docker::FakeDocker { images: vec!["proj-web".to_owned(), "postgres:17-alpine".to_owned()], ..docker::FakeDocker::ready() };
    let (mut p, spawned, _) = plugin_docker(&lab, json!({ "trivyImage": true }), &[("trivy", printed(MUSL))], docker);

    let after = run_scanner(&mut p, "trivyImage");

    let calls = spawned.borrow();
    let scanned: Vec<&str> = calls.iter().filter(|s| s.program == "trivy").map(|s| s.args.last().unwrap().as_str()).collect();
    assert_eq!(scanned, ["proj-web", "postgres:17-alpine"], "each image once");
    assert!(calls.iter().filter(|s| s.program == "trivy").all(|s| s.args.windows(2).any(|w| w == ["--image-src", "docker"])));
    assert!(calls.iter().filter(|s| s.program == "trivy").all(|s| s.args.windows(2).any(|w| w == ["--timeout", "1080s"])));
    assert!(!calls.iter().any(|s| s.args.iter().any(|a| a.contains("docker.sock"))));
    let found = of_kind(&after, "imageVulnerability");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0]["what"], "musl 1.2.6-r2: CVE-2026-1");
    assert_eq!(found[0]["package"]["fixedVersion"], "1.2.6-r3");
}

#[test]
fn scanning_images_without_trivy_installed_is_unavailable_and_says_why() {
    let lab = repo();
    write(&lab, "compose.yml", "services: {}\n");
    commit_all(&lab);
    let docker = docker::FakeDocker { images: vec!["proj-web".to_owned()], ..docker::FakeDocker::ready() };
    let (mut p, _, _) = plugin_docker(&lab, json!({ "trivyImage": true }), &[], docker);

    let after = run_scanner(&mut p, "trivyImage");

    let state = scan_state(&after, "trivyImage");
    assert_eq!(state["state"], "unavailable");
    assert!(state["message"].as_str().unwrap().contains("needs trivy on this machine"), "{state}");
}

#[test]
fn the_audits_json_is_read_into_findings() {
    use crate::parsers::{parse_npm, parse_pnpm, upper_bound};
    let pnpm = r#"{"advisories":{"1":{"module_name":"vite","title":"Path traversal","severity":"high","url":"https://github.com/advisories/GHSA-x","github_advisory_id":"GHSA-x","patched_versions":">=6.0.2","findings":[{"version":"6.0.1","paths":[".>vite"]}]}}}"#;
    let npm = r#"{"auditReportVersion":2,"vulnerabilities":{"a":{"name":"a","severity":"moderate","isDirect":false,"range":"<2.0.0","via":[{"title":"Prototype pollution","severity":"high","url":"https://github.com/advisories/GHSA-a","range":"<1.20.3"},"b"]}}}"#;

    let pnpm = parse_pnpm("pnpm-lock.yaml", pnpm).unwrap();
    let npm = parse_npm("package-lock.json", npm).unwrap();

    assert_eq!(pnpm[0].what, "vite 6.0.1: Path traversal (high, GHSA-x)");
    assert_eq!(pnpm[0].package.as_ref().unwrap().direct, Some(true));
    assert_eq!(pnpm[0].id, fingerprint(&["dependency", "pnpm-lock.yaml", "GHSA-x", "vite"]));
    assert_eq!((npm.len(), npm[0].severity.as_deref()), (1, Some("medium")));
    assert_eq!(npm[0].package.as_ref().unwrap().fixed_version.as_deref(), Some("1.20.3"));
    assert_eq!(upper_bound(">=1.0 <2"), None);
    assert!(parse_pnpm("pnpm-lock.yaml", r#"{"error":{"message":"500"}}"#).unwrap_err().ends_with("pnpm audit failed: 500"));
}

/// Calls one of the tab's handlers: its result, or Err with the error's message.
fn handler(p: &mut Server<SecurityPlugin>, method: &str, params: Value) -> Result<Value, String> {
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let answer: Value = serde_json::from_str(&p.handle(&message.to_string()).unwrap()).unwrap();
    match answer.get("result") {
        Some(result) => Ok(result.clone()),
        None => Err(answer["error"]["message"].as_str().unwrap_or_default().to_owned()),
    }
}

#[test]
fn the_tab_reads_the_findings_and_marks_them_as_the_person() {
    let lab = repo();
    write(&lab, ".env", "A=1\n");
    commit_all(&lab);
    let mut p = plugin(&lab);
    let id = fingerprint(&["file", ".env"]);

    handler(&mut p, "findings", json!({})).unwrap();
    tick(&mut p);
    let read = handler(&mut p, "findings", json!({})).unwrap();
    let marked = handler(&mut p, "allow", json!({ "id": id, "path": ".env", "reason": "local defaults only" })).unwrap();
    let refused = handler(&mut p, "allow", json!({ "id": id, "reason": " " }));
    let taken = handler(&mut p, "revoke", json!({ "id": id })).unwrap();

    assert_eq!(read["findings"][0]["kind"], "committed");
    assert_eq!(read["scans"].as_array().unwrap().len(), 7);
    assert_eq!(marked["accepted"][0]["by"], "person");
    assert!(refused.unwrap_err().contains("reason"));
    assert_eq!(taken["accepted"], json!([]));
    assert!(handler(&mut p, "nope", json!({})).is_err());
}

#[test]
fn run_all_starts_every_scanner_that_is_on_and_stop_kills_them() {
    let lab = repo();
    let (mut p, spawned) = plugin_with(&lab, json!({ "gitleaks": true, "semgrep": true }), &[("gitleaks", None), ("semgrep", None)]);

    let started = call(&mut p, "run_all", json!({ "history": false })).unwrap();
    let again = call(&mut p, "run_all", json!({ "history": false })).unwrap();
    let stopped = call(&mut p, "stop", json!({ "scanners": ["semgrep"] })).unwrap();
    let rest = call(&mut p, "stop", json!({})).unwrap();
    let after = call(&mut p, "scan", json!({ "history": false })).unwrap();

    assert_eq!(scan_state(&started, "gitleaks")["state"], "running");
    assert_eq!(scan_state(&started, "semgrep")["state"], "running");
    assert_eq!(scan_state(&started, "osv")["state"], "notRun", "an off scanner is not started");
    assert_eq!(spawned.borrow().len(), 2, "a running scanner is not started twice: {again}");
    assert_eq!(stopped, json!({ "stopped": ["semgrep"], "notRunning": [] }));
    assert_eq!(rest, json!({ "stopped": ["gitleaks"], "notRunning": [] }));
    assert_eq!(scan_state(&after, "gitleaks")["state"], "stopped");
    assert_eq!(scan_state(&after, "semgrep")["state"], "stopped");
    assert!(!lab.ws().join(".git/papote-security/jobs/gitleaks.json").exists());
}

#[test]
fn audits_that_could_not_start_at_all_fail_instead_of_saying_done() {
    let lab = repo();
    write(&lab, "Cargo.lock", "# lock\n");
    write(&lab, "pnpm-lock.yaml", "lockfileVersion: 9\n");
    commit_all(&lab);
    let (mut p, _) = plugin_with(&lab, json!({ "dependencies": true }), &[]);

    let after = run_scanner(&mut p, "dependencies");

    let state = scan_state(&after, "dependencies");
    assert_eq!(state["state"], "failed", "{state}");
    assert!(state["message"].as_str().unwrap().contains("none of its 2 programs could start"), "{state}");
}

#[test]
fn a_program_not_granted_says_to_grant_it_again_not_to_add_the_plugin_again() {
    let not_granted = crate::jobs::cannot_start(&RunError::NotGranted("cargo".into()), "cargo", "/workspace");
    let gone = crate::jobs::cannot_start(&RunError::ProgramMissing("cargo".into()), "cargo", "/workspace");

    assert!(not_granted.contains("not granted to Security") && not_granted.contains("Grant again"), "{not_granted}");
    assert!(!not_granted.contains("add the plugin again") && !not_granted.contains("not installed"), "{not_granted}");
    assert!(gone.contains("was not found") && gone.contains("Detect again under What it may touch in Settings › Plugins › Security"), "{gone}");
}

#[test]
fn a_scanner_and_the_docker_plugin_both_missing_fails_the_job_and_says_why_for_each() {
    let lab = repo();
    let (mut p, _) = plugin_with(&lab, json!({ "gitleaks": true }), &[]);

    let after = run_scanner(&mut p, "gitleaks");

    let state = scan_state(&after, "gitleaks");
    assert_eq!(state["state"], "failed");
    let message = state["message"].as_str().unwrap().to_owned();
    assert!(message.starts_with("gitleaks is not available here (it is not installed, or not granted), and Docker cannot run it: "), "{message}");
    assert!(message.contains("Docker plugin is not added"), "{message}");
    // Nothing tells the person to install a program Docker could have run.
    assert!(!message.contains("Detect again"), "{message}");
}

fn failing(code: i32, stderr: &str) -> Option<Ended> {
    Some(Ended { exit_code: Some(code), stderr: stderr.as_bytes().to_vec(), ..Ended::default() })
}

#[test]
fn images_named_by_no_readable_compose_file_fail_instead_of_saying_done() {
    let lab = repo();
    write(&lab, "docker/compose.sonar.yml", "services: {}\n");
    commit_all(&lab);
    let docker = docker::FakeDocker { compose_error: Some("unknown shorthand flag: 'f' in -f".to_owned()), ..docker::FakeDocker::ready() };
    let (mut p, _, _) = plugin_docker(&lab, json!({ "trivyImage": true }), &[("trivy", printed(MUSL))], docker);

    let after = run_scanner(&mut p, "trivyImage");

    let state = scan_state(&after, "trivyImage");
    assert_eq!(state["state"], "failed", "{state}");
    assert!(after["notes"].to_string().contains("no Compose plugin"), "{}", after["notes"]);
}

#[test]
fn a_compose_file_that_names_no_image_is_a_result() {
    let lab = repo();
    write(&lab, "compose.yml", "services: {}\n");
    commit_all(&lab);
    let (mut p, _, _) = plugin_docker(&lab, json!({ "trivyImage": true }), &[("trivy", printed(MUSL))], docker::FakeDocker::ready());

    let after = run_scanner(&mut p, "trivyImage");

    assert_eq!(scan_state(&after, "trivyImage")["state"], "done");
}

#[test]
fn docker_not_running_is_said_plainly_with_what_to_do() {
    let lab = repo();
    let down = "docker: error during connect: in the default daemon configuration on Windows, the docker client must be run with elevated privileges to connect: open //./pipe/docker_engine: The system cannot find the file specified.";
    // The engine answers its probe, then fails running the container: the run fails, said plainly.
    let (mut p, _, _) = plugin_docker(&lab, json!({ "semgrep": true }), &[], docker::FakeDocker::ready().prints("semgrep", failing(1, down)));
    let after = run_scanner(&mut p, "semgrep");
    let message = scan_state(&after, "semgrep")["message"].as_str().unwrap().to_owned();
    assert!(message.starts_with("Docker could not run Semgrep's image: the Docker engine is not running"), "{message}");
    assert!(message.contains("Start Docker Desktop") && !message.contains("not understood"), "{message}");

    // The engine is down from the start: the jobs fail at once, say why, and start nothing.
    let docker = docker::FakeDocker { engine_down: Some(down.to_owned()), ..docker::FakeDocker::ready() };
    let (mut p, spawned, fake) = plugin_docker(&lab, json!({ "semgrep": true, "gitleaks": true }), &[], docker);
    let answer = call(&mut p, "run_all", json!({ "history": false })).unwrap();
    for id in ["semgrep", "gitleaks"] {
        let state = scan_state(&answer, id);
        assert_eq!(state["state"], "failed", "{state}");
        assert!(state["message"].as_str().unwrap().contains("Start Docker Desktop"), "{state}");
    }
    assert!(spawned.borrow().is_empty(), "nothing started");
    assert!(fake.borrow().of("run").is_empty() && fake.borrow().of("build").is_empty());
}

#[test]
fn audits_that_all_answered_with_errors_fail() {
    let lab = repo();
    write(&lab, "Cargo.lock", "# lock\n");
    commit_all(&lab);
    let (mut p, _) = plugin_with(&lab, json!({ "dependencies": true }), &[("cargo-audit", failing(1, "error: couldn't load Cargo.lock"))]);

    let after = run_scanner(&mut p, "dependencies");

    assert_eq!(scan_state(&after, "dependencies")["state"], "failed");
    assert!(after["notes"].to_string().contains("Cargo.lock: cargo audit failed: error: couldn't load Cargo.lock"), "{}", after["notes"]);
}

#[test]
fn a_missing_cargo_audit_says_how_to_install_it() {
    let lab = repo();
    write(&lab, "Cargo.lock", "# lock\n");
    commit_all(&lab);
    let (mut p, _) = plugin_with(&lab, json!({ "dependencies": true }), &[]);

    let after = run_scanner(&mut p, "dependencies");

    assert!(after["notes"].to_string().contains("cargo install cargo-audit --locked"), "{}", after["notes"]);
}

#[test]
fn run_all_with_nothing_on_says_so() {
    let lab = repo();
    let mut p = plugin(&lab);
    let answer = call(&mut p, "run_all", json!({ "history": false })).unwrap();
    assert!(answer["notes"][0].as_str().unwrap().starts_with("No scanner is on"));
    assert!(call(&mut p, "stop", json!({ "scanners": ["nope"] })).unwrap_err().contains("no scanner named nope"));
}

#[test]
fn gitleaks_output_that_is_not_sarif_fails_without_quoting_it() {
    let token = github_token();
    let error = crate::parsers::gitleaks(&format!("oops {token}"), true).unwrap_err();
    assert!(!error.contains("github_pat"), "{error}");
}

#[test]
fn leaks_are_found_by_how_far_they_have_gone() {
    let lab = repo();
    let token = github_token();
    write(&lab, ".env", "A=1\n");
    write(&lab, "config/ci.yml", &format!("key: {token}\n"));
    commit_all(&lab);
    write(&lab, "notes.txt", &format!("again {token}\n"));
    write(&lab, "Dockerfile", "FROM rust\nENV API_KEY=Kp9Kp9Kp9\n");
    write(&lab, "keys/prod.pem", "x\n");
    let mut p = plugin(&lab);

    let answer = call(&mut p, "scan", json!({ "history": false })).unwrap();
    let found = kinds(&answer);

    for expected in [
        ("committed", ".env", None),
        ("token", "config/ci.yml", Some(1)),
        ("uncommitted", "notes.txt", Some(1)),
        ("literal", "Dockerfile", Some(2)),
        ("unignored", "keys/prod.pem", None),
    ] {
        assert!(found.contains(&(expected.0.to_owned(), expected.1.to_owned(), expected.2)), "{expected:?} not in {found:?}");
    }
    // No value ever leaves the plugin; HEAD has no remote, so it is not pushed.
    assert!(!answer.to_string().contains(&token));
    let committed = answer["findings"].as_array().unwrap().iter().find(|f| f["kind"] == "token").unwrap();
    assert_eq!(committed["pushed"], json!(false));
}

#[test]
fn a_remote_with_a_password_is_found_without_the_password() {
    let lab = repo();
    let password = "Zq7".repeat(3);
    sh(&lab, &["remote", "add", "origin", &format!("https://ada:{password}@example.com/acme/app.git")]);
    let mut p = plugin(&lab);

    let answer = call(&mut p, "scan", json!({ "history": false })).unwrap();

    assert_eq!(kinds(&answer), vec![("remote".to_owned(), ".git/config".to_owned(), None)]);
    assert!(!answer.to_string().contains(&password));
}

#[test]
fn marking_safe_writes_papotes_file_and_the_finding_says_why() {
    let lab = repo();
    write(&lab, ".env", "A=1\n");
    commit_all(&lab);
    let mut p = plugin(&lab);
    let id = fingerprint(&["file", ".env"]);

    let marked = call(&mut p, "allow", json!({ "id": id, "path": ".env", "reason": "only local defaults" })).unwrap();
    let answer = call(&mut p, "scan", json!({ "history": false })).unwrap();

    assert_eq!(marked["accepted"][0]["by"], "agent");
    assert!(lab.ws().join(".papote/security-allow.json").is_file());
    assert_eq!(answer["findings"][0]["accepted"]["reason"], "only local defaults");

    call(&mut p, "revoke", json!({ "id": id })).unwrap();
    let again = call(&mut p, "scan", json!({ "history": false })).unwrap();
    assert!(again["findings"][0].get("accepted").is_none());
    assert!(call(&mut p, "revoke", json!({ "id": id })).is_err());
}

#[test]
fn a_folder_entry_of_the_allowlist_marks_the_findings_under_it() {
    let lab = repo();
    write(&lab, "fixtures/.env", "A=1\n");
    commit_all(&lab);
    let list = r#"{"accepted":[{"path":"fixtures/","reason":"test data","by":"person","at":"2026-10-01"}]}"#;
    write(&lab, ".papote/security-allow.json", list);
    let mut p = plugin(&lab);

    let answer = call(&mut p, "scan", json!({ "history": false })).unwrap();
    let listed = call(&mut p, "allowlist", json!({})).unwrap();

    let accepted = &answer["findings"][0]["accepted"];
    assert_eq!(accepted["reason"], "test data");
    assert_eq!(accepted["rule"], "path");
    assert!(accepted.get("file").is_none());
    assert_eq!(listed["file"], ".papote/security-allow.json");
    assert_eq!(listed["accepted"][0]["path"], "fixtures/");
}

#[test]
fn bad_markings_and_arguments_are_refused() {
    let lab = repo();
    let mut p = plugin(&lab);
    assert!(call(&mut p, "allow", json!({ "id": fingerprint(&["x"]), "reason": "  " })).is_err());
    assert!(call(&mut p, "allow", json!({ "reason": "why" })).is_err());
    assert!(call(&mut p, "allow", json!({ "path": "../outside", "reason": "why" })).is_err());
    assert!(call(&mut p, "scan", json!({ "start": ["nope"] })).unwrap_err().contains("no scanner named nope"));
    assert!(call(&mut p, "scan", json!({ "everything": true })).unwrap_err().starts_with("invalid arguments"));
    assert!(!lab.ws().join(".papote").exists());
}

#[test]
fn a_scanner_that_is_off_is_not_started_and_the_agent_is_told_to_ask() {
    let lab = repo();
    let mut p = plugin(&lab);
    let answer = call(&mut p, "scan", json!({ "history": false, "start": ["semgrep"] })).unwrap();
    assert_eq!(answer["notes"][0], "Semgrep is off in the plugin's settings; ask the person to turn it on.");
}

#[test]
fn a_folder_that_is_not_a_repository_is_refused() {
    let lab = Lab::new();
    let mut p = plugin(&lab);
    assert!(call(&mut p, "scan", json!({})).unwrap_err().contains("is not a Git repository"));
}
