//! `build` and `test` (wiki: Rust plugin › The agent's tools): `cargo check`, `build`, `clippy`
//! and `test` run through the runner, answered as compact diagnostics and counts, never the log
//! (`cargo_answers.rs`).
//!
//! Every run adds `--offline` (an agent's build never downloads: what the project needs is
//! fetched when the person builds it, and a build that waits on the network would use up the
//! call) and `--target-dir <target>/agent` (the one target folder agents share: the running app
//! locks the binaries in `<target>/debug`), `<target>` being the project's target directory as
//! `cargo metadata` reports it, so a `build.target-dir` outside the project (Papote's own
//! `../papote-target`) is followed. On a Windows host whose sandbox lacks `ProgramFiles`,
//! `windir` and the like, rust-lld cannot find `kernel32.lib`, so those variables are given to
//! cargo as `--config env.…` values. Elsewhere the `PATH` holds no `cc`, so cargo is given the
//! linker by its absolute path ([`linker`]).
//!
//! A tool call has 120 s, the host's limit: a run gets at most [`MAX_TIMEOUT_S`] and what the
//! call has left. The project's folders are asked of cargo once and kept ([`Project`]). These
//! runs are the project's own build, in its folder, with its configuration: they run its build
//! scripts and tests, which is what the tools are for. Nothing here starts rust-analyzer.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use papote_plugin_common::host::Host;
use papote_plugin_common::paths::{WORKSPACE, relative};
use papote_plugin_sdk::Args;
use papote_plugin_sdk::background::BackgroundBegin;
use papote_plugin_sdk::programs::{Request, RunOutput};
use serde_json::{Value, json};

use crate::cargo_answers::{build_answer, test_answer};
use crate::{linker, paths};

pub const NAMES: [&str; 2] = ["build", "test"];

/// The target folder agents share, relative to the workspace, when `cargo metadata` cannot say
/// where the project's target directory is.
pub const TARGET_DIR: &str = "target/agent";
/// The folder agents share, inside the project's target directory.
const AGENT_FOLDER: &str = "agent";
/// The longest a build or a test run may take: a tool call has 120 s.
pub const MAX_TIMEOUT_S: u64 = 110;
/// The part of the host's 120 s a call uses at most, its runs together.
const CALL_LIMIT: Duration = Duration::from_secs(115);
/// The longest each question to cargo about the project may take.
const ASK_TIMEOUT_MS: u32 = 20_000;
/// The `_meta` key of the conversation's working folder.
const WORKING_FOLDER: &str = "papote/workingFolder";

/// The variables a Windows linker needs: name, and folder on the system drive (empty: the drive).
const WINDOWS_VARS: [(&str, &str); 5] = [
    ("ProgramFiles(x86)", "Program Files (x86)"),
    ("ProgramFiles", "Program Files"),
    ("ProgramData", "ProgramData"),
    ("windir", "Windows"),
    ("SystemDrive", ""),
];

fn object(properties: Value) -> Value {
    json!({ "type": "object", "properties": properties, "additionalProperties": false })
}

