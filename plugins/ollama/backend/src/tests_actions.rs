//! The tab's actions against a stand-in world: starting and stopping Ollama (only the one Papote
//! started), searching the catalogue, a tag's size, loading and unloading (an embedding model
//! included), and deleting.

use crate::api::{PS_URL, TAGS_URL, VERSION_URL};
use crate::follow::{LOAD_LIMIT_MS, START_LIMIT_MS};
use crate::names::api;
use crate::runs::{REMOVE, SERVE};
use crate::testing::{Setup, Shared, events, ok};
use serde_json::{Value, json};

const MANIFEST: &str = r#"{"layers":[{"digest":"sha256:3e4cb14174460404e7a233e531675303b2fbf7749c02f91864fe311ab6344e4f","size":5000}],"config":{"digest":"sha256:e18a783aae5525fd2852fc94c985541a77e791e034abc2d3056474d59de336fc","size":7}}"#;

fn down() -> Shared {
    let host = Shared::default();
    host.get(VERSION_URL, Err("the connection was refused".into()));
    host
}

#[test]
fn start_runs_ollama_serve_and_waits_until_it_answers() {
    let host = down();
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.result("server.start", json!({})),
        json!({ "starting": true })
    );
    let (method, params) = host.0.borrow().run_calls.last().cloned().unwrap();
    assert_eq!(method, "run.start");
    assert_eq!(
        (
            params["script"].clone(),
            params["program"].clone(),
            params["args"].clone()
        ),
        (json!(SERVE), json!("ollama"), json!(["serve"]))
    );
    assert_eq!(setup.result("state.read", json!({}))["starting"], true);
    // A second press while it starts starts nothing more.
    assert_eq!(
        setup.result("server.start", json!({})),
        json!({ "starting": true })
    );
    assert!(
        events(&setup.tick(), "changed").is_empty(),
        "not answering yet"
    );
    host.get(VERSION_URL, ok(r#"{ "version": "0.5.7" }"#));
    let sent = setup.tick();
    assert_eq!(events(&sent, "changed").len(), 1);
    assert!(
        sent.iter()
            .any(|m| m["method"] == "view.event" || m["method"] == "notice")
    );
    let state = setup.result("state.read", json!({}));
    assert_eq!(
        (state["origin"].clone(), state["starting"].clone()),
        (json!("papote"), json!(false))
    );
    assert_eq!(
        host.run_methods()
            .iter()
            .filter(|m| *m == "run.start")
            .count(),
        1
    );
}

#[test]
fn a_start_that_never_answers_is_told_and_the_next_start_replaces_it() {
    let host = down();
    let mut setup = Setup::with(host.clone());
    setup.result("server.start", json!({}));
    host.later(START_LIMIT_MS);
    let failed = events(&setup.tick(), "failed");
    assert_eq!(
        failed,
        [
            json!({ "what": "start", "reason": "Ollama did not answer within 30 s; Start stops this try and starts it again" })
        ]
    );
    // A tick may not stop a run: it is still there, until the person's next Start.
    assert_eq!(host.run("r1").unwrap()["state"], "running");
    assert_eq!(setup.result("state.read", json!({}))["starting"], false);
    assert_eq!(
        setup.result("server.start", json!({})),
        json!({ "starting": true })
    );
    assert_eq!(host.run("r1").unwrap()["state"], "stopped");
    assert_eq!(host.run("r2").unwrap()["state"], "running");
}

#[test]
fn a_start_that_ends_says_what_ollama_printed() {
    let host = down();
    let mut setup = Setup::with(host.clone());
    setup.result("server.start", json!({}));
    host.print(
        "r1",
        "Error: listen tcp 127.0.0.1:11434: bind: address already in use\n",
    );
    host.end("r1", "failed", Some(1));
    let failed = events(&setup.tick(), "failed");
    assert_eq!(
        failed[0]["reason"],
        "ollama serve ended before it answered: listen tcp 127.0.0.1:11434: bind: address already in use"
    );
    assert!(host.run("r1").is_none(), "the ended run is forgotten");
}

#[test]
fn no_ollama_on_the_path_is_said_and_remembered() {
    let host = down();
    host.0.borrow_mut().start_refusal = Some("run.start: ollama was not found on your PATH".into());
    let mut setup = Setup::with(host.clone());
    let why = setup.error("server.start", json!({}));
    assert!(
        why.contains("install Ollama from ollama.com/download"),
        "{why}"
    );
    assert_eq!(
        setup.result("state.read", json!({}))["programMissing"],
        true
    );
    host.0.borrow_mut().start_refusal =
        Some("run.start: this workspace has no folder, so it has no scripts to run".into());
    assert!(
        setup
            .error("server.start", json!({}))
            .contains("workspace with a folder")
    );
    assert_eq!(
        setup.result("state.read", json!({}))["programMissing"],
        false
    );
}

#[test]
fn start_does_nothing_when_ollama_already_answers() {
    let host = Shared::default();
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.result("server.start", json!({})),
        json!({ "starting": false })
    );
    assert!(!host.run_methods().contains(&"run.start".to_owned()));
}

