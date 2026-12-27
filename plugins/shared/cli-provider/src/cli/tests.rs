//! What `<program> --version` shows, in each case.

use super::{Cli, VERSION_TIMEOUT_MS, first_line, is_version};
use papote_plugin_sdk::programs::{RunError, RunOutput};
use serde_json::{Value, json};

const _: () = assert!(VERSION_TIMEOUT_MS < 15_000, "within the handler's 15 s");

const TOOL: Cli = Cli::new("tool", "Tool", |stdout| {
    String::from_utf8_lossy(stdout)
        .split_whitespace()
        .find(|w| is_version(w))
        .map(str::to_owned)
});

fn printed(code: i32, stdout: &str, stderr: &str) -> RunOutput {
    RunOutput {
        exit_code: Some(code),
        stdout: stdout.as_bytes().to_vec(),
        stderr: stderr.as_bytes().to_vec(),
        ..RunOutput::default()
    }
}

#[test]
fn runs_only_the_programs_version_within_the_handlers_limit() {
    let r = TOOL.version_request();
    assert_eq!(
        (r.program.as_str(), r.args.as_slice()),
        ("tool", ["--version".to_owned()].as_slice())
    );
    assert_eq!(r.timeout_ms, Some(VERSION_TIMEOUT_MS));
    assert_eq!(r.cwd, None);
    assert!(r.env.is_empty());
}

#[test]
fn says_the_version_it_printed() {
    assert_eq!(
        TOOL.inspect(Ok(printed(0, "tool 0.98.0\n", "")), 5),
        json!({ "found": true, "version": "0.98.0", "problem": null, "detectedAt": 5 })
    );
}

#[test]
fn says_not_found_and_why_the_version_could_not_be_read() {
    let at = 5;
    let missing = TOOL.inspect(Err(RunError::ProgramMissing("tool".into())), at);
    assert_eq!(
        (&missing["found"], &missing["problem"]),
        (&json!(false), &Value::Null)
    );
    let refused = TOOL.inspect(Err(RunError::NotGranted("no".into())), at);
    assert_eq!(refused["found"], false);
    assert!(
        refused["problem"]
            .as_str()
            .unwrap()
            .contains("not among the programs granted")
    );
    let failed = TOOL.inspect(Ok(printed(2, "", "\n  boom\u{7}\nmore")), at);
    assert_eq!(failed["found"], true);
    assert_eq!(
        failed["problem"],
        "tool --version ended with exit code 2: boom"
    );
    let stopped = RunOutput {
        exit_code: None,
        ..RunOutput::default()
    };
    assert_eq!(
        TOOL.inspect(Ok(stopped), at)["problem"],
        "tool --version was stopped"
    );
    let slow = RunOutput {
        timed_out: true,
        ..RunOutput::default()
    };
    assert_eq!(
        TOOL.inspect(Ok(slow), at)["problem"],
        format!(
            "tool --version did not answer within {} s",
            VERSION_TIMEOUT_MS / 1000
        )
    );
    assert_eq!(
        TOOL.inspect(Ok(printed(0, "hello", "")), at)["problem"],
        "tool --version printed no version"
    );
}

#[test]
fn a_version_is_made_only_of_the_characters_a_version_has() {
    assert!(is_version("0.98.0"));
    assert!(is_version("0.99.0-alpha.2+build"));
    assert!(!is_version("1"));
    assert!(!is_version("1.2<script>"));
    assert!(!is_version(&format!("1.{}", "0".repeat(64))));
}

#[test]
fn keeps_the_first_line_that_says_something_cut_short() {
    assert_eq!(
        first_line(&"x".repeat(400).into_bytes())
            .unwrap()
            .chars()
            .count(),
        301
    );
    assert_eq!(
        first_line(&"é".repeat(400).into_bytes())
            .unwrap()
            .chars()
            .count(),
        301
    );
    assert_eq!(first_line(b" \n\t\n"), None);
    assert_eq!(first_line(b"\n a\x07b \nc").as_deref(), Some("ab"));
}
