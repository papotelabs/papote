//! The protocol against a stand-in network: the rate-limit headers, the status page's API part,
//! where the key stands without ever holding it, the shared reads and the `secret.changed` event.

use crate::api::{self, Found, KEY_REFERENCE, MODELS_URL, refused_key};
use crate::plugin::{Anthropic, GET_TOTAL, Host, KEY_EVENT, Reply, SHARE_MS, key_changed};
use crate::rate_limits;
use crate::service_status::{PAGE_URL, SUMMARY_URL, is_api, parse};
use papote_plugin_sdk::Server;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

const MODELS: &str = r#"{ "data": [
  { "type": "model", "id": "claude-opus-5-5", "display_name": "Claude Opus 5.5", "created_at": "2026-11-01T00:00:00Z" },
  { "type": "model", "id": "claude-haiku-5" },
  { "type": "model", "display_name": "No id" }
], "has_more": false, "first_id": "claude-opus-5-5", "last_id": "claude-haiku-5" }"#;

const SUMMARY: &str = r#"{
  "page": { "url": "https://status.claude.com", "updated_at": "2026-12-17T10:00:00.000Z" },
  "status": { "indicator": "minor", "description": "Partially Degraded Service" },
  "components": [
    { "id": "web", "name": "claude.ai", "status": "major_outage", "position": 1 },
    { "id": "api", "name": "Claude API (api.anthropic.com)", "status": "degraded_performance", "position": 3 },
    { "id": "console", "name": "platform.claude.com", "status": "operational", "position": 2 },
    { "id": "grp", "name": "API group", "status": "operational", "position": 0, "group": true },
    { "id": "code", "name": "Claude Code", "status": "operational", "position": 4 }
  ],
  "incidents": [
    { "name": "Elevated API errors", "status": "identified", "impact": "minor", "shortlink": "https://stspg.io/api",
      "components": [ { "id": "api", "name": "Claude API (api.anthropic.com)" } ],
      "incident_updates": [ { "body": "Newest" }, { "body": "Oldest" } ] },
    { "name": "claude.ai is down", "status": "investigating", "impact": "major",
      "components": [ { "id": "web", "name": "claude.ai" } ] }
  ]
}"#;

/// A key value the fake runner holds, to show it never reaches an answer.
const VALUE: &str = "sk-ant-api03-never-shown";

fn limit_headers() -> Vec<(String, String)> {
    [
        ("anthropic-ratelimit-requests-limit", "4000"),
        ("anthropic-ratelimit-requests-remaining", "3999"),
        ("anthropic-ratelimit-requests-reset", "2026-12-17T10:00:12Z"),
        ("Anthropic-RateLimit-Input-Tokens-Limit", "2000000"),
        ("anthropic-ratelimit-input-tokens-remaining", "1990000"),
        ("anthropic-ratelimit-output-tokens-remaining", "lots"),
        ("content-type", "application/json"),
    ]
    .iter()
    .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
    .collect()
}

/// The runner as the plugin sees it: what the core says of the key, and what it answers for the
/// API and the status page.
struct Fake {
    /// The core's `anthropic.status` answer.
    found: Result<String, String>,
    /// The params of each `anthropic.status`.
    asked: Vec<String>,
    api: Result<Reply, String>,
    page: Result<Reply, String>,
    now: u64,
    /// The headers of each API request, after the fake runner resolved the reference.
    sent: Vec<Vec<(String, String)>>,
    fetched: usize,
}

impl Default for Fake {
    fn default() -> Self {
        Fake {
            found: Ok(r#"{"apiKey":"stored"}"#.into()),
            asked: Vec::new(),
            api: Ok(Reply {
                status: 200,
                headers: limit_headers(),
                body: MODELS.into(),
            }),
            page: Ok(Reply {
                status: 200,
                headers: vec![],
                body: SUMMARY.into(),
            }),
            now: 1_000_000,
            sent: Vec::new(),
            fetched: 0,
        }
    }
}

#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Fake>>);

impl Host for Shared {
    fn key_status(&mut self, params: &str) -> Result<String, String> {
        let mut fake = self.0.borrow_mut();
        fake.asked.push(params.to_owned());
        fake.found.clone()
    }
    fn get(&mut self, url: &str, headers: &[(&str, &str)], _max: usize) -> Result<Reply, String> {
        let mut fake = self.0.borrow_mut();
        fake.fetched += 1;
        if url == SUMMARY_URL {
            return fake.page.clone();
        }
        assert_eq!(url, MODELS_URL);
        // The plugin hands over only the reference; resolving it is the runner's.
        let resolved = headers
            .iter()
            .map(|(n, v)| {
                (
                    (*n).to_owned(),
                    if *v == KEY_REFERENCE {
                        VALUE.to_owned()
                    } else {
                        (*v).to_owned()
                    },
                )
            })
            .collect();
        fake.sent.push(resolved);
        fake.api.clone()
    }
    fn now_ms(&mut self) -> u64 {
        self.0.borrow().now
    }
}

fn shared(fake: Fake) -> Shared {
    Shared(Rc::new(RefCell::new(fake)))
}

fn server(host: &Shared) -> Server<Anthropic> {
    Server::new(Anthropic::new(Box::new(host.clone())))
}

fn ask(server: &mut Server<Anthropic>, method: &str, params: Value) -> Value {
    let message =
        json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params }).to_string();
    let answer: Value = serde_json::from_str(&server.handle(&message).expect("an answer")).unwrap();
    assert_eq!(answer["id"], 7);
    assert!(
        answer.get("result").is_some() != answer.get("error").is_some(),
        "{answer}"
    );
    answer
}