/// The tools' names, descriptions and argument schemas.
pub fn tools() -> Value {
    let packages =
        json!({ "type": "array", "items": { "type": "string" }, "description": "Only these packages (`-p`); default: the whole workspace's default members." });
    let timeout = json!({ "type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT_S, "description": format!("Seconds before cargo is stopped; default and most {MAX_TIMEOUT_S} (a tool call has 120 s). A longer build or test run: run cargo with papote.run_trimmed.") });
    json!([
        {
            "name": "build",
            "description": "Compiles the workspace's Cargo project with cargo check (default), build or clippy, offline, into the project target folder's agent/, \
                            with what the linker needs added (Windows' system folders when the sandbox lacks them; elsewhere /usr/bin/cc). Runs the project's build scripts and proc macros. Answers \
                            pass or fail, the error and warning counts and each diagnostic's path, line and message, never the raw log. At most \
                            110 s: past that, run cargo with papote.run_trimmed. Prefer it to running cargo yourself.",
            "inputSchema": object(json!({
                "command": { "type": "string", "enum": ["check", "build", "clippy"], "description": "Default check." },
                "packages": packages,
                "allTargets": { "type": "boolean", "description": "Also tests, examples and benches (`--all-targets`); default false." },
                "denyWarnings": { "type": "boolean", "description": "clippy only: turn warnings into errors (`-D warnings`)." },
                "timeoutSeconds": timeout,
            })),
        },
        {
            "name": "test",
            "description": "Runs cargo test on the workspace's Cargo project, offline, into the project target folder's agent/, with what the linker needs \
                            added (Windows' system folders when the sandbox lacks them; elsewhere /usr/bin/cc). Runs the project's build scripts and tests. Answers passed, failed and ignored counts, and \
                            each failing test's name with the first lines of its output; when the code does not compile, its errors. Never the raw log. \
                            At most 110 s: past that, run cargo test with papote.run_trimmed.",
            "inputSchema": object(json!({
                "packages": packages,
                "filter": { "type": "string", "description": "Only tests whose name contains this." },
                "scope": { "type": "string", "enum": ["all", "lib", "tests"], "description": "lib: the library's unit tests (`--lib`); tests: every test target (`--tests`, no doc tests); default all." },
                "timeoutSeconds": timeout,
            })),
        },
    ])
}

/// What cargo says of the project, asked once: the workspace's folder on the host, cargo's own
/// workspace root (a parent's when the project is a member of one), the folder agents build in,
/// and the Windows variables to add.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub root: String,
    pub cargo_root: String,
    pub target_dir: String,
    pub windows_env: Vec<(String, String)>,
}

impl Project {
    /// Asks cargo, in the project's folder.
    fn find(host: &mut dyn Host) -> Result<Project, String> {
        let locate = Request::new("cargo", ["locate-project", "--message-format", "plain"]).cwd(WORKSPACE).timeout_ms(ASK_TIMEOUT_MS);
        let output = host.run(&locate).map_err(|error| error.sentence("cargo", "Rust", WORKSPACE))?;
        if output.exit_code != Some(0) {
            return Err(crate::server::cargo_failed(&String::from_utf8_lossy(&output.stderr)));
        }
        let root = paths::root_of_manifest(&String::from_utf8_lossy(&output.stdout))?;
        let metadata = Request::new("cargo", ["metadata", "--format-version", "1", "--no-deps", "--offline"]).cwd(WORKSPACE).timeout_ms(ASK_TIMEOUT_MS);
        let metadata =
            host.run(&metadata).ok().filter(|output| output.exit_code == Some(0)).and_then(|output| serde_json::from_slice::<Value>(&output.stdout).ok());
        let folder = |key: &str| metadata.as_ref().and_then(|value| value[key].as_str()).filter(|dir| !dir.is_empty()).map(|dir| dir.replace('\\', "/"));
        let target_dir = folder("target_directory").map_or_else(|| TARGET_DIR.to_owned(), |dir| format!("{dir}/{AGENT_FOLDER}"));
        let cargo_root = folder("workspace_root").unwrap_or_else(|| root.clone());
        let windows_env = windows_env(host, &root);
        Ok(Project { root, cargo_root, target_dir, windows_env })
    }
}

/// The Windows variables the sandbox lacks, with the values to give cargo; none off Windows.
fn windows_env(host: &dyn Host, root: &str) -> Vec<(String, String)> {
    if !paths::is_windows_path(root) {
        return Vec::new();
    }
    let is_drive = |text: &str| text.len() == 2 && text.as_bytes()[0].is_ascii_alphabetic() && text.as_bytes()[1] == b':';
    let Some(drive) = host.env("SystemDrive").filter(|drive| is_drive(drive)).or_else(|| root.get(..2).filter(|drive| is_drive(drive)).map(str::to_owned))
    else {
        return Vec::new();
    };
    WINDOWS_VARS
        .iter()
        .filter(|(name, _)| host.env(name).is_none_or(|value| value.is_empty()))
        .map(|(name, folder)| ((*name).to_owned(), if folder.is_empty() { drive.clone() } else { format!("{drive}\\{folder}") }))
        .collect()
}

/// cargo's tools, with the project asked once.
#[derive(Default)]
pub struct Cargo {
    project: Option<Project>,
    /// How long each run took the last time it ended (its arguments, joined), in milliseconds,
    /// while the component lives: the next one's estimate.
    took: BTreeMap<String, u64>,
}

/// What narrows a run, for the tray's second line: its packages and test filter, the flags left
/// out; None for a run of the whole workspace.
fn narrowed(args: &[String]) -> Option<String> {
    let words: Vec<&str> = args.iter().skip(1).map(String::as_str).filter(|arg| !arg.starts_with('-')).collect();
    (!words.is_empty()).then(|| words.join(", "))
}

impl Cargo {
    /// Runs tool `name`. `meta` is the call's `_meta`: a conversation working in another folder
    /// than the workspace's is refused, so its build is never the main checkout's.
    pub fn call(&mut self, host: &mut dyn Host, name: &str, arguments: &Value, meta: &Value) -> Result<Value, String> {
        let deadline = Instant::now() + CALL_LIMIT;
        let args = Args::new(arguments);
        let wanted = match name {
            "build" => build_args(&args)?,
            "test" => test_args(&args)?,
            _ => return Err(format!("Unknown tool {name}.")),
        };
        let project = match &self.project {
            Some(project) => project.clone(),
            None => self.project.insert(Project::find(host)?).clone(),
        };
        if let Some(folder) = meta.get(WORKING_FOLDER).and_then(Value::as_str) {
            let folder = folder.replace('\\', "/");
            if relative(&project.root, folder.trim_end_matches('/')).is_none_or(|inside| !inside.is_empty()) {
                return Err(format!(
                    "rust.{name} builds the workspace folder ({}) only, and this conversation works in {folder}: run cargo there with papote.run_trimmed.",
                    project.root
                ));
            }
        }
        let left = deadline.saturating_duration_since(Instant::now()).as_millis();
        let timeout_ms = u32::try_from(u128::from(timeout_s(&args)?) * 1000).unwrap_or(u32::MAX).min(u32::try_from(left).unwrap_or(u32::MAX));
        // Shown in the status bar's tray while cargo runs, a failure included (dropped on `?`),
        // with how long the same run took the last time as its estimate.
        let key = wanted.args.join(" ");
        let mut shown = BackgroundBegin::new(format!("Running cargo {}", wanted.command));
        if let Some(what) = narrowed(&wanted.args) {
            shown = shown.detail(what);
        }
        if let Some(ms) = self.took.get(&key) {
            shown = shown.expected_ms(*ms);
        }
        let (request, added) = request(&project, wanted.args, &wanted.after, timeout_ms);
        let (shown, started) = (shown.start(), Instant::now());
        let output = run(host, &request)?;
        self.took.insert(key, u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX));
        drop(shown);
        Ok(match name {
            "build" => build_answer(&output, &wanted.command, &added, &project),
            _ => test_answer(&output, &added),
        })
    }
}

