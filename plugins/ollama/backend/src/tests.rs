//! The protocol against a stand-in network: the parsing of `/api/version`, `/api/tags` and
//! `/api/ps`, the server not running, the sandbox refusing, something else answering, and one
//! list failing leaving the other read.

use crate::api::{self, BASE_URL, PS_URL, TAGS_URL, VERSION_URL};
use crate::plugin::{CONNECT, LIST_TOTAL, Ollama, VERSION_TOTAL};
use papote_plugin_sdk::Server;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

const VERSION: &str = r#"{ "version": "0.5.7" }"#;

/// As Ollama 0.5 answers `/api/tags`, two models.
const TAGS: &str = r#"{ "models": [
  { "name": "llama3.2:latest", "model": "llama3.2:latest", "modified_at": "2026-12-10T09:12:44.123456789+01:00",
    "size": 2019393189, "digest": "a80c4f17acd5",
    "details": { "parent_model": "", "format": "gguf", "family": "llama", "families": ["llama"],
                 "parameter_size": "3.2B", "quantization_level": "Q4_K_M" } },
  { "name": "nomic-embed-text:latest", "modified_at": "2026-11-02T18:00:00Z", "size": 274302450,
    "details": { "format": "gguf", "family": "nomic-bert", "parameter_size": "137M", "quantization_level": "F16" } }
] }"#;

/// As Ollama answers `/api/ps`, one model loaded.
const PS: &str = r#"{ "models": [
  { "name": "llama3.2:latest", "model": "llama3.2:latest", "size": 3825205248, "digest": "a80c4f17acd5",
    "details": { "parameter_size": "3.2B", "quantization_level": "Q4_K_M" },
    "expires_at": "2026-12-17T14:38:31.83753+01:00", "size_vram": 3825205248, "context_length": 4096 }
] }"#;

type Answer = Result<(u16, Vec<u8>), String>;

struct Fake {
    answers: HashMap<&'static str, Answer>,
    asked: Vec<(String, Duration)>,
}

impl Default for Fake {
    fn default() -> Self {
        let ok = |body: &str| Ok((200, body.as_bytes().to_vec()));
        Fake {
            answers: HashMap::from([
                (VERSION_URL, ok(VERSION)),
                (TAGS_URL, ok(TAGS)),
                (PS_URL, ok(PS)),
            ]),
            asked: Vec::new(),
        }
    }
}

#[derive(Clone, Default)]
struct Shared(Rc<RefCell<Fake>>);

impl crate::plugin::Host for Shared {
    fn get(&mut self, url: &str, _max: usize, total: Duration) -> Answer {
        let mut fake = self.0.borrow_mut();
        fake.asked.push((url.to_owned(), total));
        fake.answers
            .get(url)
            .cloned()
            .unwrap_or_else(|| panic!("no answer for {url}"))
    }
    fn now_ms(&mut self) -> u64 {
        1_000_000
    }
}

fn with(url: &'static str, answer: Answer) -> Shared {
    let host = Shared::default();
    host.0.borrow_mut().answers.insert(url, answer);
    host
}

