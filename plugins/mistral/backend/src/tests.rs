//! The protocol against a stand-in host: `status.read` passing the core's answer on, asking for a
//! Detect only when told, and refusing what is not Mistral's status.

use crate::plugin::{Host, Mistral, check};
use papote_plugin_sdk::Server;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

const STATUS: &str = r#"{ "provider": "mistral", "label": "Mistral", "state": "available",
  "detail": "Key from MISTRAL_API_KEY · 2 models listed", "problem": null, "isDefault": false,
  "key": { "found": "env", "variable": "MISTRAL_API_KEY", "secret": "apiKey" },
  "models": [ { "id": "mistral-large-latest", "label": "Mistral Large", "price": null } ],
  "modelsFrom": "api", "listFailed": null,
  "tiers": [ { "tier": "balanced", "model": "mistral-medium-latest", "saved": null,
    "suggested": "mistral-medium-latest", "standsIn": null } ],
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

fn server(host: &Shared) -> Server<Mistral> {
    Server::new(Mistral::new(Box::new(host.clone())))
}

fn ask(server: &mut Server<Mistral>, method: &str, params: Value) -> Value {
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
fn passes_the_core_answer_on() {
    let host = shared(Ok(STATUS.into()));
    let mut s = server(&host);
    let got = ask(&mut s, "status.read", json!({}));
    assert_eq!(got["result"]["status"]["key"]["found"], "env");
    assert_eq!(
        got["result"]["status"]["models"][0]["id"],
        "mistral-large-latest"
    );
    assert_eq!(got["result"]["status"]["tiers"][0]["tier"], "balanced");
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
    let unknown = ask(&mut s, "status.read", json!({ "provider": "mammouth" }));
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
fn refuses_an_answer_that_is_not_mistral_status() {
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
    other["provider"] = json!("mammouth");
    assert!(check(&other).unwrap_err().contains("another provider"));
    let mut no_key: Value = serde_json::from_str(STATUS).unwrap();
    no_key["key"] = Value::Null;
    assert!(check(&no_key).unwrap_err().contains("API key"));
    let mut no_models: Value = serde_json::from_str(STATUS).unwrap();
    no_models["models"] = json!({});
    assert!(check(&no_models).is_err());
    assert!(check(&json!([])).is_err());
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods() {
    let mut s = server(&shared(Ok(STATUS.into())));
    let init = ask(&mut s, "initialize", json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], "mistral");
    assert_eq!(
        ask(&mut s, "tools/list", json!({}))["result"],
        json!({ "tools": [] })
    );
    assert_eq!(ask(&mut s, "nope", json!({}))["error"]["code"], -32601);
    assert!(s.handle("{").unwrap().contains("-32700"));
}
