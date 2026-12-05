//! `build` and `test` (wiki: Rust plugin › The agent's tools): `cargo check`, `build`, `clippy`
//! and `test` run through the runner, answered as compact diagnostics and counts, never the log.
//!
//! Every run adds `--offline` (the sandbox refuses crates.io) and `--target-dir <target>/agent`
//! (the one target folder agents share: the running app locks the binaries in `<target>/debug`),
//! `<target>` being the project's target directory as `cargo metadata` reports it, so a
//! `build.target-dir` outside the project (Papote's own `../papote-target`) is followed.
//! On a Windows host whose sandbox lacks `ProgramFiles`, `windir` and the like, rust-lld cannot
//! find `kernel32.lib`, so those variables are given to cargo as `--config env.…` values.
//! Nothing here starts rust-analyzer.

use papote_plugin_sdk::Args;
use papote_plugin_sdk::programs::{Request, RunOutput};
use serde_json::{Value, json};

use crate::host::Host;
use crate::paths::{self, WORKSPACE};

pub const NAMES: [&str; 2] = ["build", "test"];

/// The target folder agents share, relative to the workspace, when `cargo metadata` cannot say
/// where the project's target directory is.
pub const TARGET_DIR: &str = "target/agent";
/// The folder agents share, inside the project's target directory.
const AGENT_FOLDER: &str = "agent";
const DEFAULT_TIMEOUT_S: u64 = 600;
const MAX_TIMEOUT_S: u64 = 3600;
/// The diagnostics and failing tests listed at most.
const MAX_ITEMS: usize = 50;
/// The lines of a failing test's output kept.
const FAILURE_LINES: usize = 15;
/// The lines of cargo's own text kept when it printed no diagnostic.
const NOTE_LINES: usize = 20;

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
    let timeout = json!({ "type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT_S, "description": format!("Seconds before cargo is killed; default {DEFAULT_TIMEOUT_S}.") });
    json!([
        {
            "name": "build",
            "description": "Compiles the workspace's Cargo project with cargo check (default), build or clippy, offline, into the project target folder's agent/, \
                            with what Windows' linker needs added when the sandbox lacks it. Answers pass or fail, the error and warning \
                            counts and each diagnostic's path, line and message, never the raw log. Prefer it to running cargo yourself.",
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
            "description": "Runs cargo test on the workspace's Cargo project, offline, into the project target folder's agent/, with what Windows' linker needs \
                            added when the sandbox lacks it. Answers passed, failed and ignored counts, and each failing test's name with \
                            the first lines of its output; when the code does not compile, its errors. Never the raw log.",
            "inputSchema": object(json!({
                "packages": packages,
                "filter": { "type": "string", "description": "Only tests whose name contains this." },
                "scope": { "type": "string", "enum": ["all", "lib", "tests"], "description": "lib: the library's unit tests (`--lib`); tests: every test target (`--tests`, no doc tests); default all." },
                "timeoutSeconds": timeout,
            })),
        },
    ])
}

/// Runs tool `name`.
pub fn call(host: &mut dyn Host, name: &str, arguments: &Value) -> Result<Value, String> {
    let args = Args::new(arguments);
    match name {
        "build" => build(host, &args),
        "test" => test(host, &args),
        _ => Err(format!("Unknown tool {name}.")),
    }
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

fn timeout_ms(args: &Args<'_>) -> Result<u32, String> {
    let seconds = args.opt_int("timeoutSeconds", 1..=MAX_TIMEOUT_S)?.unwrap_or(DEFAULT_TIMEOUT_S);
    u32::try_from(seconds * 1000).map_err(|_| "timeoutSeconds is out of range".to_owned())
}

fn build(host: &mut dyn Host, args: &Args<'_>) -> Result<Value, String> {
    args.only_for(&["command", "packages", "allTargets", "denyWarnings", "timeoutSeconds"], "this tool")?;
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
    let (request, added) = request(host, cargo_args, &after, timeout_ms(args)?);
    let output = run(host, &request)?;
    Ok(build_answer(&output, command, &added))
}

fn test(host: &mut dyn Host, args: &Args<'_>) -> Result<Value, String> {
    args.only_for(&["packages", "filter", "scope", "timeoutSeconds"], "this tool")?;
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
    let (request, added) = request(host, cargo_args, &[], timeout_ms(args)?);
    let output = run(host, &request)?;
    Ok(test_answer(&output, &added))
}

fn run(host: &mut dyn Host, request: &Request) -> Result<RunOutput, String> {
    let output = host.run(request).map_err(|error| error.sentence("cargo", "Rust", WORKSPACE))?;
    if output.timed_out {
        let seconds = request.timeout_ms.unwrap_or(0) / 1000;
        return Err(format!(
            "cargo {} was killed after {seconds} s: give a larger timeoutSeconds, or fewer packages",
            request.args.first().map(String::as_str).unwrap_or("")
        ));
    }
    Ok(output)
}

/// The cargo request: `args`, then the flags every run gets, then `after` past `--`. Also the
/// names of the variables given by `--config`.
fn request(host: &mut dyn Host, mut args: Vec<String>, after: &[String], timeout_ms: u32) -> (Request, Vec<String>) {
    args.extend(["--offline".to_owned(), "--target-dir".to_owned(), agent_target_dir(host)]);
    let mut added = Vec::new();
    for (name, value) in windows_env(host) {
        args.push("--config".to_owned());
        args.push(format!("env.'{name}'='{value}'"));
        added.push(name);
    }
    if !after.is_empty() {
        args.push("--".to_owned());
        args.extend(after.iter().cloned());
    }
    (Request::new("cargo", args).cwd(WORKSPACE).timeout_ms(timeout_ms), added)
}

/// `<target>/agent`, `<target>` being the target directory `cargo metadata` reports (it follows
/// `build.target-dir` and `CARGO_TARGET_DIR`); [`TARGET_DIR`] when cargo cannot say.
fn agent_target_dir(host: &mut dyn Host) -> String {
    let metadata = Request::new("cargo", ["metadata", "--format-version", "1", "--no-deps", "--offline"]).cwd(WORKSPACE).timeout_ms(30_000);
    let Ok(output) = host.run(&metadata) else { return TARGET_DIR.to_owned() };
    let parsed = serde_json::from_slice::<Value>(&output.stdout).ok();
    match parsed.as_ref().and_then(|value| value["target_directory"].as_str()) {
        Some(dir) if output.exit_code == Some(0) && !dir.is_empty() => format!("{}/{AGENT_FOLDER}", dir.replace('\\', "/")),
        _ => TARGET_DIR.to_owned(),
    }
}

/// Whether `cargo -vV` says the host is Windows.
fn is_windows_host(host: &mut dyn Host) -> bool {
    let Ok(output) = host.run(&Request::new("cargo", ["-vV"]).cwd(WORKSPACE).timeout_ms(30_000)) else { return false };
    String::from_utf8_lossy(&output.stdout).lines().any(|line| line.trim().strip_prefix("host:").is_some_and(|host| host.contains("windows")))
}

/// The system drive (`C:`): the sandbox's own `SystemDrive`, else the workspace's drive, which
/// cargo prints in the path of its manifest.
fn system_drive(host: &mut dyn Host) -> Option<String> {
    let is_drive = |text: &str| text.len() == 2 && text.as_bytes()[0].is_ascii_alphabetic() && text.as_bytes()[1] == b':';
    if let Some(drive) = host.env("SystemDrive").filter(|drive| is_drive(drive)) {
        return Some(drive);
    }
    let locate = Request::new("cargo", ["locate-project", "--message-format", "plain"]).cwd(WORKSPACE).timeout_ms(30_000);
    let output = host.run(&locate).ok()?;
    let root = paths::root_of_manifest(&String::from_utf8_lossy(&output.stdout)).ok()?;
    root.get(..2).filter(|drive| is_drive(drive)).map(str::to_owned)
}

/// The Windows variables the sandbox lacks, with the values to give cargo; none off Windows.
fn windows_env(host: &mut dyn Host) -> Vec<(String, String)> {
    if !is_windows_host(host) {
        return Vec::new();
    }
    let missing: Vec<_> = WINDOWS_VARS.iter().filter(|(name, _)| host.env(name).is_none_or(|value| value.is_empty())).collect();
    if missing.is_empty() {
        return Vec::new();
    }
    let Some(drive) = system_drive(host) else { return Vec::new() };
    missing.into_iter().map(|(name, folder)| ((*name).to_owned(), if folder.is_empty() { drive.clone() } else { format!("{drive}\\{folder}") })).collect()
}

/// The first lines of cargo's own text, without its progress lines.
fn note(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with("Compiling")).take(NOTE_LINES).collect();
    lines.join("\n")
}

/// A compact diagnostic of a `compiler-message`, or `None` for a summary or a note.
fn diagnostic(message: &Value) -> Option<Value> {
    let level = message.get("level")?.as_str()?;
    if level != "error" && level != "warning" {
        return None;
    }
    let text = message.get("message")?.as_str()?;
    let spans = message.get("spans").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let span = spans.iter().find(|span| span["is_primary"] == true).or_else(|| spans.first());
    let mut item = json!({ "level": level, "message": text });
    match span {
        Some(span) => {
            item["path"] = span["file_name"].clone();
            item["line"] = span["line_start"].clone();
            item["col"] = span["column_start"].clone();
        }
        // "aborting due to 2 previous errors" and "3 warnings emitted" say nothing new.
        None if level == "warning" || text.starts_with("aborting due to") => return None,
        None => {}
    }
    if let Some(code) = message.pointer("/code/code").and_then(Value::as_str) {
        item["code"] = json!(code);
    }
    Some(item)
}

fn build_answer(output: &RunOutput, command: &str, added: &[String]) -> Value {
    let mut items: Vec<Value> = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else { continue };
        if value["reason"] != "compiler-message" {
            continue;
        }
        if let Some(item) = value.get("message").and_then(diagnostic)
            && !items.contains(&item)
        {
            items.push(item);
        }
    }
    let count = |level: &str| items.iter().filter(|item| item["level"] == level).count();
    let (errors, warnings) = (count("error"), count("warning"));
    let ok = output.exit_code == Some(0);
    let mut answer = json!({ "ok": ok, "command": command, "exitCode": output.exit_code, "errors": errors, "warnings": warnings });
    if items.len() > MAX_ITEMS {
        answer["truncated"] = json!(format!("the first {MAX_ITEMS} of {} diagnostics are listed", items.len()));
        items.truncate(MAX_ITEMS);
    }
    answer["diagnostics"] = json!(items);
    // Cargo failed without a diagnostic (a bad manifest, an unknown package, a missing crate offline).
    if !ok && errors == 0 {
        answer["note"] = json!(note(&output.stderr));
    }
    if !added.is_empty() {
        answer["envAdded"] = json!(added);
    }
    answer
}

