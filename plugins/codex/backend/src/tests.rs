//! The protocol against a stand-in host: `codex --version` read in each case, the status page's
//! parsing, the handlers, the shared status read, the settings, and a failure of one source
//! leaving the other's handler answering.

use crate::cli::{self, PROGRAM, VERSION_TIMEOUT_MS, first_line, inspect, version_of};
use crate::plugin::{
    Codex, GET_TOTAL, Host, REFRESH_DEFAULT, REFRESH_MAX, REFRESH_MIN, SHARE_MS, refresh_minutes,
};
use crate::service_status::{PAGE_URL, SUMMARY_URL, parse};
use papote_plugin_sdk::Server;
use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

/// The shape status.openai.com answered on 2026-12-17 (cut): no `group`, no `incidents` key
/// while nothing is open, the page's address with a slash after it.
const QUIET: &str = r#"{
  "page": { "id": "x", "name": "OpenAI", "url": "https://status.openai.com/", "updated_at": "2026-12-10T17:49:04Z" },
  "status": { "description": "All Systems Operational", "indicator": "none" },
  "components": [
    { "id": "a", "name": "Responses", "status": "operational", "position": 1 },
    { "id": "b", "name": "Chat Completions", "status": "operational", "position": 0 },
    { "id": "c", "name": "Codex in ChatGPT Desktop", "status": "operational", "position": 17 }
  ]
}"#;

const TROUBLED: &str = r#"{
  "page": { "url": "https://status.openai.com/", "updated_at": "2026-12-17T14:28:00Z" },
  "status": { "indicator": "minor", "description": "Partially Degraded Service" },
  "components": [
    { "name": "Codex", "status": "degraded_performance", "position": 3 },
    { "name": "Responses", "status": "operational", "position": 1 },
    { "name": "Hidden while fine", "status": "operational", "position": 2, "only_show_if_degraded": true },
    { "name": "A group", "status": "operational", "position": 0, "group": true },
    { "name": "Login", "status": "partial_outage", "position": 2 }
  ],
  "incidents": [
    { "name": "Elevated errors on Codex", "status": "identified", "impact": "minor", "shortlink": "https://status.openai.com/incidents/1",
      "updated_at": "2026-12-17T14:31:00Z",
      "incident_updates": [ { "body": "Newest" }, { "body": "Oldest" } ] }
  ]
}"#;

fn printed(code: i32, stdout: &str, stderr: &str) -> RunOutput {
    RunOutput {
        exit_code: Some(code),
        stdout: stdout.as_bytes().to_vec(),
        stderr: stderr.as_bytes().to_vec(),
        ..RunOutput::default()
    }
}

struct Fake {
    run: Result<RunOutput, RunError>,
    page: Result<(u16, Vec<u8>), String>,
    settings: Result<String, String>,
    now: u64,
    runs: Vec<Request>,
    fetched: usize,
}

impl Default for Fake {
    fn default() -> Self {
        Fake {
            run: Ok(printed(0, "codex-cli 0.98.0\n", "")),
            page: Ok((200, TROUBLED.as_bytes().to_vec())),
            settings: Ok("{}".into()),
            now: 1_000_000,
            runs: Vec::new(),
            fetched: 0,
        }
    }
}

/// The fake, shared between the plugin and the test that changes it between messages.
#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Fake>>);

impl Host for Shared {
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError> {
        let mut fake = self.0.borrow_mut();
        fake.runs.push(request.clone());
        fake.run.clone()
    }
    fn get(&mut self, url: &str, _max: usize) -> Result<(u16, Vec<u8>), String> {
        assert_eq!(url, SUMMARY_URL);
        let mut fake = self.0.borrow_mut();
        fake.fetched += 1;
        fake.page.clone()
    }
    fn now_ms(&mut self) -> u64 {
        self.0.borrow().now
    }
}

fn shared(fake: Fake) -> Shared {
    Shared(Rc::new(RefCell::new(fake)))
}

/// A server of the plugin, as Papote restarts it: no settings known yet, those of the fake asked.
fn server(host: &Shared) -> Server<Codex> {
    let settings = host.0.borrow().settings.clone();
    Server::new(Codex::new(Box::new(host.clone()))).with_settings(move || settings.clone())
}

fn ask(server: &mut Server<Codex>, method: &str, params: Value) -> Value {
    let message =
        json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }).to_string();
    let answer: Value = serde_json::from_str(&server.handle(&message).expect("an answer")).unwrap();
    assert_eq!(answer["id"], 7);
    assert!(
        answer.get("result").is_some() != answer.get("error").is_some(),
        "one of result and error: {answer}"
    );
    answer
}

