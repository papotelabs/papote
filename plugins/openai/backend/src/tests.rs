//! The protocol against a stand-in host: the status page's parsing, the provider's row, the
//! handlers, the shared status read, the settings, and a failure of one source leaving the other
//! answering.

use crate::plugin::{
    GET_TOTAL, Host, OpenAi, REFRESH_DEFAULT, REFRESH_MAX, REFRESH_MIN, SHARE_MS, refresh_minutes,
};
use crate::provider::{self, MAX_MODELS};
use crate::service_status::{PAGE_URL, SUMMARY_URL, parse};
use papote_plugin_sdk::Server;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

const SUMMARY: &str = r#"{
  "page": { "id": "x", "name": "OpenAI", "url": "https://status.openai.com", "updated_at": "2026-12-17T10:00:00.000Z" },
  "status": { "indicator": "minor", "description": "Partially Degraded Service" },
  "components": [
    { "name": "Codex", "status": "degraded_performance", "position": 3, "group": false, "only_show_if_degraded": false },
    { "name": "APIs", "status": "operational", "position": 1, "group": false },
    { "name": "Hidden while fine", "status": "operational", "position": 2, "only_show_if_degraded": true },
    { "name": "A group", "status": "operational", "position": 0, "group": true },
    { "name": "ChatGPT", "status": "partial_outage", "position": 2 }
  ],
  "incidents": [
    { "name": "Elevated errors on Responses", "status": "identified", "impact": "minor", "shortlink": "https://status.openai.com/incidents/abc",
      "updated_at": "2026-12-17T10:05:00.000Z",
      "incident_updates": [ { "body": "Newest" }, { "body": "Oldest" } ] }
  ]
}"#;

/// The row `providers.list` gives the OpenAI provider, with a field the plugin must not pass on.
const ROW: &str = r#"{ "provider": { "id": "openai", "label": "OpenAI", "kind": "api", "state": "available",
  "detail": "Key from OPENAI_API_KEY", "isDefault": false, "defaultReason": null, "problem": null,
  "detectedModels": [], "secretThing": "never",
  "models": [ { "id": "gpt-5.2", "label": "GPT-5.2", "takesEffort": true, "takesImages": true },
              { "id": "gpt-5-mini", "label": "", "takesEffort": false, "takesImages": true },
              { "label": "no id" } ],
  "key": { "variable": "OPENAI_API_KEY", "variableSet": true, "saved": null } } }"#;

struct Fake {
    provider: Result<String, String>,
    page: Result<(u16, Vec<u8>), String>,
    settings: Result<String, String>,
    now: u64,
    asked: Vec<String>,
    fetched: usize,
}

