//! What `<program> --version` shows, in each case.

use super::{Cli, KeptCli, VERSION_TIMEOUT_MS, first_line, is_version};
use papote_plugin_sdk::programs::{ProgramState, Request, RunError, RunOutput};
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
        json!({ "found": true, "state": "ready", "version": "0.98.0", "problem": null, "detectedAt": 5 })
    );
}

#[test]
fn runs_nothing_for_a_program_that_is_not_ready_and_says_which() {
    for (state, word) in [
        (ProgramState::NotGranted, "notGranted"),
        (ProgramState::Missing, "missing"),
        (ProgramState::Blocked, "blocked"),
    ] {
        let never = |_: &Request| -> Result<RunOutput, RunError> {
            panic!("{word}: the program must not be run")
        };
        assert_eq!(
            TOOL.detect(state, never, 5),
            json!({ "found": false, "state": word, "version": null, "problem": null, "detectedAt": 5 })
        );
    }
    let mut asked = Vec::new();
    let ready = TOOL.detect(
        ProgramState::Ready,
        |r| {
            asked.push(r.clone());
            Ok(printed(0, "tool 0.98.0\n", ""))
        },
        5,
    );
    assert_eq!(
        (&ready["state"], &ready["version"]),
        (&json!("ready"), &json!("0.98.0"))
    );
    assert_eq!(asked, [TOOL.version_request()]);
}

#[test]
fn keeps_an_answer_while_the_state_stays_and_never_loops_a_run_that_found_nothing() {
    let mut kept = KeptCli::new(&TOOL);
    let mut runs = 0;
    let mut gone = |_: &Request| -> Result<RunOutput, RunError> {
        runs += 1;
        Err(RunError::ProgramMissing("tool".into()))
    };
    // Ready by its state, yet the run finds nothing: kept with `ready`, not run again.
    let first = kept.answer(ProgramState::Ready, false, &mut gone, 5);
    assert_eq!(first["state"], "missing");
    assert_eq!(kept.answer(ProgramState::Ready, false, &mut gone, 6), first);
    assert_eq!(runs, 1);
    let never = |_: &Request| -> Result<RunOutput, RunError> { panic!("not ready: no run") };
    let blocked = kept.answer(ProgramState::Blocked, false, never, 7);
    assert_eq!(
        (&blocked["state"], &blocked["detectedAt"]),
        (&json!("blocked"), &json!(7))
    );
    let back = kept.answer(
        ProgramState::Ready,
        false,
        |_| Ok(printed(0, "tool 1.0.0", "")),
        8,
    );
    assert_eq!(
        (&back["version"], &back["detectedAt"]),
        (&json!("1.0.0"), &json!(8))
    );
}

#[test]
fn says_not_found_and_why_the_version_could_not_be_read() {
    let at = 5;
    let missing = TOOL.inspect(Err(RunError::ProgramMissing("tool".into())), at);
    assert_eq!(
        (&missing["found"], &missing["state"], &missing["problem"]),
        (&json!(false), &json!("missing"), &Value::Null)
    );
    // A grant taken back between the query and the run: the state, never the runner's sentence.
    let refused = TOOL.inspect(Err(RunError::NotGranted("no".into())), at);
    assert_eq!(
        (&refused["found"], &refused["state"], &refused["problem"]),
        (&json!(false), &json!("notGranted"), &Value::Null)
    );
    let busy = TOOL.inspect(Err(RunError::Busy), at);
    assert_eq!(
        (&busy["found"], &busy["state"]),
        (&json!(true), &json!("ready"))
    );
    assert!(busy["problem"].as_str().unwrap().contains("too many tool"));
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