fn started(host: &Shared) -> Server<Codex> {
    let mut s = server(host);
    ask(
        &mut s,
        "initialize",
        json!({ "_meta": { "papote/settings": { "statusRefreshMinutes": 5 } } }),
    );
    s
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
fn says_why_codex_could_not_be_read() {
    let at = 5;
    let ok = inspect(Ok(printed(0, "codex-cli 0.98.0", "")), at);
    assert_eq!(
        ok,
        json!({ "found": true, "version": "0.98.0", "problem": null, "detectedAt": 5 })
    );
    let missing = inspect(Err(RunError::ProgramMissing("codex".into())), at);
    assert_eq!(
        (&missing["found"], &missing["problem"]),
        (&json!(false), &Value::Null)
    );
    let refused = inspect(Err(RunError::NotGranted("no".into())), at);
    assert_eq!(refused["found"], false);
    assert!(
        refused["problem"]
            .as_str()
            .unwrap()
            .contains("not among the programs granted")
    );
    let failed = inspect(Ok(printed(2, "", "\n  boom\u{7}\nmore")), at);
    assert_eq!(failed["found"], true);
    assert_eq!(
        failed["problem"],
        "codex --version ended with exit code 2: boom"
    );
    let slow = RunOutput {
        timed_out: true,
        ..RunOutput::default()
    };
    assert_eq!(
        inspect(Ok(slow), at)["problem"],
        format!(
            "codex --version did not answer within {} s",
            VERSION_TIMEOUT_MS / 1000
        )
    );
    assert_eq!(
        inspect(Ok(printed(0, "hello", "")), at)["problem"],
        "codex --version printed no version"
    );
    assert_eq!(
        first_line(&"x".repeat(400).into_bytes())
            .unwrap()
            .chars()
            .count(),
        301
    );
}

#[test]
fn runs_only_codex_version_within_the_handlers_limit() {
    let r = cli::version_request();
    assert_eq!(
        (r.program.as_str(), r.args.as_slice()),
        (PROGRAM, ["--version".to_owned()].as_slice())
    );
    assert!(r.timeout_ms.unwrap() < 15_000);
    assert_eq!(r.cwd, None);
    assert!(r.env.is_empty());
}

#[test]
fn parses_the_services_as_the_page_shows_them() {
    let s = parse(TROUBLED.as_bytes()).unwrap();
    assert_eq!(s["indicator"], "minor");
    assert_eq!(s["description"], "Partially Degraded Service");
    assert_eq!(s["url"], "https://status.openai.com/");
    let names: Vec<&str> = s["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["Responses", "Login", "Codex"],
        "no group, none hidden while fine, by position"
    );
    let incident = &s["incidents"][0];
    assert_eq!(incident["url"], "https://status.openai.com/incidents/1");
    assert_eq!(incident["latestUpdate"], "Newest");
}

#[test]
fn reads_the_page_as_openai_publishes_it_with_no_incident_key() {
    let s = parse(QUIET.as_bytes()).unwrap();
    assert_eq!(s["indicator"], "none");
    assert_eq!(s["incidents"], json!([]));
    assert_eq!(s["updatedAt"], "2026-12-10T17:49:04Z");
    assert_eq!(s["components"][0]["name"], "Chat Completions");
    assert_eq!(s["components"].as_array().unwrap().len(), 3);
}

#[test]
fn refuses_what_is_not_a_summary_and_drops_addresses_that_are_not_https() {
    assert!(parse(b"<html>").unwrap_err().contains("no JSON"));
    assert!(parse(b"{}").unwrap_err().contains("no status"));
    let s = parse(
        br#"{ "page": { "url": "javascript:x" }, "status": { "indicator": "none" },
        "incidents": [ { "name": "i", "shortlink": "http://x" } ] }"#,
    )
    .unwrap();
    assert_eq!(s["url"], PAGE_URL);
    assert_eq!(s["incidents"][0]["url"], Value::Null);
}

#[test]
fn runs_codex_once_and_again_on_look_again() {
    let host = shared(Fake::default());
    let mut s = started(&host);
    let first = ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(first["result"]["cli"]["version"], "0.98.0");
    assert_eq!(first["result"]["cli"]["detectedAt"], 1_000_000);
    host.0.borrow_mut().now += 1;
    ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(host.0.borrow().runs.len(), 1, "the detection is kept");
    host.0.borrow_mut().run = Err(RunError::ProgramMissing("gone".into()));
    let again = ask(&mut s, "cli.inspect", json!({ "refresh": true }));
    assert_eq!(again["result"]["cli"]["found"], false);
    assert_eq!(again["result"]["cli"]["detectedAt"], 1_000_001);
    assert_eq!(host.0.borrow().runs.len(), 2);
    let bad = ask(&mut s, "cli.inspect", json!({ "refresh": "yes" }));
    assert_eq!(bad["error"]["code"], -32602);
}