impl Default for Fake {
    fn default() -> Self {
        Fake {
            provider: Ok(ROW.into()),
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
    fn provider_status(&mut self, params: &str) -> Result<String, String> {
        let mut fake = self.0.borrow_mut();
        fake.asked.push(params.to_owned());
        fake.provider.clone()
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
fn server(host: &Shared) -> Server<OpenAi> {
    let settings = host.0.borrow().settings.clone();
    Server::new(OpenAi::new(Box::new(host.clone()))).with_settings(move || settings.clone())
}

fn ask(server: &mut Server<OpenAi>, method: &str, params: Value) -> Value {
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

fn started(host: &Shared) -> Server<OpenAi> {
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
    assert_eq!(s["url"], "https://status.openai.com");
    let names: Vec<&str> = s["components"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["APIs", "ChatGPT", "Codex"], "no group, none hidden");
    let incident = &s["incidents"][0];
    assert_eq!(incident["latestUpdate"], "Newest");
    assert_eq!(incident["url"], "https://status.openai.com/incidents/abc");
}

#[test]
fn a_summary_with_little_in_it_still_reads_and_bad_ones_are_refused() {
    let s = parse(br#"{ "status": { "indicator": "none" } }"#).unwrap();
    assert_eq!(s["url"], PAGE_URL);
    assert_eq!(s["components"], json!([]));
    assert_eq!(s["description"], "");
    assert!(parse(b"<html>").unwrap_err().contains("no JSON"));
    assert!(parse(b"{}").unwrap_err().contains("no status"));
    let body = json!({ "page": { "url": "javascript:x" }, "status": { "indicator": "none" },
        "incidents": [ { "name": "i", "shortlink": "http://x", "incident_updates": [ { "body": "é".repeat(700) } ] } ] });
    let s = parse(body.to_string().as_bytes()).unwrap();
    assert_eq!(s["url"], PAGE_URL, "only https addresses are kept");
    assert_eq!(s["incidents"][0]["url"], Value::Null);
    let update = s["incidents"][0]["latestUpdate"].as_str().unwrap();
    assert_eq!(update.chars().count(), 601, "cut at 600 and an ellipsis");
}

#[test]
fn keeps_only_what_the_views_draw_of_the_providers_row() {
    let row = provider::parse(ROW).unwrap();
    assert_eq!(
        row,
        json!({
            "id": "openai", "label": "OpenAI", "state": "available",
            "detail": "Key from OPENAI_API_KEY", "problem": null,
            "models": [ { "id": "gpt-5.2", "label": "GPT-5.2" }, { "id": "gpt-5-mini", "label": "gpt-5-mini" } ],
            "key": { "variable": "OPENAI_API_KEY", "variableSet": true, "saved": null },
        })
    );
    assert!(!row.to_string().contains("never"));
}

#[test]
fn reads_a_missing_provider_and_refuses_what_is_not_a_row() {
    assert_eq!(
        provider::parse(r#"{ "provider": null }"#).unwrap(),
        Value::Null
    );
    assert!(
        provider::parse("{}")
            .unwrap_err()
            .contains("no provider field")
    );
    assert!(provider::parse("nope").unwrap_err().contains("no JSON"));
    assert!(
        provider::parse(r#"{ "provider": { "id": "openai" } }"#)
            .unwrap_err()
            .contains("no state")
    );
    assert!(
        provider::parse(r#"{ "provider": { "id": "anthropic", "state": "available" } }"#)
            .unwrap_err()
            .contains("not openai")
    );
    let bare = provider::parse(r#"{ "provider": { "state": "not-configured", "problem": "no-key", "key": { "saved": false } } }"#).unwrap();
    assert_eq!(bare["models"], json!([]));
    assert_eq!(bare["problem"], "no-key");
    assert_eq!(
        bare["key"],
        json!({ "variable": "OPENAI_API_KEY", "variableSet": false, "saved": false })
    );
    let many: Vec<Value> = (0..MAX_MODELS + 5)
        .map(|i| json!({ "id": format!("m{i}") }))
        .collect();
    let row = json!({ "provider": { "state": "available", "models": many } }).to_string();
    assert_eq!(
        provider::parse(&row).unwrap()["models"]
            .as_array()
            .unwrap()
            .len(),
        MAX_MODELS
    );
}

#[test]
fn answers_null_when_papote_lists_no_openai_provider() {
    let host = shared(Fake {
        provider: Ok(r#"{ "provider": null }"#.into()),
        ..Fake::default()
    });
    let mut s = started(&host);
    let answer = ask(&mut s, "provider.inspect", json!({}));
    assert_eq!(answer["result"], json!({ "provider": null }));
}

#[test]
fn inspects_the_provider_and_looks_again_on_refresh() {
    let host = shared(Fake::default());
    let mut s = started(&host);
    let answer = ask(&mut s, "provider.inspect", json!({}));
    assert_eq!(answer["result"]["provider"]["id"], "openai");
    assert_eq!(answer["result"]["provider"]["models"][0]["id"], "gpt-5.2");
    assert!(answer["result"].get("served").is_none());
    ask(&mut s, "provider.inspect", json!({ "refresh": true }));
    assert_eq!(
        host.0.borrow().asked,
        [r#"{"id":"openai"}"#, r#"{"id":"openai","refresh":true}"#]
    );
    let bad = ask(&mut s, "provider.inspect", json!({ "refresh": "yes" }));
    assert_eq!(bad["error"]["code"], -32602);
    let unknown = ask(&mut s, "provider.inspect", json!({ "x": 1 }));
    assert_eq!(unknown["error"]["code"], -32602);
}

#[test]
fn a_failed_provider_read_leaves_the_service_status_answering() {
    let host = shared(Fake {
        provider: Err("Papote is stopping".into()),
        ..Fake::default()
    });
    let mut s = started(&host);
    let answer = ask(&mut s, "provider.inspect", json!({}));
    assert_eq!(answer["error"]["message"], "Papote is stopping");
    let status = ask(&mut s, "status.read", json!({}));
    assert_eq!(status["result"]["status"]["indicator"], "minor");
}

#[test]
fn a_failed_status_page_leaves_the_provider_answering() {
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
        ask(&mut s, "provider.inspect", json!({}))["result"]["provider"]["state"],
        "available"
    );
    host.0.borrow_mut().page = Ok((503, b"down".to_vec()));
    assert_eq!(
        ask(&mut s, "status.read", json!({}))["error"]["message"],
        "status.openai.com answered HTTP 503"
    );
}

#[test]
fn the_total_budget_of_a_get_fits_in_the_handlers_limit() {
    assert!(GET_TOTAL < std::time::Duration::from_secs(15));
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
        refresh_minutes(&json!({ key: REFRESH_MAX + 1 })),
        REFRESH_DEFAULT
    );
    assert_eq!(refresh_minutes(&json!({ key: "3" })), REFRESH_DEFAULT);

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
    assert!(s.outbox().messages().is_empty());
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods() {
    let mut s = server(&shared(Fake::default()));
    let init = ask(&mut s, "initialize", json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], "openai");
    assert_eq!(
        ask(&mut s, "tools/list", json!({}))["result"],
        json!({ "tools": [] })
    );
    assert_eq!(ask(&mut s, "nope", json!({}))["error"]["code"], -32601);
    assert!(s.handle("{").unwrap().contains("-32700"));
}
