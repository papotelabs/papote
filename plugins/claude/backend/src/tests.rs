//! The protocol against a stand-in host: the status page's parsing, the handlers, the shared
//! status read, the settings, and a failure of one source leaving the others' handlers answering.

use crate::plugin::{
    Claude, GET_TOTAL, Host, REFRESH_DEFAULT, REFRESH_MAX, REFRESH_MIN, SHARE_MS, refresh_minutes,
};
use crate::service_status::{PAGE_URL, SUMMARY_URL, parse};
use papote_plugin_sdk::Server;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

const SUMMARY: &str = r#"{
  "page": { "id": "x", "name": "Claude", "url": "https://status.claude.com", "updated_at": "2026-11-21T14:28:00.000Z" },
  "status": { "indicator": "minor", "description": "Partially Degraded Service" },
  "components": [
    { "name": "Claude Code", "status": "degraded_performance", "position": 3, "group": false, "only_show_if_degraded": false },
    { "name": "claude.ai", "status": "operational", "position": 1, "group": false },
    { "name": "Hidden while fine", "status": "operational", "position": 2, "only_show_if_degraded": true },
    { "name": "A group", "status": "operational", "position": 0, "group": true },
    { "name": "Claude API", "status": "partial_outage", "position": 2 }
  ],
  "incidents": [
    { "name": "Elevated errors", "status": "identified", "impact": "minor", "shortlink": "https://stspg.io/abc",
      "updated_at": "2026-11-21T14:31:00.000Z",
      "incident_updates": [ { "body": "Newest" }, { "body": "Oldest" } ] }
  ]
}"#;

const CLAUDE: &str = r#"{ "cli": { "found": true, "path": "C:\\c\\claude.exe", "version": "2.1.319", "signedIn": true,
  "signInMethod": "claude.ai", "subscription": "max", "email": "a@b.c", "orgName": "Acme", "problem": null,
  "configDir": null, "detectedAt": 1 },
  "plan": { "reportedAt": 5, "status": "allowed", "limitType": null, "resetsAt": null,
  "fiveHour": { "utilization": 0.5, "resetsAt": 100 }, "sevenDay": null, "usingOverage": false } }"#;

struct Fake {
    claude: Result<String, String>,
    page: Result<(u16, Vec<u8>), String>,
    settings: Result<String, String>,
    now: u64,
    asked: Vec<String>,
    fetched: usize,
}

impl Default for Fake {
    fn default() -> Self {
        Fake {
            claude: Ok(CLAUDE.into()),
            page: Ok((200, SUMMARY.as_bytes().to_vec())),
            settings: Ok("{}".into()),
            now: 1_000_000,
            asked: Vec::new(),
            fetched: 0,
        }
    }
}

/// The fake, shared between the plugin and the test that changes it between messages.
#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Fake>>);