fn read_api(fake: Fake) -> (Value, Shared) {
    let host = shared(fake);
    let mut s = server(&host);
    let answer = ask(&mut s, "api.read", json!({}));
    (answer, host)
}

#[test]
fn reads_each_kind_of_rate_limit_the_headers_give() {
    let limits = rate_limits::parse(&limit_headers());
    assert_eq!(
        limits,
        vec![
            json!({ "kind": "requests", "limit": 4000, "remaining": 3999, "reset": "2026-12-17T10:00:12Z" }),
            json!({ "kind": "input-tokens", "limit": 2_000_000, "remaining": 1_990_000, "reset": null }),
            json!({ "kind": "output-tokens", "limit": null, "remaining": null, "reset": null }),
        ],
        "any case, in a fixed order, a kind with no header left out, a bad number null"
    );
    assert_eq!(rate_limits::parse(&[]), Vec::<Value>::new());
}

#[test]
fn keeps_only_the_apis_services_and_incidents() {
    let s = parse(SUMMARY.as_bytes()).unwrap();
    assert_eq!(s["indicator"], "minor");
    assert_eq!(
        s["api"],
        json!([{ "name": "Claude API (api.anthropic.com)", "status": "degraded_performance" }])
    );
    let incidents = s["incidents"].as_array().unwrap();
    assert_eq!(
        incidents.len(),
        1,
        "claude.ai's incident is the Claude plugin's"
    );
    assert_eq!(incidents[0]["name"], "Elevated API errors");
    assert_eq!(incidents[0]["latestUpdate"], "Newest");
    assert_eq!(incidents[0]["url"], "https://stspg.io/api");
}

#[test]
fn tells_an_api_service_by_its_name() {
    assert!(is_api("Claude API (api.anthropic.com)"));
    assert!(is_api("Claude API"));
    assert!(is_api("api.anthropic.com"));
    for other in [
        "claude.ai",
        "platform.claude.com",
        "Claude Code",
        "Rapid",
        "Capital",
    ] {
        assert!(!is_api(other), "{other}");
    }
}

