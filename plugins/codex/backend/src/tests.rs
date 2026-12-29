//! The protocol against a stand-in host: `codex --version` read in each case, the handlers, a
//! failure of one source leaving the other's handler answering, and what every CLI provider's
//! plugin shares (the status read, the settings: `papote-cli-provider-plugin`'s scenarios).

use crate::cli::{CLI, PROGRAM, version_of};
use crate::plugin::{Codex, Host};
use crate::service_status::SUMMARY_URL;
use papote_cli_provider_plugin::testing::{self, MINOR_SUMMARY, Net, Rig, ask};
use papote_plugin_sdk::programs::{ProgramState, Request, RunError, RunOutput};
use serde_json::json;
use std::cell::RefCell;
use std::rc::Rc;

fn printed(code: i32, stdout: &str, stderr: &str) -> RunOutput {
    RunOutput {
        exit_code: Some(code),
        stdout: stdout.as_bytes().to_vec(),
        stderr: stderr.as_bytes().to_vec(),
        ..RunOutput::default()
    }
}

struct Fake {
    state: ProgramState,
    run: Result<RunOutput, RunError>,
    runs: Vec<Request>,
}

impl Default for Fake {
    fn default() -> Self {
        Fake {
            state: ProgramState::Ready,
            run: Ok(printed(0, "codex-cli 0.98.0\n", "")),
            runs: Vec::new(),
        }
    }
}

/// The fake, shared between the plugin and the test that changes it between messages.
#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Fake>>);

impl Host for Shared {
    fn program_state(&mut self, name: &str) -> ProgramState {
        assert_eq!(name, PROGRAM);
        self.0.borrow().state
    }
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        let mut fake = self.0.borrow_mut();
        fake.runs.push(request.clone());
        fake.run.clone()
    }
}

struct Setup {
    host: Shared,
    net: Net,
}

impl Setup {
    fn of(fake: Fake) -> Self {
        Setup {
            host: Shared(Rc::new(RefCell::new(fake))),
            ..Setup::ready()
        }
    }
}

impl Rig for Setup {
    type Plugin = Codex;
    const URL: &'static str = SUMMARY_URL;
    const HOST: &'static str = "status.openai.com";

    fn page() -> Vec<u8> {
        MINOR_SUMMARY.as_bytes().to_vec()
    }
    fn with_net(net: Net) -> Self {
        Setup {
            host: Shared::default(),
            net,
        }
    }
    fn net(&self) -> &Net {
        &self.net
    }
    fn plugin(&self) -> Codex {
        Codex::new(Box::new(self.host.clone()), Box::new(self.net.clone()))
    }
}

#[test]
fn serves_the_protocol_every_cli_provider_serves() {
    testing::protocol::<Setup>("codex");
}

#[test]
fn reads_the_version_codex_prints() {
    assert_eq!(version_of(b"codex-cli 0.98.0\n").as_deref(), Some("0.98.0"));
    assert_eq!(
        version_of(b"codex-cli v0.99.0-alpha.2").as_deref(),
        Some("0.99.0-alpha.2")
    );
    assert_eq!(version_of(b"codex-cli"), None);
    assert_eq!(
        version_of(b"codex 1.2<script>"),
        None,
        "only a version's characters"
    );
}

#[test]
fn runs_only_codex_version() {
    let r = CLI.version_request();
    assert_eq!(
        (r.program.as_str(), r.args.as_slice()),
        (PROGRAM, ["--version".to_owned()].as_slice())
    );
}

#[test]
fn never_runs_a_codex_that_is_not_granted_or_not_there() {
    for (state, word) in [
        (ProgramState::NotGranted, "notGranted"),
        (ProgramState::Missing, "missing"),
    ] {
        let setup = Setup::of(Fake {
            state,
            ..Fake::default()
        });
        let mut s = setup.started();
        for params in [json!({}), json!({ "refresh": true })] {
            let cli = ask(&mut s, "cli.inspect", params)["result"]["cli"].clone();
            assert_eq!(
                cli,
                json!({ "found": false, "state": word, "version": null, "problem": null, "detectedAt": 1_000_000 })
            );
        }
        assert!(setup.host.0.borrow().runs.is_empty(), "{word}: no run");
    }
}

