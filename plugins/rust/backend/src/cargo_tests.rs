//! Native tests of cargo's tools (`build` and `test`, cargo.rs and cargo_answers.rs) against a
//! fake cargo.

use std::collections::HashMap;

use papote_plugin_common::host::{Host, Pipe};
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::{Value, json};

use crate::cargo::{Cargo, MAX_TIMEOUT_S};

/// A fake cargo: answers `locate-project`, `metadata` and the one real command, and records them.
struct FakeCargo {
    /// The project's folder on the host.
    root: &'static str,
    env: HashMap<&'static str, &'static str>,
    result: RunOutput,
    ran: Vec<Request>,
    /// What `cargo metadata` reports (target directory, workspace root); it fails when `None`.
    metadata: Option<(&'static str, &'static str)>,
}

impl FakeCargo {
    fn new(root: &'static str, stdout: &str, stderr: &str, code: i32) -> Self {
        let result = RunOutput { exit_code: Some(code), stdout: stdout.as_bytes().to_vec(), stderr: stderr.as_bytes().to_vec(), ..RunOutput::default() };
        let metadata = if root.starts_with('C') { ("C:\\work\\papote-target", "C:\\work\\app") } else { ("/work/target", "/work/app") };
        Self { root, env: HashMap::new(), result, ran: Vec::new(), metadata: Some(metadata) }
    }

    fn windows() -> Self {
        Self::new("C:/work/app", "", "", 0)
    }

    fn linux(stdout: &str, stderr: &str, code: i32) -> Self {
        Self::new("/work/app", stdout, stderr, code)
    }

    fn real(&self) -> &Request {
        self.ran.iter().rev().find(|request| !matches!(request.args[0].as_str(), "locate-project" | "metadata")).expect("the real command ran")
    }

    fn asked(&self) -> usize {
        self.ran.iter().filter(|request| matches!(request.args[0].as_str(), "locate-project" | "metadata")).count()
    }
}

impl Host for FakeCargo {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        self.ran.push(request.clone());
        Ok(match request.args[0].as_str() {
            "locate-project" => RunOutput { stdout: format!("{}/Cargo.toml\n", self.root).into_bytes(), exit_code: Some(0), ..RunOutput::default() },
            "metadata" => match self.metadata {
                Some((target, root)) => RunOutput {
                    stdout: json!({ "target_directory": target, "workspace_root": root }).to_string().into_bytes(),
                    exit_code: Some(0),
                    ..RunOutput::default()
                },
                None => RunOutput { stderr: b"error: failed to parse manifest".to_vec(), exit_code: Some(101), ..RunOutput::default() },
            },
            _ => self.result.clone(),
        })
    }

    fn spawn(&mut self, _request: &Request) -> Result<Box<dyn Pipe>, RunError> {
        Err(RunError::ProgramMissing("not in tests".into()))
    }

    fn read(&self, path: &str) -> Result<String, String> {
        Err(format!("cannot read {path}"))
    }

    fn exists(&self, _path: &str) -> bool {
        false
    }

    fn env(&self, name: &str) -> Option<String> {
        self.env.get(name).map(|value| (*value).to_owned())
    }
}

fn call(host: &mut FakeCargo, name: &str, arguments: Value) -> Result<Value, String> {
    Cargo::default().call(host, name, &arguments, &Value::Null)
}

fn message(level: &str, text: &str, file: Option<&str>) -> String {
    let spans = file.map(|file| json!([{ "file_name": file, "line_start": 7, "column_start": 3, "is_primary": true }])).unwrap_or(json!([]));
    json!({ "reason": "compiler-message", "message": { "level": level, "message": text, "spans": spans, "code": { "code": "E0308" } } }).to_string()
}

