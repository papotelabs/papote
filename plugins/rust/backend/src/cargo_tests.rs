//! Native tests of cargo's tools (`build` and `test`, cargo.rs) against a fake cargo.

use std::collections::HashMap;

use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::json;

use crate::cargo;
use crate::host::{Host, Pipe};

const ROOT: &str = "C:/work/app";

/// A fake cargo: answers `-vV`, `locate-project`, `metadata` and the one real command, and
/// records them.
struct FakeCargo {
    host_line: &'static str,
    env: HashMap<&'static str, &'static str>,
    result: RunOutput,
    ran: Vec<Request>,
    /// The target directory `cargo metadata` reports; it fails when `None`.
    target_directory: Option<&'static str>,
}

impl FakeCargo {
    fn new(host_line: &'static str, stdout: &str, stderr: &str, code: i32) -> Self {
        let result = RunOutput { exit_code: Some(code), stdout: stdout.as_bytes().to_vec(), stderr: stderr.as_bytes().to_vec(), ..RunOutput::default() };
        Self { host_line, env: HashMap::new(), result, ran: Vec::new(), target_directory: Some("C:\\work\\papote-target") }
    }

    fn real(&self) -> &Request {
        self.ran.iter().find(|request| !matches!(request.args[0].as_str(), "-vV" | "locate-project" | "metadata")).expect("the real command ran")
    }

    fn metadata(&self) -> RunOutput {
        match self.target_directory {
            Some(dir) => RunOutput { stdout: json!({ "target_directory": dir }).to_string().into_bytes(), exit_code: Some(0), ..RunOutput::default() },
            None => RunOutput { stderr: b"error: failed to parse manifest".to_vec(), exit_code: Some(101), ..RunOutput::default() },
        }
    }
}

