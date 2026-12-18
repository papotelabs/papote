//! The protocol against a stand-in host: `status.read` passing the core's answer on (prices
//! included), asking for a Detect only when told, and refusing what is not Mammouth's status.

use crate::plugin::{Host, Mammouth, check};
use papote_plugin_sdk::Server;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

const STATUS: &str = r#"{ "provider": "mammouth", "label": "Mammouth", "state": "available",
  "detail": "Key from MAMMOUTH_API_KEY · 2 models listed", "problem": null, "isDefault": false,
  "key": { "found": "env", "variable": "MAMMOUTH_API_KEY", "secret": "apiKey" },
  "models": [ { "id": "claude-opus-5-5", "label": "Claude Opus 5.5", "price": { "input": 4.0, "output": 20.0 } },
    { "id": "mammouth-recommended", "label": "Mammouth recommended", "price": null } ],
  "modelsFrom": "api", "listFailed": null,
  "tiers": [ { "tier": "balanced", "model": "claude-sonnet-5-5", "saved": null,
    "suggested": "claude-sonnet-5-5", "standsIn": null } ],
  "detectedAt": 1765000000000 }"#;

struct Fake {
    answer: Result<String, String>,
    asked: Vec<String>,
}

#[derive(Clone)]
struct Shared(Rc<RefCell<Fake>>);

impl Host for Shared {
    fn provider_status(&mut self, params: &str) -> Result<String, String> {
        let mut fake = self.0.borrow_mut();
        fake.asked.push(params.to_owned());
        fake.answer.clone()
    }
}

fn shared(answer: Result<String, String>) -> Shared {
    Shared(Rc::new(RefCell::new(Fake {
        answer,
        asked: Vec::new(),
    })))
}

fn server(host: &Shared) -> Server<Mammouth> {
    Server::new(Mammouth::new(Box::new(host.clone())))
}

fn ask(server: &mut Server<Mammouth>, method: &str, params: Value) -> Value {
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

#[test]
fn passes_the_core_answer_on_prices_included() {
    let host = shared(Ok(STATUS.into()));
    let mut s = server(&host);
    let got = ask(&mut s, "status.read", json!({}));
    let status = &got["result"]["status"];
    assert_eq!(status["key"]["found"], "env");
    assert_eq!(status["models"][0]["id"], "claude-opus-5-5");
    assert_eq!(status["models"][0]["price"]["output"], 20.0);
    assert_eq!(status["models"][1]["price"], Value::Null);
    assert_eq!(status["tiers"][0]["tier"], "balanced");
    assert_eq!(host.0.borrow().asked, ["{}"]);
}

#[test]
fn detects_again_only_when_asked() {
    let host = shared(Ok(STATUS.into()));
    let mut s = server(&host);
    ask(&mut s, "status.read", json!({ "refresh": true }));
    ask(&mut s, "status.read", Value::Null);
    assert_eq!(host.0.borrow().asked, [r#"{"refresh":true}"#, "{}"]);
    let bad = ask(&mut s, "status.read", json!({ "refresh": "yes" }));
    assert_eq!(bad["error"]["code"], -32602);
    let unknown = ask(&mut s, "status.read", json!({ "provider": "mistral" }));
    assert_eq!(unknown["error"]["code"], -32602);
    assert_eq!(
        host.0.borrow().asked.len(),
        2,
        "a refused call asks nothing"
    );
}

#[test]
fn a_refusal_of_the_core_is_said_in_its_words() {
    let host = shared(Err("Papote is stopping".into()));
    let mut s = server(&host);
    let got = ask(&mut s, "status.read", json!({}));
    assert_eq!(got["error"]["message"], "Papote is stopping");
    assert_eq!(got["error"]["code"], -32000);
}

#[test]
fn refuses_an_answer_that_is_not_mammouth_status() {
    let host = shared(Ok("not json".into()));
    let mut s = server(&host);
    let got = ask(&mut s, "status.read", json!({}));
    assert!(
        got["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no JSON"),
        "{got}"
    );

    let mut other: Value = serde_json::from_str(STATUS).unwrap();
    other["provider"] = json!("mistral");
    assert!(check(&other).unwrap_err().contains("another provider"));
    let mut no_key: Value = serde_json::from_str(STATUS).unwrap();
    no_key["key"] = Value::Null;
    assert!(check(&no_key).unwrap_err().contains("API key"));
    let mut no_tiers: Value = serde_json::from_str(STATUS).unwrap();
    no_tiers["tiers"] = json!({});
    assert!(check(&no_tiers).is_err());
    assert!(check(&json!([])).is_err());
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods() {
    let mut s = server(&shared(Ok(STATUS.into())));
    let init = ask(&mut s, "initialize", json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], "mammouth");
    assert_eq!(
        ask(&mut s, "tools/list", json!({}))["result"],
        json!({ "tools": [] })
    );
    assert_eq!(ask(&mut s, "nope", json!({}))["error"]["code"], -32601);
    assert!(s.handle("{").unwrap().contains("-32700"));
}