#[test]
fn a_summary_with_little_in_it_still_reads_and_a_bad_one_is_refused() {
    let s = parse(br#"{ "status": { "indicator": "none" }, "page": { "url": "javascript:x" } }"#)
        .unwrap();
    assert_eq!(s["url"], PAGE_URL);
    assert_eq!(s["api"], json!([]));
    assert_eq!(s["incidents"], json!([]));
    assert!(parse(b"<html>").unwrap_err().contains("no JSON"));
    assert!(parse(b"{}").unwrap_err().contains("no status"));
}

#[test]
fn a_saved_and_accepted_key_gives_the_models_and_the_limits() {
    let (answer, host) = read_api(Fake::default());
    let r = &answer["result"];
    assert_eq!(r["state"], "configured");
    assert_eq!(r["apiKey"], "stored");
    assert_eq!(host.0.borrow().asked, vec!["{}".to_owned()]);
    assert_eq!(r["httpStatus"], 200);
    assert_eq!(
        r["models"],
        json!([
            { "id": "claude-opus-5-5", "name": "Claude Opus 5.5", "createdAt": "2026-11-01T00:00:00Z" },
            { "id": "claude-haiku-5", "name": "claude-haiku-5", "createdAt": null },
        ])
    );
    assert_eq!(r["limits"][0]["remaining"], 3999);
    // The plugin asked with the reference and the API version; the runner put the value in.
    let sent = &host.0.borrow().sent[0];
    assert!(sent.contains(&("x-api-key".into(), VALUE.into())));
    assert!(sent.contains(&("anthropic-version".into(), "2023-06-01".into())));
    assert_eq!(api::headers()[0], ("x-api-key", "secret:anthropic/apiKey"));
}

const NONE: &str =
    r#"refused by the Papote sandbox: the secret "apiKey" has no value: the person has not set it"#;
const LOCKED: &str = r#"the secret "apiKey" cannot be read: the secret store is locked; ask the person to unlock it"#;

fn core_says(found: &str) -> Fake {
    Fake {
        found: Ok(json!({ "apiKey": found }).to_string()),
        ..Fake::default()
    }
}

#[test]
fn each_place_of_the_key_gives_its_state_and_only_a_saved_key_is_sent() {
    // The core says where the key is; the reference is sent only for a key in the store.
    for (found, state) in [
        ("env", "environment"),
        ("locked", "locked"),
        ("missing", "notConfigured"),
    ] {
        let (answer, host) = read_api(core_says(found));
        let r = &answer["result"];
        assert_eq!(r["apiKey"], found);
        assert_eq!(r["state"], state, "{found}");
        assert_eq!(r["models"], Value::Null);
        assert_eq!(r["limits"], json!([]));
        assert_eq!(r["httpStatus"], Value::Null);
        assert!(host.0.borrow().sent.is_empty(), "{found}: no request");
    }
    let (stored, host) = read_api(core_says("stored"));
    assert_eq!(stored["result"]["apiKey"], "stored");
    assert_eq!(stored["result"]["state"], "configured");
    assert_eq!(host.0.borrow().sent.len(), 1);
}

#[test]
fn a_key_cleared_or_locked_since_the_core_said_reads_as_the_refusal_says() {
    let (missing, _) = read_api(Fake {
        api: Err(NONE.into()),
        ..Fake::default()
    });
    assert_eq!(missing["result"]["apiKey"], "missing");
    assert_eq!(missing["result"]["state"], "notConfigured");
    let (shut, _) = read_api(Fake {
        api: Err(LOCKED.into()),
        ..Fake::default()
    });
    assert_eq!(shut["result"]["apiKey"], "locked");
    assert_eq!(shut["result"]["state"], "locked");
    assert_eq!(refused_key("connection refused"), None);
    assert_eq!(refused_key(NONE), Some(Found::Missing));
}

#[test]
fn when_the_core_cannot_say_the_reference_is_sent_and_the_place_stays_unknown() {
    for core in [
        Err("the core is stopping".to_owned()),
        Ok(r#"{"apiKey":"somewhere"}"#.to_owned()),
        Ok("not json".to_owned()),
    ] {
        assert_eq!(api::found(core.clone()), Found::Unknown, "{core:?}");
        let (answer, _) = read_api(Fake {
            found: core.clone(),
            api: Err(NONE.into()),
            ..Fake::default()
        });
        assert_eq!(answer["result"]["apiKey"], "unknown");
        assert_eq!(answer["result"]["state"], "notConfigured");
    }
    let (accepted, _) = read_api(Fake {
        found: Err("the core is stopping".into()),
        ..Fake::default()
    });
    assert_eq!(
        accepted["result"]["apiKey"], "stored",
        "the API took a saved key"
    );
    assert_eq!(accepted["result"]["state"], "configured");
}

#[test]
fn says_where_the_key_is_without_ever_answering_its_value() {
    let (env, _) = read_api(core_says("env"));
    let (missing, _) = read_api(Fake {
        api: Err(NONE.into()),
        ..Fake::default()
    });
    let (shut, _) = read_api(core_says("locked"));

    let unauthorized = Reply {
        status: 401,
        headers: vec![],
        body: br#"{ "type": "error", "error": { "type": "authentication_error", "message": "invalid x-api-key" } }"#.to_vec(),
    };
    let (rejected, _) = read_api(Fake {
        api: Ok(unauthorized),
        ..Fake::default()
    });
    assert_eq!(rejected["result"]["state"], "rejected");
    assert_eq!(rejected["result"]["apiKey"], "stored");
    assert_eq!(rejected["result"]["problem"], "Unauthorized");

    for answer in [env, missing, shut, rejected, read_api(Fake::default()).0] {
        let text = answer.to_string();
        assert!(
            !text.contains(VALUE) && !text.contains("sk-ant") && !text.contains("secret:"),
            "{text}"
        );
    }
}

#[test]
fn a_refused_key_echoed_by_the_api_never_reaches_the_answer() {
    let key = ["ant", "QA", "not", "a", "real", "key", "0000"].join("-");
    let masked = format!("{}**********{}", &key[..8], &key[key.len() - 4..]);
    let body = format!(
        r#"{{"type":"error","error":{{"type":"authentication_error","message":"invalid x-api-key {key} / {masked}"}}}}"#
    );
    let (answer, _) = read_api(Fake {
        api: Ok(Reply {
            status: 401,
            headers: vec![],
            body: body.into_bytes(),
        }),
        ..Fake::default()
    });
    assert_eq!(answer["result"]["problem"], "Unauthorized");
    let text = answer.to_string();
    for window in key.as_bytes().windows(5) {
        let part = std::str::from_utf8(window).unwrap();
        assert!(!text.contains(part), "a run of the key is in the answer");
    }
}

#[test]
fn a_network_failure_is_an_error_not_a_missing_key() {
    let (answer, _) = read_api(Fake {
        api: Err("refused by the Papote sandbox: api.anthropic.com".into()),
        ..Fake::default()
    });
    assert_eq!(
        answer["error"]["message"],
        "refused by the Papote sandbox: api.anthropic.com"
    );
    let busy = Reply {
        status: 529,
        headers: limit_headers(),
        body: b"overloaded".to_vec(),
    };
    let (answer, _) = read_api(Fake {
        api: Ok(busy),
        ..Fake::default()
    });
    assert_eq!(answer["result"]["state"], "unknown");
    assert_eq!(answer["result"]["problem"], "HTTP 529");
    assert_eq!(answer["result"]["limits"][0]["kind"], "requests");
}

#[test]
fn rate_limited_is_still_configured_with_its_limits() {
    let spent = Reply {
        status: 429,
        headers: limit_headers(),
        body: br#"{ "error": { "message": "rate limited" } }"#.to_vec(),
    };
    let (answer, _) = read_api(Fake {
        api: Ok(spent),
        ..Fake::default()
    });
    assert_eq!(answer["result"]["state"], "configured");
    assert_eq!(answer["result"]["problem"], "rate limited");
    assert_eq!(answer["result"]["limits"].as_array().unwrap().len(), 3);
}

#[test]
fn the_status_handler_answers_and_says_a_failed_page() {
    let host = shared(Fake::default());
    let mut s = server(&host);
    let status = ask(&mut s, "status.read", json!({}));
    assert_eq!(
        status["result"]["status"]["api"][0]["status"],
        "degraded_performance"
    );
    assert_eq!(status["result"]["readAt"], 1_000_000);
    host.0.borrow_mut().page = Ok(Reply {
        status: 503,
        ..Reply::default()
    });
    let failed = ask(&mut s, "status.read", json!({ "fresh": true }));
    assert_eq!(
        failed["error"]["message"],
        "status.claude.com answered HTTP 503"
    );
    // The API's handler answers all the same.
    assert_eq!(
        ask(&mut s, "api.read", json!({}))["result"]["state"],
        "configured"
    );
}

#[test]
fn shares_a_recent_read_unless_asked_fresh() {
    let host = shared(Fake::default());
    let mut s = server(&host);
    ask(&mut s, "api.read", json!({}));
    host.0.borrow_mut().now += SHARE_MS - 1;
    assert_eq!(
        ask(&mut s, "api.read", json!({}))["result"]["readAt"],
        1_000_000
    );
    assert_eq!(host.0.borrow().fetched, 1);
    ask(&mut s, "api.read", json!({ "fresh": true }));
    assert_eq!(host.0.borrow().fetched, 2);
    let bad = ask(&mut s, "api.read", json!({ "fresh": "yes" }));
    assert_eq!(bad["error"]["code"], -32602);
}

#[test]
fn a_key_saved_or_cleared_drops_the_shared_read_and_tells_the_views() {
    let host = shared(Fake::default());
    let mut s = server(&host);
    ask(&mut s, "api.read", json!({}));
    let note = json!({ "jsonrpc": "2.0", "method": "secret.changed", "params": { "id": "apiKey", "set": false } });
    assert_eq!(s.handle(&note.to_string()), None);
    let event: Value = serde_json::from_str(&s.outbox().messages()[0]).unwrap();
    assert_eq!(
        event["params"],
        json!({ "name": KEY_EVENT, "data": { "set": false } })
    );
    ask(&mut s, "api.read", json!({}));
    assert_eq!(host.0.borrow().fetched, 2, "read again, not shared");
    assert_eq!(
        key_changed("secret.changed", &json!({ "id": "other", "set": true })),
        None
    );
    assert_eq!(
        key_changed("slot.changed", &json!({ "id": "apiKey" })),
        None
    );
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods() {
    let mut s = server(&shared(Fake::default()));
    assert_eq!(
        ask(&mut s, "initialize", json!({}))["result"]["serverInfo"]["name"],
        "anthropic"
    );
    assert_eq!(
        ask(&mut s, "tools/list", json!({}))["result"],
        json!({ "tools": [] })
    );
    assert_eq!(ask(&mut s, "nope", json!({}))["error"]["code"], -32601);
    assert!(GET_TOTAL < std::time::Duration::from_secs(15));
}