#[test]
fn build_adds_the_flags_and_the_windows_variables_the_sandbox_lacks() {
    let mut host = FakeCargo::windows();
    host.env.insert("windir", "D:\\Win");
    let answer = call(&mut host, "build", json!({ "command": "clippy", "packages": ["a", "b"], "allTargets": true, "denyWarnings": true })).expect("answer");
    let args = host.real().args.join(" ");
    assert!(args.starts_with("clippy -p a -p b --all-targets --message-format=json --offline --target-dir C:/work/papote-target/agent"), "{args}");
    assert!(args.contains("--config env.'ProgramFiles(x86)'='C:\\Program Files (x86)'"), "{args}");
    assert!(args.contains("--config env.'ProgramData'='C:\\ProgramData'"), "{args}");
    assert!(args.contains("--config env.'SystemDrive'='C:'"), "{args}");
    assert!(!args.contains("windir"), "a variable the sandbox has is not overridden: {args}");
    assert!(args.ends_with("-- -D warnings"), "{args}");
    assert_eq!(host.real().cwd.as_deref(), Some("/workspace"));
    assert_eq!(answer["ok"], true);
    assert_eq!(answer["envAdded"], json!(["ProgramFiles(x86)", "ProgramFiles", "ProgramData", "SystemDrive"]));
}

#[test]
fn off_windows_build_and_test_get_the_linker_by_its_path_and_no_variable() {
    for tool in ["build", "test"] {
        let mut host = FakeCargo::linux("", "", 0);
        let answer = call(&mut host, tool, json!({})).expect("answer");
        let args = host.real().args.join(" ");
        assert!(args.contains("--offline --target-dir /work/target/agent --config"), "{args}");
        assert!(
            args.ends_with("--config target.'cfg(all())'.linker='/usr/bin/cc' --config env.COMPILER_PATH='/usr/bin'"),
            "{tool}: the PATH holds no cc: {args}"
        );
        assert!(!args.contains("ProgramFiles"), "{args}");
        assert!(answer.get("envAdded").is_none());
    }
}

#[test]
fn on_windows_the_linker_is_left_to_rustc() {
    let mut host = FakeCargo::windows();
    call(&mut host, "test", json!({})).expect("answer");
    let args = host.real().args.join(" ");
    assert!(!args.contains("linker") && !args.contains("COMPILER_PATH"), "{args}");
}

#[test]
fn build_falls_back_to_target_agent_when_cargo_metadata_fails() {
    let mut host = FakeCargo::linux("", "", 0);
    host.metadata = None;
    call(&mut host, "build", json!({})).expect("answer");
    assert!(host.real().args.join(" ").contains("--offline --target-dir target/agent"));
}

#[test]
fn the_project_is_asked_of_cargo_once() {
    let mut host = FakeCargo::linux("", "", 0);
    let mut cargo = Cargo::default();
    cargo.call(&mut host, "build", &json!({}), &Value::Null).expect("first");
    cargo.call(&mut host, "test", &json!({}), &Value::Null).expect("second");
    assert_eq!(host.asked(), 2, "locate-project and metadata, once: {:?}", host.ran.iter().map(|r| r.args[0].clone()).collect::<Vec<_>>());
    assert_eq!(host.ran.len(), 4);
}

#[test]
fn build_answers_compact_diagnostics_with_the_lsp_tools_paths() {
    let stdout = [
        json!({ "reason": "compiler-artifact" }).to_string(),
        message("error", "mismatched types", Some("src/util.rs")),
        message("error", "mismatched types", Some("src/util.rs")),
        message("warning", "unused variable", Some("/work/deps/helper/src/lib.rs")),
        message("error", "aborting due to 1 previous error", None),
        "not json".to_owned(),
    ]
    .join("\n");
    let mut host = FakeCargo::linux(&stdout, "   Compiling app v0.1.0\n", 101);
    let answer = call(&mut host, "build", json!({})).expect("answer");
    assert_eq!((answer["ok"].clone(), answer["errors"].clone(), answer["warnings"].clone()), (json!(false), json!(1), json!(1)));
    assert_eq!(
        answer["diagnostics"][0],
        json!({ "level": "error", "message": "mismatched types", "path": "src/util.rs", "line": 7, "col": 3, "code": "E0308" })
    );
    assert_eq!(answer["diagnostics"][1]["path"], "/work/deps/helper/src/lib.rs");
    assert_eq!(answer["diagnostics"][1]["external"], true, "a path dependency outside the workspace");
    assert_eq!(answer["diagnostics"].as_array().map(Vec::len), Some(2));
    assert!(answer.get("note").is_none());
}