#[test]
fn stop_stops_only_the_ollama_papote_started() {
    let host = Shared::default();
    let mut setup = Setup::with(host.clone());
    let why = setup.error("server.stop", json!({}));
    assert_eq!(
        why,
        "Papote did not start this Ollama, so it does not stop it."
    );
    assert!(
        !host.run_methods().contains(&"run.stop".to_owned()),
        "an Ollama started elsewhere is never stopped"
    );
    host.live("r7", SERVE, 5);
    assert_eq!(
        setup.result("server.stop", json!({})),
        json!({ "stopped": true })
    );
    assert_eq!(host.run("r7").unwrap()["state"], "stopped");
}

#[test]
fn search_tells_results_none_and_a_page_it_cannot_read_apart() {
    let host = Shared::default();
    let url = "https://ollama.com/search?q=qwen3";
    host.get(url, ok(r#"<div data-result-count="1"></div><a href="/library/qwen3"><h2><span>qwen3</span></h2><span>8b</span></a>"#));
    let mut setup = Setup::with(host.clone());
    let found = setup.result("catalogue.search", json!({ "query": "qwen3" }));
    assert_eq!(found["state"], "results");
    assert_eq!(found["results"][0]["sizes"], json!(["8b"]));
    host.get(
        url,
        ok(r#"<div data-result-count="0"></div><li>No models found.</li>"#),
    );
    assert_eq!(
        setup.result("catalogue.search", json!({ "query": "qwen3" }))["state"],
        "none"
    );
    host.get(url, Ok((503, b"busy".to_vec())));
    let unreadable = setup.result("catalogue.search", json!({ "query": "qwen3" }));
    assert_eq!(
        (unreadable["state"].clone(), unreadable["reason"].clone()),
        (json!("unreadable"), json!("ollama.com answered HTTP 503"))
    );
    host.get(url, Err("the name ollama.com did not resolve".into()));
    assert!(
        setup.result("catalogue.search", json!({ "query": "qwen3" }))["reason"]
            .as_str()
            .unwrap()
            .contains("could not be reached")
    );
    assert_eq!(
        setup.ask("catalogue.search", json!({ "query": " " }))["error"]["code"],
        -32602
    );
}

#[test]
fn a_tags_size_is_read_from_the_registry() {
    let host = Shared::default();
    host.get(
        "https://registry.ollama.ai/v2/library/qwen3/manifests/8b",
        ok(MANIFEST),
    );
    host.get(
        "https://registry.ollama.ai/v2/library/qwen3/manifests/9b",
        Ok((404, br#"{"errors":[{"code":"MANIFEST_UNKNOWN"}]}"#.to_vec())),
    );
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.result("model.size", json!({ "name": "qwen3:8b" })),
        json!({ "name": "qwen3:8b", "found": true, "size": 5007, "page": "https://ollama.com/library/qwen3" })
    );
    assert_eq!(
        setup.result("model.size", json!({ "name": "qwen3:9b" }))["found"],
        false
    );
    assert!(
        setup
            .error("model.size", json!({ "name": "qwen3:10b" }))
            .contains("registry.ollama.ai could not be reached")
    );
    // A name that is not one never reaches the network.
    let before = host.asked().len();
    assert_eq!(
        setup.ask("model.size", json!({ "name": "../../etc" }))["error"]["code"],
        -32602
    );
    assert_eq!(host.asked().len(), before);
}

#[test]
fn load_and_unload_ask_ollama_to_keep_the_model_or_not() {
    let host = Shared::default();
    host.post(&api("/api/generate"), ok(r#"{"done":true}"#));
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.result("model.load", json!({ "name": "llama3.2:latest" })),
        json!({ "state": "loaded" })
    );
    assert_eq!(
        setup.result("model.unload", json!({ "name": "llama3.2:latest" })),
        json!({ "state": "unloaded" })
    );
    let posts: Vec<String> = host
        .asked()
        .into_iter()
        .filter(|a| a.starts_with("POST"))
        .collect();
    assert_eq!(
        posts,
        [
            format!(
                "POST {} {}",
                api("/api/generate"),
                json!({ "model": "llama3.2:latest" })
            ),
            format!(
                "POST {} {}",
                api("/api/generate"),
                json!({ "model": "llama3.2:latest", "keep_alive": 0 })
            ),
        ]
    );
    assert_eq!(events(&setup.sent(), "changed").len(), 1);
}

#[test]
fn an_embedding_model_is_loaded_by_embed() {
    let host = Shared::default();
    host.post(
        &api("/api/generate"),
        Ok((
            400,
            br#"{"error":"\"nomic-embed-text:latest\" does not support generate"}"#.to_vec(),
        )),
    );
    host.post(&api("/api/embed"), ok(r#"{"embeddings":[]}"#));
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.result("model.load", json!({ "name": "nomic-embed-text:latest" })),
        json!({ "state": "loaded" })
    );
    assert!(
        host.asked()
            .last()
            .unwrap()
            .starts_with(&format!("POST {}", api("/api/embed")))
    );
}

#[test]
fn a_slow_load_is_followed_until_ollama_lists_it() {
    let host = Shared::default();
    host.post(
        &api("/api/generate"),
        Err("it did not finish within 10 s".into()),
    );
    host.get(PS_URL, ok(r#"{"models":[]}"#));
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.result("model.load", json!({ "name": "nomic-embed-text:latest" })),
        json!({ "state": "loading" })
    );
    assert_eq!(
        setup.result("state.read", json!({}))["loading"],
        json!(["nomic-embed-text:latest"])
    );
    assert!(events(&setup.tick(), "changed").is_empty());
    host.get(
        PS_URL,
        ok(r#"{"models":[{"name":"nomic-embed-text:latest"}]}"#),
    );
    assert_eq!(events(&setup.tick(), "changed").len(), 1);
    assert_eq!(setup.result("state.read", json!({}))["loading"], json!([]));
    // One that never shows is given up, and said.
    host.get(PS_URL, ok(r#"{"models":[]}"#));
    setup.result("model.load", json!({ "name": "llama3.2:latest" }));
    host.later(LOAD_LIMIT_MS);
    assert_eq!(
        events(&setup.tick(), "failed")[0]["reason"],
        "llama3.2:latest did not load within 2 minutes"
    );
}

#[test]
fn an_action_takes_only_a_model_ollama_lists() {
    let host = Shared::default();
    let mut setup = Setup::with(host.clone());
    for name in ["qwen3:8b", "-h", ""] {
        assert!(
            setup.ask("model.load", json!({ "name": name }))["error"].is_object(),
            "{name}"
        );
        assert!(
            setup.ask("model.delete", json!({ "name": name }))["error"].is_object(),
            "{name}"
        );
    }
    assert!(!host.asked().iter().any(|a| a.starts_with("POST")));
    assert!(!host.run_methods().contains(&"run.start".to_owned()));
    host.get(TAGS_URL, Ok((500, Vec::new())));
    assert!(
        setup
            .error("model.unload", json!({ "name": "llama3.2:latest" }))
            .contains("HTTP 500")
    );
    host.get(TAGS_URL, ok(crate::testing::TAGS));
    host.post(
        &api("/api/generate"),
        Ok((
            500,
            br#"{"error":"model requires more system memory (9 GiB) than is available (4 GiB)"}"#
                .to_vec(),
        )),
    );
    assert_eq!(
        setup.error("model.load", json!({ "name": "llama3.2:latest" })),
        "model requires more system memory (9 GiB) than is available (4 GiB)"
    );
}

#[test]
fn delete_unloads_a_loaded_model_then_runs_ollama_rm() {
    let host = Shared::default();
    host.post(&api("/api/generate"), ok(r#"{"done":true}"#));
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.result("model.delete", json!({ "name": "llama3.2:latest" })),
        json!({ "removing": "llama3.2:latest" })
    );
    assert!(
        host.asked().iter().any(|a| a.contains("\"keep_alive\":0")),
        "loaded: unloaded first"
    );
    let (_, params) = host.0.borrow().run_calls.last().cloned().unwrap();
    assert_eq!(
        (params["script"].clone(), params["args"].clone()),
        (json!(REMOVE), json!(["rm", "llama3.2:latest"]))
    );
    assert_eq!(
        setup.result("state.read", json!({}))["removing"],
        "llama3.2:latest"
    );
    assert!(
        setup
            .error("model.delete", json!({ "name": "nomic-embed-text:latest" }))
            .contains("one at a time")
    );
    host.end("r1", "succeeded", Some(0));
    assert_eq!(events(&setup.tick(), "changed").len(), 1);
    assert_eq!(
        setup.result("state.read", json!({}))["removing"],
        Value::Null
    );
}

#[test]
fn a_failed_delete_says_what_ollama_printed() {
    let host = Shared::default();
    let mut setup = Setup::with(host.clone());
    setup.result("model.delete", json!({ "name": "nomic-embed-text:latest" }));
    assert!(
        !host.asked().iter().any(|a| a.starts_with("POST")),
        "not loaded: no unload"
    );
    host.print("r1", "Error: model 'nomic-embed-text:latest' not found\n");
    host.end("r1", "failed", Some(1));
    assert_eq!(
        events(&setup.tick(), "failed")[0],
        json!({ "what": "delete", "reason": "ollama rm nomic-embed-text:latest failed: model 'nomic-embed-text:latest' not found" })
    );
    assert_eq!(
        setup.timers().last(),
        Some(&papote_plugin_sdk::TimerChange::Stop {
            id: "follow".into()
        })
    );
}