impl Host for Shared {
    fn claude_status(&mut self, params: &str) -> Result<String, String> {
        let mut fake = self.0.borrow_mut();
        fake.asked.push(params.to_owned());
        fake.claude.clone()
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
fn server(host: &Shared) -> Server<Claude> {
    let settings = host.0.borrow().settings.clone();
    Server::new(Claude::new(Box::new(host.clone()))).with_settings(move || settings.clone())
}

fn ask(server: &mut Server<Claude>, method: &str, params: Value) -> Value {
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

fn started(host: &Shared) -> Server<Claude> {
    let mut s = server(host);
    ask(
        &mut s,
        "initialize",
        json!({ "_meta": { "papote/settings": { "statusRefreshMinutes": 5 } } }),
    );
    s
}

#[test]
fn parses_the_services_as_the_page_shows_them() {
    let s = parse(SUMMARY.as_bytes()).unwrap();
    assert_eq!(s["indicator"], "minor");
    assert_eq!(s["description"], "Partially Degraded Service");
    assert_eq!(s["url"], "https://status.claude.com");
    assert_eq!(s["updatedAt"], "2026-11-21T14:28:00.000Z");
    let names: Vec<&str> = s["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["claude.ai", "Claude API", "Claude Code"],
        "no group, none hidden while fine, by position"
    );
    assert_eq!(s["components"][1]["status"], "partial_outage");
    let incident = &s["incidents"][0];
    assert_eq!(incident["name"], "Elevated errors");
    assert_eq!(incident["url"], "https://stspg.io/abc");
    assert_eq!(incident["latestUpdate"], "Newest");
    assert_eq!(incident["updatedAt"], "2026-11-21T14:31:00.000Z");
}

#[test]
fn a_summary_with_little_in_it_still_reads() {
    let s = parse(
        br#"{ "status": { "indicator": "none", "description": "All Systems Operational" } }"#,
    )
    .unwrap();
    assert_eq!(s["url"], PAGE_URL);
    assert_eq!(s["components"], json!([]));
    assert_eq!(s["incidents"], json!([]));
    assert_eq!(s["updatedAt"], Value::Null);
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
fn cuts_a_long_incident_update() {
    let long = "é".repeat(700);
    let body = json!({ "status": { "indicator": "major" }, "incidents": [ { "name": "i", "incident_updates": [ { "body": long } ] } ] });
    let s = parse(body.to_string().as_bytes()).unwrap();
    assert_eq!(
        s["incidents"][0]["latestUpdate"]
            .as_str()
            .unwrap()
            .chars()
            .count(),
        601
    );
}

#[test]
fn cli_and_quota_come_from_claude_status() {
    let host = shared(Fake::default());
    let mut s = started(&host);
    let cli = ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(cli["result"]["cli"]["version"], "2.1.319");
    // The account passes through untouched, for the views to draw.
    assert_eq!(cli["result"]["cli"]["email"], "a@b.c");
    assert_eq!(cli["result"]["cli"]["orgName"], "Acme");
    assert_eq!(cli["result"].get("plan"), None);
    let quota = ask(&mut s, "quota.read", Value::Null);
    assert_eq!(quota["result"]["plan"]["fiveHour"]["utilization"], 0.5);
    assert_eq!(host.0.borrow().asked, ["{}", "{}"]);
}

#[test]
fn look_again_asks_the_core_to_detect() {
    let host = shared(Fake::default());
    let mut s = started(&host);
    ask(&mut s, "cli.inspect", json!({ "refresh": true }));
    assert_eq!(host.0.borrow().asked, [r#"{"refresh":true}"#]);
    let bad = ask(&mut s, "cli.inspect", json!({ "refresh": "yes" }));
    assert_eq!(bad["error"]["code"], -32602);
    let unknown = ask(&mut s, "quota.read", json!({ "x": 1 }));
    assert_eq!(unknown["error"]["code"], -32602);
}

#[test]
fn no_turn_yet_is_a_null_plan() {
    let host = shared(Fake {
        claude: Ok(r#"{ "cli": { "found": false, "signedIn": false }, "plan": null }"#.into()),
        ..Fake::default()
    });
    let mut s = started(&host);
    assert_eq!(
        ask(&mut s, "quota.read", json!({}))["result"],
        json!({ "plan": null })
    );
}

#[test]
fn an_answer_with_no_plan_key_is_refused() {
    let host = shared(Fake {
        claude: Ok(r#"{ "cli": { "found": true } }"#.into()),
        ..Fake::default()
    });
    let mut s = started(&host);
    let quota = ask(&mut s, "quota.read", json!({}));
    assert!(
        quota["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no plan"),
        "{quota}"
    );
}

#[test]
fn the_total_budget_of_a_get_fits_in_the_handlers_limit() {
    assert!(GET_TOTAL < std::time::Duration::from_secs(15));
}

#[test]
fn a_failed_claude_status_leaves_the_service_status_answering() {
    let host = shared(Fake {
        claude: Err("Papote is stopping".into()),
        ..Fake::default()
    });
    let mut s = started(&host);
    let cli = ask(&mut s, "cli.inspect", json!({}));
    assert_eq!(cli["error"]["message"], "Papote is stopping");
    let quota = ask(&mut s, "quota.read", json!({}));
    assert_eq!(quota["error"]["code"], -32000);
    let status = ask(&mut s, "status.read", json!({}));
    assert_eq!(status["result"]["status"]["indicator"], "minor");
    host.0.borrow_mut().claude = Ok("not json".into());
    assert!(
        ask(&mut s, "quota.read", json!({}))["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no JSON")
    );
}

#[test]
fn a_failed_status_page_leaves_claude_status_answering() {
    let host = shared(Fake {
        page: Err("refused by the Papote sandbox: status.claude.com".into()),
        ..Fake::default()
    });
    let mut s = started(&host);
    let status = ask(&mut s, "status.read", json!({}));
    assert_eq!(
        status["error"]["message"],
        "refused by the Papote sandbox: status.claude.com"
    );
    assert_eq!(
        ask(&mut s, "cli.inspect", json!({}))["result"]["cli"]["found"],
        true
    );
    host.0.borrow_mut().page = Ok((503, b"down".to_vec()));
    assert_eq!(
        ask(&mut s, "status.read", json!({}))["error"]["message"],
        "status.claude.com answered HTTP 503"
    );
}

#[test]
fn shares_a_recent_status_read_unless_asked_fresh() {
    let host = shared(Fake::default());
    let mut s = started(&host);
    let first = ask(&mut s, "status.read", json!({}));
    assert_eq!(first["result"]["readAt"], 1_000_000);
    host.0.borrow_mut().now += SHARE_MS - 1;
    let shared = ask(&mut s, "status.read", json!({}));
    assert_eq!(shared["result"]["readAt"], 1_000_000);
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
    assert_eq!(init["result"]["serverInfo"]["name"], "claude");
    assert_eq!(
        ask(&mut s, "tools/list", json!({}))["result"],
        json!({ "tools": [] })
    );
    assert_eq!(ask(&mut s, "nope", json!({}))["error"]["code"], -32601);
    assert!(s.handle("{").unwrap().contains("-32700"));
}