/// The sums of every `test result:` line (one per test binary, and one for the doc tests).
fn totals(text: &str) -> Option<(u64, u64, u64)> {
    let mut found = false;
    let (mut passed, mut failed, mut ignored) = (0, 0, 0);
    for line in text.lines().filter_map(|line| line.strip_prefix("test result:")) {
        found = true;
        for part in line.split(['.', ';']) {
            let mut words = part.split_whitespace();
            let (Some(number), Some(label)) = (words.next().and_then(|word| word.parse::<u64>().ok()), words.next()) else { continue };
            match label {
                "passed" => passed += number,
                "failed" => failed += number,
                "ignored" => ignored += number,
                _ => {}
            }
        }
    }
    found.then_some((passed, failed, ignored))
}

/// Each failing test's name and the first lines of its output, from the `---- name stdout ----`
/// sections. A name with no section (it printed nothing) is kept with no output.
fn failures(text: &str) -> Vec<Value> {
    let mut found: Vec<(String, Vec<&str>)> = Vec::new();
    let mut current: Option<usize> = None;
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("---- ").and_then(|rest| rest.strip_suffix(" stdout ----")) {
            // The `test b ... FAILED` line came first and made the entry.
            let index = found.iter().position(|(known, _)| known == name).unwrap_or_else(|| {
                found.push((name.to_owned(), Vec::new()));
                found.len() - 1
            });
            current = Some(index);
        } else if line == "failures:" || line.starts_with("test result:") {
            current = None;
        } else if let Some(name) = line.strip_prefix("test ").and_then(|rest| rest.strip_suffix(" ... FAILED")) {
            if !found.iter().any(|(known, _)| known == name) {
                found.push((name.to_owned(), Vec::new()));
            }
            current = None;
        } else if let Some(index) = current {
            found[index].1.push(line);
        }
    }
    found
        .into_iter()
        .map(|(name, lines)| {
            let lines: Vec<&str> = {
                let trimmed: Vec<&str> = lines.into_iter().skip_while(|line| line.trim().is_empty()).collect();
                trimmed.into_iter().take(FAILURE_LINES + 1).collect()
            };
            let cut = lines.len() > FAILURE_LINES;
            let mut output = lines.into_iter().take(FAILURE_LINES).collect::<Vec<_>>().join("\n").trim_end().to_owned();
            if cut {
                output.push_str("\n…");
            }
            json!({ "name": name, "output": output })
        })
        .collect()
}

fn test_answer(output: &RunOutput, added: &[String]) -> Value {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut answer = match totals(&stdout) {
        Some((passed, failed, ignored)) => {
            let mut list = failures(&stdout);
            let mut answer = json!({ "ok": output.exit_code == Some(0), "compiled": true, "exitCode": output.exit_code, "passed": passed, "failed": failed, "ignored": ignored });
            if list.len() > MAX_ITEMS {
                answer["truncated"] = json!(format!("the first {MAX_ITEMS} of {} failing tests are listed", list.len()));
                list.truncate(MAX_ITEMS);
            }
            answer["failures"] = json!(list);
            // A test binary that crashed (a stack overflow, an abort) prints no `test result`.
            if output.exit_code != Some(0) && failed == 0 {
                answer["note"] = json!(note(&output.stderr));
            }
            answer
        }
        // No test ran: the code did not compile, or cargo failed before.
        None => {
            json!({ "ok": false, "compiled": false, "exitCode": output.exit_code, "passed": 0, "failed": 0, "ignored": 0, "failures": [], "note": note(&output.stderr) })
        }
    };
    if !added.is_empty() {
        answer["envAdded"] = json!(added);
    }
    answer
}
