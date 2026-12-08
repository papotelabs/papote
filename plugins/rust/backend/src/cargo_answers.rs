//! cargo's output read into the answers of `build` and `test`: compact diagnostics, with paths as
//! the LSP tools give them; counts; each failing test with the first lines of its output.

use papote_plugin_sdk::programs::RunOutput;
use serde_json::{Value, json};

use crate::cargo::Project;
use crate::paths;

/// The diagnostics and failing tests listed at most.
pub const MAX_ITEMS: usize = 50;
/// The lines of a failing test's output kept.
const FAILURE_LINES: usize = 15;
/// The lines of cargo's own text kept when it printed no diagnostic.
const NOTE_LINES: usize = 20;

/// The first lines of cargo's own text, without its progress lines.
fn note(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with("Compiling")).take(NOTE_LINES).collect();
    lines.join("\n")
}

/// A compact diagnostic of a `compiler-message`, or `None` for a summary or a note. Its `path`
/// is relative to the workspace, or the host path with `external: true` (a path dependency).
fn diagnostic(message: &Value, project: &Project) -> Option<Value> {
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
            let (path, external) = paths::cargo_place(&project.root, &project.cargo_root, span["file_name"].as_str().unwrap_or_default());
            item["path"] = json!(path);
            if external {
                item["external"] = json!(true);
            }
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

pub fn build_answer(output: &RunOutput, command: &str, added: &[String], project: &Project) -> Value {
    let mut items: Vec<Value> = Vec::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else { continue };
        if value["reason"] != "compiler-message" {
            continue;
        }
        if let Some(item) = value.get("message").and_then(|message| diagnostic(message, project))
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

/// A failing test: the test binary it ran in (each `running N tests` line starts one), its
/// name and its output's lines.
struct Failure<'a> {
    binary: usize,
    name: String,
    lines: Vec<&'a str>,
}

/// Each failing test's name and the first lines of its output, from the `---- name stdout ----`
/// sections. A name with no section (it printed nothing) is kept with no output. The same name
/// failing in two test binaries (`tests::it_works` in two crates) is two failures.
fn failures(text: &str) -> Vec<Value> {
    let mut found: Vec<Failure<'_>> = Vec::new();
    let mut binary = 0;
    let mut current: Option<usize> = None;
    let entry = |found: &mut Vec<Failure<'_>>, binary: usize, name: &str| {
        found.iter().position(|failure| failure.binary == binary && failure.name == name).unwrap_or_else(|| {
            found.push(Failure { binary, name: name.to_owned(), lines: Vec::new() });
            found.len() - 1
        })
    };
    for line in text.lines() {
        if line.starts_with("running ") && (line.ends_with(" test") || line.ends_with(" tests")) {
            binary += 1;
            current = None;
        } else if let Some(name) = line.strip_prefix("---- ").and_then(|rest| rest.strip_suffix(" stdout ----")) {
            // The `test b ... FAILED` line came first and made the entry.
            current = Some(entry(&mut found, binary, name));
        } else if line == "failures:" || line.starts_with("test result:") {
            current = None;
        } else if let Some(name) = line.strip_prefix("test ").and_then(|rest| rest.strip_suffix(" ... FAILED")) {
            entry(&mut found, binary, name);
            current = None;
        } else if let Some(index) = current {
            found[index].lines.push(line);
        }
    }
    found
        .into_iter()
        .map(|failure| {
            let lines: Vec<&str> = failure.lines.into_iter().skip_while(|line| line.trim().is_empty()).take(FAILURE_LINES + 1).collect();
            let cut = lines.len() > FAILURE_LINES;
            let mut output = lines.into_iter().take(FAILURE_LINES).collect::<Vec<_>>().join("\n").trim_end().to_owned();
            if cut {
                output.push_str("\n…");
            }
            json!({ "name": failure.name, "output": output })
        })
        .collect()
}

pub fn test_answer(output: &RunOutput, added: &[String]) -> Value {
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