impl Host for FakeCargo {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        self.ran.push(request.clone());
        Ok(match request.args[0].as_str() {
            "-vV" => RunOutput { stdout: format!("cargo 1.90.0\nhost: {}\n", self.host_line).into_bytes(), exit_code: Some(0), ..RunOutput::default() },
            "locate-project" => RunOutput { stdout: format!("{ROOT}/Cargo.toml\n").into_bytes(), exit_code: Some(0), ..RunOutput::default() },
            "metadata" => self.metadata(),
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

fn message(level: &str, text: &str, file: Option<&str>) -> String {
    let spans = file.map(|file| json!([{ "file_name": file, "line_start": 7, "column_start": 3, "is_primary": true }])).unwrap_or(json!([]));
    json!({ "reason": "compiler-message", "message": { "level": level, "message": text, "spans": spans, "code": { "code": "E0308" } } }).to_string()
}

#[test]
fn build_adds_the_flags_and_the_windows_variables_the_sandbox_lacks() {
    let mut host = FakeCargo::new("x86_64-pc-windows-msvc", "", "", 0);
    host.env.insert("windir", "D:\\Win");
    let answer =
        cargo::call(&mut host, "build", &json!({ "command": "clippy", "packages": ["a", "b"], "allTargets": true, "denyWarnings": true })).expect("answer");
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
fn build_adds_no_variable_off_windows() {
    let mut host = FakeCargo::new("x86_64-unknown-linux-gnu", "", "", 0);
    let answer = cargo::call(&mut host, "build", &json!({})).expect("answer");
    let args = host.real().args.join(" ");
    assert!(args.starts_with("check --message-format=json --offline --target-dir C:/work/papote-target/agent"), "{args}");
    assert!(!args.contains("--config"), "{args}");
    assert!(answer.get("envAdded").is_none());
}

#[test]
fn build_falls_back_to_target_agent_when_cargo_metadata_fails() {
    let mut host = FakeCargo::new("x86_64-unknown-linux-gnu", "", "", 0);
    host.target_directory = None;
    cargo::call(&mut host, "build", &json!({})).expect("answer");
    let args = host.real().args.join(" ");
    assert!(args.contains("--offline --target-dir target/agent"), "{args}");
}

#[test]
fn build_answers_compact_diagnostics_not_the_log() {
    let stdout = [
        json!({ "reason": "compiler-artifact" }).to_string(),
        message("error", "mismatched types", Some("src/util.rs")),
        message("error", "mismatched types", Some("src/util.rs")),
        message("warning", "unused variable", Some("src/main.rs")),
        message("error", "aborting due to 1 previous error", None),
        "not json".to_owned(),
    ]
    .join("\n");
    let mut host = FakeCargo::new("x86_64-unknown-linux-gnu", &stdout, "   Compiling app v0.1.0\n", 101);
    let answer = cargo::call(&mut host, "build", &json!({})).expect("answer");
    assert_eq!((answer["ok"].clone(), answer["errors"].clone(), answer["warnings"].clone()), (json!(false), json!(1), json!(1)));
    assert_eq!(
        answer["diagnostics"][0],
        json!({ "level": "error", "message": "mismatched types", "path": "src/util.rs", "line": 7, "col": 3, "code": "E0308" })
    );
    assert_eq!(answer["diagnostics"].as_array().map(Vec::len), Some(2));
    assert!(answer.get("note").is_none());
}

#[test]
fn build_failing_without_a_diagnostic_says_what_cargo_said() {
    let mut host = FakeCargo::new("x86_64-unknown-linux-gnu", "", "error: no matching package named `nope` found\n", 101);
    let answer = cargo::call(&mut host, "build", &json!({})).expect("answer");
    assert_eq!(answer["ok"], false);
    assert!(answer["note"].as_str().unwrap_or_default().contains("no matching package"));
}

#[test]
fn build_refuses_bad_arguments() {
    let mut host = FakeCargo::new("x86_64-unknown-linux-gnu", "", "", 0);
    assert!(cargo::call(&mut host, "build", &json!({ "command": "clean" })).is_err());
    assert!(cargo::call(&mut host, "build", &json!({ "denyWarnings": true })).is_err());
    assert!(cargo::call(&mut host, "build", &json!({ "packages": ["--manifest-path"] })).is_err());
    assert!(cargo::call(&mut host, "build", &json!({ "target": "x" })).is_err());
    assert!(host.ran.is_empty(), "nothing ran");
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
    let mut host = FakeCargo::new("x86_64-unknown-linux-gnu", TEST_OUTPUT, "", 101);
    let answer = cargo::call(&mut host, "test", &json!({ "packages": ["app"], "filter": "b", "scope": "lib" })).expect("answer");
    let args = host.real().args.join(" ");
    assert!(args.starts_with("test -p app --lib --no-fail-fast b --offline --target-dir C:/work/papote-target/agent"), "{args}");
    assert_eq!((answer["passed"].clone(), answer["failed"].clone(), answer["ignored"].clone()), (json!(2), json!(1), json!(1)));
    assert_eq!(answer["ok"], false);
    assert_eq!(answer["failures"].as_array().map(Vec::len), Some(1));
    assert_eq!(answer["failures"][0]["name"], "b");
    assert!(answer["failures"][0]["output"].as_str().unwrap_or_default().starts_with("thread 'b' panicked"));
}

#[test]
fn test_that_does_not_compile_answers_the_errors() {
    let mut host = FakeCargo::new("x86_64-unknown-linux-gnu", "", "   Compiling app v0.1.0\nerror[E0308]: mismatched types\n --> src/lib.rs:3:5\n", 101);
    let answer = cargo::call(&mut host, "test", &json!({})).expect("answer");
    assert_eq!(answer["compiled"], false);
    assert!(answer["note"].as_str().unwrap_or_default().contains("mismatched types"));
    assert!(!answer["note"].as_str().unwrap_or_default().contains("Compiling"));
}

#[test]
fn test_passing_and_a_timeout() {
    let mut host = FakeCargo::new("x86_64-unknown-linux-gnu", "test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n", "", 0);
    let answer = cargo::call(&mut host, "test", &json!({ "timeoutSeconds": 5 })).expect("answer");
    assert_eq!((answer["ok"].clone(), answer["passed"].clone()), (json!(true), json!(4)));
    assert_eq!(host.real().timeout_ms, Some(5000));

    let mut host = FakeCargo::new("x86_64-unknown-linux-gnu", "", "", 0);
    host.result.timed_out = true;
    let error = cargo::call(&mut host, "test", &json!({ "timeoutSeconds": 5 })).expect_err("killed");
    assert!(error.contains("killed after 5 s"), "{error}");
}
