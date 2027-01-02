//! `state.read` against a stand-in world: the parsing of `/api/version`, `/api/tags` and
//! `/api/ps`, the server not running, the sandbox refusing, something else answering, one list
//! failing leaving the other read, who started the server, and the protocol.

use crate::api::{self, BASE_URL, PS_URL, TAGS_URL, VERSION_URL};
use crate::plugin::{LIST_TOTAL, VERSION_TOTAL};
use crate::runs::{PULL, SERVE};
use crate::testing::{PS, Setup, Shared, TAGS, VERSION};
use serde_json::{Value, json};
use std::time::Duration;

fn read(host: &Shared) -> Value {
    Setup::with(host.clone()).result("state.read", json!({}))
}

fn with(url: &str, answer: crate::host::Answer) -> Shared {
    let host = Shared::default();
    host.get(url, answer);
    host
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
    assert_eq!(models[1]["quantization"], "F16");
}

#[test]
fn a_model_with_little_in_it_still_reads_and_one_with_no_name_is_dropped() {
    let models = api::parse_tags(br#"{ "models": [ { "model": "phi3:mini" }, { "size": 1 }, { "name": "  " }, { "name": "x", "size": -1, "details": null } ] }"#).unwrap();
    let names: Vec<&str> = models.iter().map(|m| m["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["phi3:mini", "x"]);
    assert_eq!(models[1]["size"], Value::Null, "a negative size is no size");
}

#[test]
fn no_model_is_an_empty_list() {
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
fn parses_the_running_models_and_cuts_a_long_name() {
    let running = api::parse_ps(PS.as_bytes()).unwrap();
    assert_eq!(running[0]["sizeVram"], 3825205248u64);
    assert_eq!(running[0]["expiresAt"], "2026-12-17T14:38:31.83753+01:00");
    let body = json!({ "models": [ { "name": "é".repeat(300) } ] }).to_string();
    assert_eq!(
        api::parse_tags(body.as_bytes()).unwrap()[0]["name"]
            .as_str()
            .unwrap()
            .chars()
            .count(),
        201
    );
}

#[test]
fn reads_the_server_its_models_what_runs_and_who_started_it() {
    let host = Shared::default();
    let state = read(&host);
    assert_eq!(state["server"], "up");
    assert_eq!(state["url"], BASE_URL);
    assert_eq!(state["readAt"], 1_000_000);
    assert_eq!(state["version"], "0.5.7");
    assert_eq!(state["models"].as_array().unwrap().len(), 2);
    assert_eq!(state["running"][0]["name"], "llama3.2:latest");
    // No run of the plugin's: started outside Papote.
    assert_eq!(state["origin"], "outside");
    assert_eq!(state["startedAt"], Value::Null);
    assert_eq!(state["starting"], false);
    assert_eq!(state["download"], Value::Null);
    assert_eq!(state["loading"], json!([]));
    let urls: Vec<String> = host.asked();
    assert_eq!(
        urls,
        [
            format!("GET {VERSION_URL}"),
            format!("GET {TAGS_URL}"),
            format!("GET {PS_URL}")
        ]
    );
    assert_eq!(host.run_methods(), ["run.list"]);
}

#[test]
fn an_ollama_papote_started_is_its_own() {
    let host = Shared::default();
    host.live("r9", SERVE, 990_000);
    let state = read(&host);
    assert_eq!(state["origin"], "papote");
    assert_eq!(state["startedAt"], 990_000);
}

#[test]
fn runs_that_cannot_be_listed_leave_the_origin_unknown() {
    // The Dashboard panel's view does not act for the person: the core refuses it the runs.
    let host = Shared::default();
    host.0.borrow_mut().list_refused = true;
    let state = read(&host);
    assert_eq!(state["server"], "up");
    assert_eq!(state["origin"], "unknown");
}

#[test]
fn ollama_not_running_is_down_and_nothing_else_is_asked_of_it() {
    let host = with(VERSION_URL, Err("the connection was refused".into()));
    let state = read(&host);
    assert_eq!(state["server"], "down");
    assert_eq!(state["reason"], "the connection was refused");
    assert_eq!(state["models"], Value::Null);
    assert_eq!(state["running"], Value::Null);
    assert_eq!(state["origin"], Value::Null);
    assert_eq!(host.asked().len(), 1);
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
    assert!(state["reason"].as_str().unwrap().contains("no JSON"));
}

#[test]
fn a_failed_list_leaves_the_other_read() {
    let state = read(&with(TAGS_URL, Ok((500, Vec::new()))));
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
    assert!(VERSION_TOTAL + LIST_TOTAL * 2 < Duration::from_secs(15));
    let host = Shared::default();
    read(&host);
    assert_eq!(
        host.0.borrow().totals,
        [VERSION_TOTAL, LIST_TOTAL, LIST_TOTAL]
    );
}

#[test]
fn a_download_under_way_is_followed_again_by_a_component_started_anew() {
    let host = Shared::default();
    host.live("r3", PULL, 1);
    host.0.borrow_mut().files.insert(
        crate::download::FILE.into(),
        json!({ "run": "r3", "model": "qwen3:8b", "layers": [] }).to_string(),
    );
    let mut setup = Setup::with(host.clone());
    let state = setup.result("state.read", json!({}));
    assert_eq!(state["download"]["model"], "qwen3:8b");
    assert_eq!(state["download"]["state"], "running");
    assert_eq!(setup.timers().len(), 1, "the follow timer is set");
    // A file naming a run the core no longer has (Papote restarted): nothing to follow, the file goes.
    let other = Shared::default();
    other.live("r4", PULL, 1);
    other.0.borrow_mut().files.insert(
        crate::download::FILE.into(),
        json!({ "run": "r3", "model": "x:y" }).to_string(),
    );
    assert_eq!(read(&other)["download"], Value::Null);
    assert!(!other.0.borrow().files.contains_key(crate::download::FILE));
}

#[test]
fn a_download_that_ended_while_no_component_followed_it_is_told_once() {
    let host = Shared::default();
    host.live("r3", PULL, 1);
    host.print("r3", "pulling manifest\nsuccess\n");
    host.end("r3", "succeeded", Some(0));
    host.0.borrow_mut().files.insert(
        crate::download::FILE.into(),
        json!({ "run": "r3", "model": "qwen3:8b", "layers": [] }).to_string(),
    );
    let mut setup = Setup::with(host.clone());
    let state = setup.result("state.read", json!({}));
    assert_eq!(state["download"]["state"], "done");
    let sent = setup.sent();
    assert_eq!(
        crate::testing::notes(&sent, "notify")[0]["title"],
        "qwen3:8b downloaded"
    );
    assert!(host.run("r3").is_none() && !host.0.borrow().files.contains_key(crate::download::FILE));
    setup.result("state.read", json!({}));
    assert!(
        crate::testing::notes(&setup.sent(), "notify").is_empty(),
        "never again"
    );
}

#[test]
fn an_ended_download_whose_read_fails_at_first_is_told_at_the_next_tick() {
    let host = Shared::default();
    host.live("r3", PULL, 1);
    host.end("r3", "succeeded", Some(0));
    host.0.borrow_mut().files.insert(
        crate::download::FILE.into(),
        json!({ "run": "r3", "model": "qwen3:8b", "layers": [] }).to_string(),
    );
    host.0.borrow_mut().read_refusal = Some("run.read: busy".into());
    let mut setup = Setup::with(host.clone());
    setup.result("state.read", json!({}));
    assert_eq!(setup.timers().len(), 1, "the follow timer is set");
    assert!(crate::testing::notes(&setup.sent(), "notify").is_empty());
    host.0.borrow_mut().read_refusal = None;
    assert_eq!(crate::testing::notes(&setup.tick(), "notify").len(), 1);
}

#[test]
fn answers_mcp_with_no_tool_and_refuses_unknown_methods_and_params() {
    let mut setup = Setup::new();
    assert_eq!(
        setup.ask("initialize", json!({}))["result"]["serverInfo"]["name"],
        "ollama"
    );
    assert_eq!(
        setup.ask("tools/list", json!({}))["result"],
        json!({ "tools": [] })
    );
    assert_eq!(setup.ask("nope", json!({}))["error"]["code"], -32601);
    assert_eq!(
        setup.ask("state.read", json!({ "x": 1 }))["error"]["code"],
        -32602
    );
    assert!(setup.server.handle("{").unwrap().contains("-32700"));
}