/// A run's own arguments, those after `--`, and the command, for the answer.
struct Wanted {
    args: Vec<String>,
    after: Vec<String>,
    command: String,
}

fn packages(args: &Args<'_>) -> Result<Vec<String>, String> {
    let Some(value) = args.get("packages") else { return Ok(Vec::new()) };
    let list = value.as_array().ok_or("packages must be a list of package names")?;
    let mut names = Vec::new();
    for item in list {
        let name = item.as_str().filter(|name| !name.is_empty() && !name.starts_with('-')).ok_or("packages must be package names")?;
        names.push("-p".to_owned());
        names.push(name.to_owned());
    }
    Ok(names)
}

fn timeout_s(args: &Args<'_>) -> Result<u64, String> {
    Ok(args.opt_int("timeoutSeconds", 1..=MAX_TIMEOUT_S)?.unwrap_or(MAX_TIMEOUT_S))
}

fn build_args(args: &Args<'_>) -> Result<Wanted, String> {
    args.only_for(&["command", "packages", "allTargets", "denyWarnings", "timeoutSeconds"], "this tool")?;
    timeout_s(args)?;
    let command = args.opt_string("command")?.unwrap_or("check");
    if !["check", "build", "clippy"].contains(&command) {
        return Err(format!("command must be check, build or clippy, not {command}"));
    }
    let deny = args.flag("denyWarnings")?;
    if deny && command != "clippy" {
        return Err("denyWarnings is for clippy only".to_owned());
    }
    let mut cargo_args = vec![command.to_owned()];
    cargo_args.extend(packages(args)?);
    if args.flag("allTargets")? {
        cargo_args.push("--all-targets".to_owned());
    }
    cargo_args.push("--message-format=json".to_owned());
    let after = if deny { vec!["-D".to_owned(), "warnings".to_owned()] } else { Vec::new() };
    Ok(Wanted { args: cargo_args, after, command: command.to_owned() })
}

