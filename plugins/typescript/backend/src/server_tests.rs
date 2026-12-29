//! How the server is found and started: one probe and one spawn, both `node`, both in the
//! plugin's folder, never the server's `.cmd` and never in the workspace; the TypeScript beside
//! the server unless the person allows the project's own. (Started for real: `spawn_tests.rs`.)

use std::collections::HashMap;
use std::rc::Rc;

use papote_language_server_plugin::budget;
use papote_language_server_plugin::testing::{FakeHost, fake, output, sent};
use papote_plugin_sdk::programs::{ProgramState, RunOutput};
use serde_json::{Value, json};

use crate::server::{self, PROBE};

const SERVER_JS: &str = "C:/Users/me/AppData/Roaming/npm/node_modules/typescript-language-server/lib/cli.mjs";
const GLOBAL: &str = "C:/Users/me/AppData/Roaming/npm/node_modules/typescript/lib/tsserver.js";

fn printed(server: Value, tsserver: Value) -> String {
    json!({ "root": "C:\\work\\app", "server": server, "tsserver": tsserver }).to_string()
}

/// Starts with `settings`, the probe printing `probe`: the initialization options, or why not,
/// and the host's record.
fn start(settings: Value, probe: Result<RunOutput, papote_plugin_sdk::programs::RunError>) -> (Result<Value, String>, FakeHost) {
    let (pipe, wire) = fake(HashMap::new());
    let mut probe = Some(probe);
    let mut host = FakeHost::new(&[]).programs(move |_| probe.take().expect("one probe")).server(pipe);
    let started = server::start(&mut host, &settings).map(|_| sent(&wire, "initialize").remove(0)["params"]["initializationOptions"].clone());
    (started, host)
}

#[test]
fn the_server_js_is_run_by_node_in_the_plugins_folder_never_its_cmd_in_the_workspace() {
    let (options, host) = start(json!({}), output(Some(0), &printed(json!(SERVER_JS), json!(GLOBAL))));
    assert_eq!(options.expect("started")["tsserver"], json!({ "path": GLOBAL }));
    let asked = host.asked.borrow();
    let probe = &asked.runs[0];
    assert_eq!(
        (probe.program.as_str(), probe.args.clone(), probe.cwd.clone()),
        ("node", vec!["-e".to_owned(), PROBE.to_owned(), "${workspace}".to_owned()], None)
    );
    assert!(!PROBE.contains("cwd"), "the probe never reads the folder it runs in");
    let spawned = &asked.spawns[0];
    assert_eq!(spawned.program, "node", "never the typescript-language-server .cmd");
    assert_eq!(spawned.args, vec![SERVER_JS.to_owned(), "--stdio".to_owned()]);
    assert_eq!(spawned.cwd, None, "in /data, not the workspace");
    assert!(asked.runs.iter().chain(&asked.spawns).all(|request| request.cwd.is_none()));
}

#[test]
fn a_server_or_a_typescript_inside_the_workspace_is_never_run() {
    let (refused, host) =
        start(json!({}), output(Some(0), &printed(json!("C:\\work\\app\\node_modules\\typescript-language-server\\lib\\cli.mjs"), json!(GLOBAL))));
    assert!(refused.expect_err("refused").contains("inside the workspace"));
    assert!(host.asked.borrow().spawns.is_empty());
    let (refused, _) = start(json!({}), output(Some(0), &printed(json!(SERVER_JS), json!("c:/WORK/app/node_modules/typescript/lib/tsserver.js"))));
    assert!(refused.expect_err("refused").contains("npm install -g typescript-language-server typescript"), "the workspace's TypeScript is not the global one");
}

#[test]
fn without_the_server_or_typescript_it_says_what_to_install() {
    let (refused, _) = start(json!({}), output(Some(0), &printed(Value::Null, json!(GLOBAL))));
    let why = refused.expect_err("refused");
    assert!(why.contains("typescript-language-server was not found"));
    // The probe sees only the folders of the recorded programs, not the host's PATH: a server
    // installed elsewhere is found after Detect again, then the panel's Retry.
    let detect = why.find("press Detect again under What it may touch in Settings › Plugins › TypeScript").expect("says Detect again");
    assert!(why[detect..].contains("then press Retry."), "{why}");
    let (refused, _) = start(json!({}), output(Some(0), &printed(json!(SERVER_JS), Value::Null)));
    assert!(refused.expect_err("refused").contains("npm install -g typescript-language-server typescript"));
}

#[test]
fn a_server_not_granted_or_blocked_is_not_said_missing() {
    let no_server = || server::NO_SERVER.to_owned();
    // Ready or missing: the probe's own words stand, as does any other failure.
    assert_eq!(server::unfound(no_server(), ProgramState::Ready), server::NO_SERVER);
    assert_eq!(server::unfound(no_server(), ProgramState::Missing), server::NO_SERVER);
    assert_eq!(server::unfound("boom".to_owned(), ProgramState::Blocked), "boom");
    let grants = "under What it may touch in Settings › Plugins › TypeScript, then press Retry";
    assert_eq!(
        server::unfound(no_server(), ProgramState::NotGranted),
        format!("typescript-language-server is not granted to TypeScript: press Grant again beside program:typescript-language-server {grants}")
    );
    assert_eq!(
        server::unfound(no_server(), ProgramState::Blocked),
        format!("typescript-language-server is blocked for TypeScript: press Unblock beside program:typescript-language-server, then Grant again, {grants}")
    );
}

#[test]
fn a_failing_probe_says_why() {
    let failed = Ok(RunOutput { exit_code: Some(1), stderr: b"SyntaxError: boom".to_vec(), ..RunOutput::default() });
    let (refused, _) = start(json!({}), failed);
    assert!(refused.expect_err("refused").contains("SyntaxError: boom"));
    let (refused, _) = start(json!({}), output(Some(0), "not json"));
    assert!(refused.is_err());
    let (refused, _) = start(json!({}), Ok(RunOutput { timed_out: true, ..RunOutput::default() }));
    assert!(refused.expect_err("refused").contains("too long"));
    let (refused, _) = start(json!({}), Err(papote_plugin_sdk::programs::RunError::ProgramMissing("node".into())));
    assert!(refused.expect_err("refused").contains("node was not found"));
}

#[test]
fn the_projects_own_typescript_only_once_the_person_allows_it() {
    let (options, host) = start(json!({ "useProjectTypescript": true }), output(Some(0), &printed(json!(SERVER_JS), Value::Null)));
    assert_eq!(options.expect("started").get("tsserver"), None);
    assert_eq!(host.asked.borrow().spawns[0].args[0], SERVER_JS, "the server itself is still the global one");
    for value in [json!("true"), json!(1), Value::Null] {
        assert!(!server::uses_project_typescript(&json!({ "useProjectTypescript": value })));
    }
}

#[test]
fn a_start_for_the_editor_fits_its_handler_limit() {
    let asked = budget::within(budget::HANDLER, || {
        let (_, host) = start(json!({}), output(Some(0), &printed(json!(SERVER_JS), json!(GLOBAL))));
        Rc::clone(&host.asked)
    });
    let probe = asked.borrow().runs[0].timeout_ms.expect("a timeout");
    assert!(u64::from(probe) <= budget::HANDLER.as_millis() as u64 && probe <= 10_000, "{probe}");
}
