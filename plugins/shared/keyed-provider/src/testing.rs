//! What the tests of a keyed provider's plugin share: a stand-in for Papote ([`Shared`]), the
//! plugin served behind the protocol ([`server`], [`ask`]), and the checks every such plugin
//! passes, each given the plugin's constructor (`OpenAi::new`) and, where it reads one, a status
//! of its own provider as the core would answer it.

use crate::Host;
use papote_plugin_sdk::{Plugin, Server};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;

struct Fake {
    answer: Result<String, String>,
    asked: Vec<String>,
}

/// A stand-in for Papote: gives every `provider.status` the same answer and keeps what was asked.
/// A clone shares both, so a test keeps one while the plugin owns the other.
#[derive(Clone)]
pub struct Shared(Rc<RefCell<Fake>>);

impl Shared {
    /// The params of every `provider.status` so far, oldest first.
    pub fn asked(&self) -> Vec<String> {
        self.0.borrow().asked.clone()
    }
}

impl Host for Shared {
    fn provider_status(&mut self, params: &str) -> Result<String, String> {
        let mut fake = self.0.borrow_mut();
        fake.asked.push(params.to_owned());
        fake.answer.clone()
    }
}

/// A stand-in host that answers `answer`.
pub fn shared(answer: Result<String, String>) -> Shared {
    Shared(Rc::new(RefCell::new(Fake {
        answer,
        asked: Vec::new(),
    })))
}

/// The plugin `new` makes over a clone of `host`, behind the protocol.
pub fn server<P: Plugin>(host: &Shared, new: impl FnOnce(Box<dyn Host>) -> P) -> Server<P> {
    Server::new(new(Box::new(host.clone())))
}

/// Sends one request and returns its answer, checked to hold the id and one of result and error.
pub fn ask<P: Plugin>(server: &mut Server<P>, method: &str, params: Value) -> Value {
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

/// `status.read {}` of a plugin whose host answers `status`: the status the views get, and what
/// the host was asked.
pub fn read_status<P: Plugin>(
    status: &str,
    new: impl FnOnce(Box<dyn Host>) -> P,
) -> (Value, Vec<String>) {
    let host = shared(Ok(status.into()));
    let got = ask(&mut server(&host, new), "status.read", json!({}));
    assert!(got.get("error").is_none(), "{got}");
    (got["result"]["status"].clone(), host.asked())
}

/// A Detect is asked for with `refresh: true` only, and params that are not `{ refresh?: bool }`
/// are refused before the host is asked anything.
pub fn detects_again_only_when_asked<P: Plugin>(
    status: &str,
    new: impl FnOnce(Box<dyn Host>) -> P,
) {
    let host = shared(Ok(status.into()));
    let mut s = server(&host, new);
    ask(&mut s, "status.read", json!({ "refresh": true }));
    ask(&mut s, "status.read", Value::Null);
    assert_eq!(host.asked(), [r#"{"refresh":true}"#, "{}"]);
    let bad = ask(&mut s, "status.read", json!({ "refresh": "yes" }));
    assert_eq!(bad["error"]["code"], -32602);
    let unknown = ask(&mut s, "status.read", json!({ "provider": "another" }));
    assert_eq!(unknown["error"]["code"], -32602);
    assert_eq!(host.asked().len(), 2, "a refused call asks nothing");
}

/// What the core refuses, the views read in the core's own words.
pub fn says_a_refusal_of_the_core_in_its_words<P: Plugin>(new: impl FnOnce(Box<dyn Host>) -> P) {
    let host = shared(Err("Papote is stopping".into()));
    let got = ask(&mut server(&host, new), "status.read", json!({}));
    assert_eq!(got["error"]["message"], "Papote is stopping");
    assert_eq!(got["error"]["code"], -32000);
}

/// An answer of the core that is not JSON is an error, never a status.
pub fn refuses_an_answer_that_is_no_json<P: Plugin>(new: impl FnOnce(Box<dyn Host>) -> P) {
    let host = shared(Ok("not json".into()));
    let got = ask(&mut server(&host, new), "status.read", json!({}));
    let message = got["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("no JSON"), "{got}");
}

/// The plugin's `check` takes `status`, its own provider's, and refuses it once it is `other`'s,
/// or lacks its key, its models or its tiers, or is no object.
pub fn refuses_what_is_not_its_status(
    status: &str,
    other: &str,
    check: impl Fn(&Value) -> Result<(), String>,
) {
    let own: Value = serde_json::from_str(status).unwrap();
    assert_eq!(check(&own), Ok(()));
    let with = |key: &str, value: Value| {
        let mut changed = own.clone();
        changed[key] = value;
        check(&changed)
    };
    let another = with("provider", json!(other)).unwrap_err();
    assert!(another.contains("another provider"), "{another}");
    let no_key = with("key", Value::Null).unwrap_err();
    assert!(no_key.contains("API key"), "{no_key}");
    assert!(with("models", json!({})).is_err());
    assert!(with("tiers", json!({})).is_err());
    assert!(check(&json!([])).is_err());
}

/// MCP's handshake names the plugin, which lends no tool; an unknown method and a message that
/// is not JSON are refused with their JSON-RPC codes.
pub fn answers_mcp_with_no_tool<P: Plugin>(name: &str, new: impl FnOnce(Box<dyn Host>) -> P) {
    let mut s = server(&shared(Err("never asked".into())), new);
    let init = ask(&mut s, "initialize", json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], name);
    assert_eq!(
        ask(&mut s, "tools/list", json!({}))["result"],
        json!({ "tools": [] })
    );
    assert_eq!(ask(&mut s, "nope", json!({}))["error"]["code"], -32601);
    assert!(s.handle("{").unwrap().contains("-32700"));
}