fn test_args(args: &Args<'_>) -> Result<Wanted, String> {
    args.only_for(&["packages", "filter", "scope", "timeoutSeconds"], "this tool")?;
    timeout_s(args)?;
    let mut cargo_args = vec!["test".to_owned()];
    cargo_args.extend(packages(args)?);
    match args.opt_string("scope")? {
        None | Some("all") => {}
        Some("lib") => cargo_args.push("--lib".to_owned()),
        Some("tests") => cargo_args.push("--tests".to_owned()),
        Some(other) => return Err(format!("scope must be all, lib or tests, not {other}")),
    }
    // Run every test, so the answer lists all the failures, not the first target's.
    cargo_args.push("--no-fail-fast".to_owned());
    if let Some(filter) = args.opt_string("filter")? {
        if filter.starts_with('-') {
            return Err("filter is a test name, it cannot start with `-`".to_owned());
        }
        cargo_args.push(filter.to_owned());
    }
    Ok(Wanted { args: cargo_args, after: Vec::new(), command: "test".to_owned() })
}

fn run(host: &mut dyn Host, request: &Request) -> Result<RunOutput, String> {
    let output = host.run(request).map_err(|error| error.sentence("cargo", "Rust", WORKSPACE))?;
    if output.timed_out {
        let seconds = request.timeout_ms.unwrap_or(0) / 1000;
        return Err(format!(
            "cargo {} was stopped after {seconds} s, the most a tool call allows: give fewer packages or a filter, or run it with papote.run_trimmed",
            request.args.first().map(String::as_str).unwrap_or("")
        ));
    }
    Ok(output)
}

/// The cargo request: `args`, then the flags every run gets, then `after` past `--`. Also the
/// names of the variables given by `--config`.
fn request(project: &Project, mut args: Vec<String>, after: &[String], timeout_ms: u32) -> (Request, Vec<String>) {
    args.extend(["--offline".to_owned(), "--target-dir".to_owned(), project.target_dir.clone()]);
    let mut added = Vec::new();
    for (name, value) in &project.windows_env {
        args.push("--config".to_owned());
        args.push(format!("env.'{name}'='{value}'"));
        added.push(name.clone());
    }
    args.extend(linker::cargo_args(paths::is_windows_path(&project.root)));
    if !after.is_empty() {
        args.push("--".to_owned());
        args.extend(after.iter().cloned());
    }
    (Request::new("cargo", args).cwd(WORKSPACE).timeout_ms(timeout_ms), added)
}