#[test]
fn runs_codex_once_and_again_on_refresh() {
    let setup = Setup::ready();
    let mut s = setup.started();
    let first = ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(first["result"]["cli"]["version"], "0.98.0");
    assert_eq!(first["result"]["cli"]["detectedAt"], 1_000_000);
    setup.net.advance(1);
    ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(setup.host.0.borrow().runs.len(), 1, "the detection is kept");
    setup.host.0.borrow_mut().run = Err(RunError::ProgramMissing("gone".into()));
    let again = ask(&mut s, "cli.inspect", json!({ "refresh": true }));
    assert_eq!(again["result"]["cli"]["found"], false);
    assert_eq!(again["result"]["cli"]["detectedAt"], 1_000_001);
    assert_eq!(setup.host.0.borrow().runs.len(), 2);
    let bad = ask(&mut s, "cli.inspect", json!({ "refresh": "yes" }));
    assert_eq!(bad["error"]["code"], -32602);
}

#[test]
fn detects_again_when_the_programs_state_changes_and_once_while_it_stays() {
    let setup = Setup::of(Fake {
        state: ProgramState::Missing,
        ..Fake::default()
    });
    let mut s = setup.started();
    // (the state Papote reports, the answer's state, runs so far, when the answer was detected):
    // the clock moves on 1 ms before each call; an unchanged state answers the kept detection.
    let steps = [
        (ProgramState::Missing, "missing", 0, 1_000_001),
        (ProgramState::Blocked, "blocked", 0, 1_000_002),
        (ProgramState::Ready, "ready", 1, 1_000_003),
        (ProgramState::Ready, "ready", 1, 1_000_003),
        (ProgramState::Blocked, "blocked", 1, 1_000_005),
    ];
    for (state, word, runs, at) in steps {
        setup.host.0.borrow_mut().state = state;
        setup.net.advance(1);
        let cli = ask(&mut s, "cli.inspect", json!({}))["result"]["cli"].clone();
        assert_eq!(
            (
                &cli["state"],
                &cli["detectedAt"],
                setup.host.0.borrow().runs.len()
            ),
            (&json!(word), &json!(at), runs),
        );
    }
}

#[test]
fn the_cli_answer_holds_no_sign_in_and_nothing_codex_printed_but_its_version() {
    let setup = Setup::of(Fake {
        run: Ok(printed(
            0,
            "codex-cli 0.98.0\nLogged in using an API key - sk-proj-***ABCDE",
            "",
        )),
        ..Fake::default()
    });
    let mut s = setup.started();
    let cli = ask(&mut s, "cli.inspect", json!({}));
    let text = cli.to_string();
    assert!(!text.contains("sk-"), "{text}");
    let mut keys: Vec<&String> = cli["result"]["cli"].as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["detectedAt", "found", "problem", "state", "version"]);
}

#[test]
fn a_failed_run_leaves_the_service_status_answering() {
    let setup = Setup::of(Fake {
        run: Err(RunError::Busy),
        ..Fake::default()
    });
    let mut s = setup.started();
    let cli = ask(&mut s, "cli.inspect", json!({}));
    assert!(
        cli["result"]["cli"]["problem"]
            .as_str()
            .unwrap()
            .contains("too many codex")
    );
    let status = ask(&mut s, "status.read", json!({}));
    assert_eq!(status["result"]["status"]["indicator"], "minor");
}

#[test]
fn a_failed_status_page_leaves_the_cli_answering() {
    let setup = Setup::with_net(Net::new(
        SUMMARY_URL,
        Err("refused by the Papote sandbox: status.openai.com".into()),
    ));
    let mut s = setup.started();
    assert!(ask(&mut s, "status.read", json!({})).get("error").is_some());
    assert_eq!(
        ask(&mut s, "cli.inspect", json!({}))["result"]["cli"]["found"],
        true
    );
}