#[test]
fn a_member_of_a_parent_workspace_gets_paths_relative_to_its_own_folder() {
    let mut host = FakeCargo::linux(&message("error", "e", Some("app/src/lib.rs")), "", 101);
    host.metadata = Some(("/work/target", "/work"));
    let answer = call(&mut host, "build", json!({})).expect("answer");
    assert_eq!(answer["diagnostics"][0]["path"], "src/lib.rs");
    assert!(answer["diagnostics"][0].get("external").is_none());
}

#[test]
fn build_failing_without_a_diagnostic_says_what_cargo_said() {
    let mut host = FakeCargo::linux("", "error: no matching package named `nope` found\n", 101);
    let answer = call(&mut host, "build", json!({})).expect("answer");
    assert_eq!(answer["ok"], false);
    assert!(answer["note"].as_str().unwrap_or_default().contains("no matching package"));
}

#[test]
fn build_refuses_bad_arguments() {
    let mut host = FakeCargo::linux("", "", 0);
    for arguments in [json!({ "command": "clean" }), json!({ "denyWarnings": true }), json!({ "packages": ["--manifest-path"] }), json!({ "target": "x" })] {
        assert!(call(&mut host, "build", arguments).is_err());
    }
    assert!(call(&mut host, "test", json!({ "timeoutSeconds": 600 })).is_err(), "past what a tool call allows");
    assert!(host.ran.is_empty(), "nothing ran");
}

#[test]
fn a_conversation_working_in_another_folder_is_refused() {
    let mut host = FakeCargo::linux("", "", 0);
    let meta = json!({ "papote/workingFolder": "/work/app/.worktrees/fix" });
    let refused = Cargo::default().call(&mut host, "test", &json!({}), &meta).expect_err("refused");
    assert!(refused.contains("papote.run_trimmed") && refused.contains("/work/app/.worktrees/fix"), "{refused}");
    let meta = json!({ "papote/workingFolder": "/work/app/" });
    Cargo::default().call(&mut host, "test", &json!({}), &meta).expect("the workspace's own folder");
}

const TEST_OUTPUT: &str = "running 3 tests
test a ... ok
test b ... FAILED
test c ... ignored

failures:

---- b stdout ----
thread 'b' panicked at src/lib.rs:9:5:
assertion `left == right` failed

failures:
    b

test result: FAILED. 1 passed; 1 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s

running 1 test
test d ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
";

#[test]
fn test_sums_the_counts_and_names_the_failures() {
    let mut host = FakeCargo::linux(TEST_OUTPUT, "", 101);
    let answer = call(&mut host, "test", json!({ "packages": ["app"], "filter": "b", "scope": "lib" })).expect("answer");
    let args = host.real().args.join(" ");
    assert!(args.starts_with("test -p app --lib --no-fail-fast b --offline --target-dir /work/target/agent"), "{args}");
    assert_eq!((answer["passed"].clone(), answer["failed"].clone(), answer["ignored"].clone()), (json!(2), json!(1), json!(1)));
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["failures"].as_array().map(Vec::len), Some(1));
    assert_eq!(answer["failures"][0]["name"], "b");
    assert!(answer["failures"][0]["output"].as_str().unwrap_or_default().starts_with("thread 'b' panicked"));
}