#[test]
fn the_cli_answer_holds_no_sign_in_and_nothing_codex_printed_but_its_version() {
    let host = shared(Fake {
        run: Ok(printed(
            0,
            "codex-cli 0.98.0\nLogged in using an API key - sk-proj-***ABCDE",
            "",
        )),
        ..Fake::default()
    });
    let mut s = started(&host);
    let cli = ask(&mut s, "cli.inspect", json!({}));
    let text = cli.to_string();
    assert!(!text.contains("sk-"), "{text}");
    let mut keys: Vec<&String> = cli["result"]["cli"].as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(keys, ["detectedAt", "found", "problem", "version"]);
}

#[test]
fn the_total_budget_of_a_get_fits_in_the_handlers_limit() {
    assert!(GET_TOTAL < std::time::Duration::from_secs(15));
}

#[test]
fn a_failed_run_leaves_the_service_status_answering() {
    let host = shared(Fake {
        run: Err(RunError::Busy),
        ..Fake::default()
    });
    let mut s = started(&host);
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
    let host = shared(Fake {
        page: Err("refused by the Papote sandbox: status.openai.com".into()),
        ..Fake::default()
    });
    let mut s = started(&host);
    let status = ask(&mut s, "status.read", json!({}));
    assert_eq!(
        status["error"]["message"],
        "refused by the Papote sandbox: status.openai.com"
    );
    assert_eq!(
        ask(&mut s, "cli.inspect", json!({}))["result"]["cli"]["found"],
        true
    );
    host.0.borrow_mut().page = Ok((503, b"down".to_vec()));
    assert_eq!(
        ask(&mut s, "status.read", json!({}))["error"]["message"],
        "status.openai.com answered HTTP 503"
    );
}

#[test]
fn shares_a_recent_status_read_unless_asked_fresh() {
    let host = shared(Fake::default());
    let mut s = started(&host);
    let first = ask(&mut s, "status.read", json!({}));
    assert_eq!(first["result"]["readAt"], 1_000_000);
    host.0.borrow_mut().now += SHARE_MS - 1;
    let again = ask(&mut s, "status.read", json!({}));
    assert_eq!(again["result"]["readAt"], 1_000_000);
    assert_eq!(host.0.borrow().fetched, 1);
    ask(&mut s, "status.read", json!({ "fresh": true }));
    assert_eq!(host.0.borrow().fetched, 2);
    host.0.borrow_mut().now += SHARE_MS;
    ask(&mut s, "status.read", json!({}));
    assert_eq!(host.0.borrow().fetched, 3);
}

#[test]
fn reads_the_refresh_setting_and_tells_the_views_when_it_changes() {
    let key = "statusRefreshMinutes";
    assert_eq!(refresh_minutes(&json!({ key: 12 })), 12);
    assert_eq!(refresh_minutes(&json!({ key: REFRESH_MIN })), REFRESH_MIN);
    assert_eq!(refresh_minutes(&json!({ key: REFRESH_MAX })), REFRESH_MAX);
    assert_eq!(
        refresh_minutes(&json!({ key: REFRESH_MIN - 1 })),
        REFRESH_DEFAULT
    );
    assert_eq!(
        refresh_minutes(&json!({ key: REFRESH_MAX + 1 })),
        REFRESH_DEFAULT
    );
    assert_eq!(refresh_minutes(&json!({ key: "3" })), REFRESH_DEFAULT);
    assert_eq!(refresh_minutes(&json!(null)), REFRESH_DEFAULT);

    let host = shared(Fake::default());
    let mut s = started(&host);
    assert!(s.outbox().messages().is_empty());
    let note = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "settings": { "statusRefreshMinutes": 2 } } });
    assert_eq!(s.handle(&note.to_string()), None);
    assert_eq!(
        ask(&mut s, "settings.read", json!({}))["result"]["refreshMinutes"],
        2
    );
    let event: Value = serde_json::from_str(&s.outbox().messages()[0]).unwrap();
    assert_eq!(
        event["params"],
        json!({ "name": "settings", "data": { "refreshMinutes": 2 } })
    );
}

#[test]
fn asks_for_the_settings_after_a_restart() {
    let host = shared(Fake {
        settings: Ok(r#"{ "statusRefreshMinutes": 30 }"#.into()),
        ..Fake::default()
    });
    let mut s = server(&host);
    assert_eq!(
        ask(&mut s, "settings.read", json!({}))["result"]["refreshMinutes"],
        30
    );
    assert!(
        s.outbox().messages().is_empty(),
        "the first settings are no change"
    );
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods() {
    let mut s = server(&shared(Fake::default()));
    let init = ask(&mut s, "initialize", json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], "codex");
    assert_eq!(
        ask(&mut s, "tools/list", json!({}))["result"],
        json!({ "tools": [] })
    );
    assert_eq!(
        ask(&mut s, "quota.read", json!({}))["error"]["code"],
        -32601
    );
    assert!(s.handle("{").unwrap().contains("-32700"));
}