fn ask(server: &mut Server<Ollama>, method: &str, params: Value) -> Value {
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

fn read(host: &Shared) -> Value {
    let mut s = Server::new(Ollama::new(Box::new(host.clone())));
    ask(&mut s, "state.read", json!({}))["result"].clone()
}

#[test]
fn parses_the_version() {
    assert_eq!(api::parse_version(VERSION.as_bytes()).unwrap(), "0.5.7");
    assert!(
        api::parse_version(b"{}")
            .unwrap_err()
            .contains("no version")
    );
    assert!(
        api::parse_version(b"<html>")
            .unwrap_err()
            .contains("no JSON")
    );
    assert!(
        api::parse_version(b"[1]")
            .unwrap_err()
            .contains("not a JSON object")
    );
}

#[test]
fn parses_the_local_models_keeping_what_a_person_reads() {
    let models = api::parse_tags(TAGS.as_bytes()).unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!(
        models[0],
        json!({ "name": "llama3.2:latest", "size": 2019393189u64, "modifiedAt": "2026-12-10T09:12:44.123456789+01:00",
                "parameterSize": "3.2B", "quantization": "Q4_K_M", "family": "llama", "format": "gguf" })
    );
    assert_eq!(models[1]["name"], "nomic-embed-text:latest");
    assert_eq!(models[1]["quantization"], "F16");
}

#[test]
fn a_model_with_little_in_it_still_reads_and_one_with_no_name_is_dropped() {
    let models = api::parse_tags(
        br#"{ "models": [ { "model": "phi3:mini" }, { "size": 1 }, { "name": "  " }, { "name": "x", "size": -1, "details": null } ] }"#,
    )
    .unwrap();
    let names: Vec<&str> = models.iter().map(|m| m["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["phi3:mini", "x"]);
    assert_eq!(models[0]["size"], Value::Null);
    assert_eq!(models[0]["parameterSize"], Value::Null);
    assert_eq!(models[1]["size"], Value::Null, "a negative size is no size");
}

#[test]
fn no_model_is_an_empty_list() {
    assert_eq!(
        api::parse_tags(br#"{ "models": [] }"#).unwrap(),
        Vec::<Value>::new()
    );
    assert_eq!(
        api::parse_tags(br#"{ "models": null }"#).unwrap(),
        Vec::<Value>::new()
    );
    assert_eq!(api::parse_ps(b"{}").unwrap(), Vec::<Value>::new());
    assert!(
        api::parse_ps(br#"{ "models": "x" }"#)
            .unwrap_err()
            .contains("not a list")
    );
}

#[test]
fn parses_the_running_models() {
    let running = api::parse_ps(PS.as_bytes()).unwrap();
    assert_eq!(
        running,
        [
            json!({ "name": "llama3.2:latest", "size": 3825205248u64, "sizeVram": 3825205248u64,
                 "expiresAt": "2026-12-17T14:38:31.83753+01:00", "contextLength": 4096,
                 "parameterSize": "3.2B", "quantization": "Q4_K_M" })
        ]
    );
}

#[test]
fn cuts_a_long_name() {
    let long = "é".repeat(300);
    let body = json!({ "models": [ { "name": long } ] }).to_string();
    let name = api::parse_tags(body.as_bytes()).unwrap()[0]["name"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(name.chars().count(), 201);
}

#[test]
fn reads_the_server_its_models_and_what_runs() {
    let host = Shared::default();
    let state = read(&host);
    assert_eq!(state["server"], "up");
    assert_eq!(state["url"], BASE_URL);
    assert_eq!(state["readAt"], 1_000_000);
    assert_eq!(state["version"], "0.5.7");
    assert_eq!(state["reason"], Value::Null);
    assert_eq!(state["models"].as_array().unwrap().len(), 2);
    assert_eq!(state["running"][0]["name"], "llama3.2:latest");
    assert_eq!(state["modelsError"], Value::Null);
    assert_eq!(state["runningError"], Value::Null);
    let asked: Vec<String> = host
        .0
        .borrow()
        .asked
        .iter()
        .map(|(u, _)| u.clone())
        .collect();
    assert_eq!(asked, [VERSION_URL, TAGS_URL, PS_URL]);
}

#[test]
fn ollama_not_running_is_down_and_nothing_else_is_asked() {
    let host = with(VERSION_URL, Err("the connection was refused".into()));
    let state = read(&host);
    assert_eq!(state["server"], "down");
    assert_eq!(state["reason"], "the connection was refused");
    assert_eq!(state["version"], Value::Null);
    assert_eq!(state["models"], Value::Null);
    assert_eq!(state["running"], Value::Null);
    assert_eq!(host.0.borrow().asked.len(), 1);
}

#[test]
fn a_sandbox_refusal_is_told_apart_from_a_server_down() {
    let why = "refused by the Papote sandbox: http://127.0.0.1:11434 is not in the plugin's network grant";
    let state = read(&with(VERSION_URL, Err(why.into())));
    assert_eq!(state["server"], "refused");
    assert_eq!(state["reason"], why);
}

#[test]
fn something_else_answering_is_an_error_not_ollama() {
    let state = read(&with(VERSION_URL, Ok((404, b"not found".to_vec()))));
    assert_eq!(state["server"], "error");
    assert!(
        state["reason"].as_str().unwrap().contains("HTTP 404"),
        "{state}"
    );
    let state = read(&with(VERSION_URL, Ok((200, b"<html>".to_vec()))));
    assert_eq!(state["server"], "error");
    assert!(state["reason"].as_str().unwrap().contains("no JSON"));
}

#[test]
fn a_failed_list_leaves_the_other_read() {
    let state = read(&with(TAGS_URL, Ok((500, Vec::new()))));
    assert_eq!(state["server"], "up");
    assert_eq!(state["models"], Value::Null);
    assert_eq!(state["modelsError"], "Ollama's /api/tags answered HTTP 500");
    assert_eq!(state["running"][0]["name"], "llama3.2:latest");

    let state = read(&with(
        PS_URL,
        Err("Ollama did not answer within 5 s".into()),
    ));
    assert_eq!(state["models"].as_array().unwrap().len(), 2);
    assert_eq!(state["runningError"], "Ollama did not answer within 5 s");
}

#[test]
fn the_reads_fit_in_the_handlers_limit() {
    assert!(CONNECT <= VERSION_TOTAL);
    assert!(VERSION_TOTAL + LIST_TOTAL * 2 < Duration::from_secs(15));
    let host = Shared::default();
    read(&host);
    let totals: Vec<Duration> = host.0.borrow().asked.iter().map(|(_, t)| *t).collect();
    assert_eq!(totals, [VERSION_TOTAL, LIST_TOTAL, LIST_TOTAL]);
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods_and_params() {
    let mut s = Server::new(Ollama::new(Box::new(Shared::default())));
    let init = ask(&mut s, "initialize", json!({}));
    assert_eq!(init["result"]["serverInfo"]["name"], "ollama");
    assert_eq!(
        ask(&mut s, "tools/list", json!({}))["result"],
        json!({ "tools": [] })
    );
    assert_eq!(ask(&mut s, "nope", json!({}))["error"]["code"], -32601);
    assert_eq!(
        ask(&mut s, "state.read", json!({ "x": 1 }))["error"]["code"],
        -32602
    );
    assert!(s.handle("{").unwrap().contains("-32700"));
}