#[test]
fn the_same_test_failing_in_two_binaries_is_two_failures_each_with_its_output() {
    let one = "running 1 test\ntest tests::it_works ... FAILED\n\nfailures:\n\n---- tests::it_works stdout ----\nfirst crate\n\nfailures:\n    tests::it_works\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored\n\n";
    let two = one.replace("first crate", "second crate");
    let mut host = FakeCargo::linux(&format!("{one}{two}"), "", 101);
    let answer = call(&mut host, "test", json!({})).expect("answer");
    assert_eq!(answer["failed"], 2);
    let failures = answer["failures"].as_array().expect("failures");
    assert_eq!(failures.len(), 2);
    assert_eq!((failures[0]["output"].as_str(), failures[1]["output"].as_str()), (Some("first crate"), Some("second crate")));
}

#[test]
fn test_that_does_not_compile_answers_the_errors() {
    let mut host = FakeCargo::linux("", "   Compiling app v0.1.0\nerror[E0308]: mismatched types\n --> src/lib.rs:3:5\n", 101);
    let answer = call(&mut host, "test", json!({})).expect("answer");
    assert_eq!(answer["compiled"], false);
    assert!(answer["note"].as_str().unwrap_or_default().contains("mismatched types"));
    assert!(!answer["note"].as_str().unwrap_or_default().contains("Compiling"));
}

#[test]
fn a_run_fits_in_a_tool_call_and_a_timeout_says_where_to_go() {
    let mut host = FakeCargo::linux("test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n", "", 0);
    let answer = call(&mut host, "test", json!({ "timeoutSeconds": 5 })).expect("answer");
    assert_eq!((answer["ok"].clone(), answer["passed"].clone()), (json!(true), json!(4)));
    assert_eq!(host.real().timeout_ms, Some(5000));
    call(&mut host, "test", json!({})).expect("answer");
    let default = host.real().timeout_ms.expect("a timeout");
    assert!(u64::from(default) <= MAX_TIMEOUT_S * 1000 && MAX_TIMEOUT_S < 120, "{default}");

    let mut host = FakeCargo::linux("", "", 0);
    host.result.timed_out = true;
    let error = call(&mut host, "test", json!({ "timeoutSeconds": 5 })).expect_err("killed");
    assert!(error.contains("stopped after 5 s") && error.contains("papote.run_trimmed"), "{error}");
}

#[test]
fn a_run_is_shown_in_the_tray_until_it_ends_and_the_next_has_its_duration_as_estimate() {
    use papote_plugin_sdk::background::take_sent;
    let sent = || -> Vec<Value> { take_sent().iter().map(|line| serde_json::from_str(line).expect("JSON")).collect() };
    let methods = |sent: &[Value]| -> Vec<String> { sent.iter().map(|message| message["method"].as_str().unwrap_or_default().to_owned()).collect() };
    let mut host = FakeCargo::linux("", "", 0);
    let mut cargo = Cargo::default();
    let arguments = json!({ "packages": ["app"], "filter": "parses" });
    take_sent();

    cargo.call(&mut host, "test", &arguments, &Value::Null).expect("answer");
    let first = sent();
    cargo.call(&mut host, "test", &arguments, &Value::Null).expect("answer");
    let again = sent();
    host.result.timed_out = true;
    cargo.call(&mut host, "build", &json!({}), &Value::Null).expect_err("stopped for time");
    let stopped = sent();

    assert_eq!(methods(&first), ["background.begin", "background.end"], "{first:?}");
    assert_eq!((&first[0]["params"]["label"], &first[0]["params"]["detail"]), (&json!("Running cargo test"), &json!("app, parses")));
    assert!(first[0]["params"].get("estimate").is_none(), "no run before it: {first:?}");
    assert!(again[0]["params"]["estimate"]["remainingMs"].is_u64(), "{again:?}");
    // Another run has no estimate yet, the whole workspace no second line; stopped, it still ends.
    assert_eq!(methods(&stopped), ["background.begin", "background.end"], "{stopped:?}");
    assert_eq!(stopped[0]["params"], json!({ "id": stopped[0]["params"]["id"], "label": "Running cargo check" }));
}
