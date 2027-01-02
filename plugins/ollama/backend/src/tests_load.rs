//! Load and Unload against a stand-in world: a quick load and an unload, an embedding model, a
//! slow load left to `ollama run` and followed to its end, the handler's one deadline, and an
//! unload or a delete that stops a load under way.

use crate::api::{PS_URL, TAGS_URL};
use crate::follow::{LOAD_LIMIT_MS, LOAD_MAX_MS};
use crate::loads::{BUDGET_MS, LOAD_TOTAL};
use crate::names::api;
use crate::runs::{LOAD, REMOVE};
use crate::testing::{Setup, Shared, events, ok};
use serde_json::{Value, json};
use std::time::Duration;

const SLOW: &str = "Ollama did not answer within 8 s";

/// A world where `/api/generate` answers too late: the load is left to `ollama run`.
fn slow() -> (Shared, Setup) {
    let host = Shared::default();
    host.post(&api("/api/generate"), Err(SLOW.into()));
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.result("model.load", json!({ "name": "llama3.2:latest" })),
        json!({ "state": "loading" })
    );
    (host, setup)
}

fn posts(host: &Shared) -> Vec<String> {
    host.asked()
        .into_iter()
        .filter(|a| a.starts_with("POST"))
        .collect()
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
    let body = |keep: Option<u64>| {
        let mut b = json!({ "model": "llama3.2:latest" });
        if let Some(k) = keep {
            b["keep_alive"] = json!(k);
        }
        format!("POST {} {b}", api("/api/generate"))
    };
    assert_eq!(posts(&host), [body(None), body(Some(0))]);
    assert_eq!(events(&setup.sent(), "changed").len(), 1);
    assert!(host.run_methods().iter().all(|m| m != "run.start"));
}

#[test]
fn an_embedding_model_is_loaded_by_embed_and_a_slow_one_is_a_failure() {
    let host = Shared::default();
    let refusal = br#"{"error":"\"nomic-embed-text:latest\" does not support generate"}"#;
    host.post(&api("/api/generate"), Ok((400, refusal.to_vec())));
    host.post(&api("/api/embed"), ok(r#"{"embeddings":[]}"#));
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.result("model.load", json!({ "name": "nomic-embed-text:latest" })),
        json!({ "state": "loaded" })
    );
    assert!(
        posts(&host)
            .last()
            .unwrap()
            .starts_with(&format!("POST {}", api("/api/embed")))
    );
    // `ollama run` cannot load it with no input: too slow is said as it is.
    let host = Shared::default();
    host.post(&api("/api/generate"), Ok((400, refusal.to_vec())));
    host.post(&api("/api/embed"), Err(SLOW.into()));
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.error("model.load", json!({ "name": "nomic-embed-text:latest" })),
        "nomic-embed-text:latest did not load within 8 seconds, the longest this tab waits for an embedding model."
    );
    assert!(host.run_methods().iter().all(|m| m != "run.start"));
    assert_eq!(setup.result("state.read", json!({}))["loading"], json!([]));
}

#[test]
fn a_slow_load_runs_ollama_run_and_follows_it_to_its_end() {
    let (host, mut setup) = slow();
    let (method, params) = host.0.borrow().run_calls.last().cloned().unwrap();
    assert_eq!(
        (
            method.as_str(),
            params["script"].clone(),
            params["args"].clone()
        ),
        ("run.start", json!(LOAD), json!(["run", "llama3.2:latest"]))
    );
    assert_eq!(params["env"]["OLLAMA_HOST"], crate::api::BASE_URL);
    assert_eq!(
        setup.result("state.read", json!({}))["loading"],
        json!(["llama3.2:latest"])
    );
    assert_eq!(
        setup.result("model.load", json!({ "name": "llama3.2:latest" })),
        json!({ "state": "loading" }),
        "pressed again: the same load"
    );
    // Past the old 2 minutes, while its run lives, it is still followed.
    host.later(LOAD_LIMIT_MS + 1);
    assert!(setup.tick().is_empty());
    host.end("r1", "succeeded", Some(0));
    assert_eq!(events(&setup.tick(), "changed").len(), 1);
    assert!(host.run("r1").is_none(), "forgotten");
    assert_eq!(setup.result("state.read", json!({}))["loading"], json!([]));
}

#[test]
fn a_slow_load_that_fails_says_what_ollama_printed() {
    let (host, mut setup) = slow();
    host.print(
        "r1",
        "Error: model requires more system memory (9 GiB) than is available (4 GiB)\n",
    );
    host.end("r1", "failed", Some(1));
    assert_eq!(
        events(&setup.tick(), "failed")[0],
        json!({ "what": "load", "reason": "llama3.2:latest did not load: model requires more system memory (9 GiB) than is available (4 GiB)" })
    );
    // One slow load at a time: the core has one live run of the script.
    let (_host, mut setup) = slow();
    assert!(
        setup
            .error("model.load", json!({ "name": "nomic-embed-text:latest" }))
            .contains("llama3.2:latest is loading: one slow load at a time")
    );
}

#[test]
fn a_followed_load_ends_even_when_the_runs_cannot_be_read() {
    let (host, mut setup) = slow();
    host.0.borrow_mut().list_refused = true;
    host.later(LOAD_LIMIT_MS - 1);
    assert!(setup.tick().is_empty());
    host.later(1);
    assert_eq!(
        events(&setup.tick(), "failed")[0]["reason"],
        "Papote could not see the load of llama3.2:latest for 2 minutes, so it stopped following it: look in the Models list whether it is loaded"
    );
    assert_eq!(
        setup.timers().last(),
        Some(&papote_plugin_sdk::TimerChange::Stop {
            id: "follow".into()
        })
    );
}

#[test]
fn a_load_is_followed_at_most_fifteen_minutes_and_unload_stops_it_then() {
    let (host, mut setup) = slow();
    host.later(LOAD_MAX_MS);
    assert!(
        events(&setup.tick(), "failed")[0]["reason"]
            .as_str()
            .unwrap()
            .contains("did not load within 15 minutes")
    );
    assert_eq!(host.run("r1").unwrap()["state"], "running");
    host.post_only(&api("/api/generate"), ok(r#"{"done":true}"#));
    setup.result("model.unload", json!({ "name": "llama3.2:latest" }));
    assert!(host.run("r1").is_none(), "stopped, then forgotten");
    assert!(host.run_methods().contains(&"run.stop".to_owned()));
}

#[test]
fn unload_and_delete_stop_a_load_of_their_model() {
    let (host, mut setup) = slow();
    host.post_only(&api("/api/generate"), ok(r#"{"done":true}"#));
    setup.result("model.unload", json!({ "name": "llama3.2:latest" }));
    assert!(host.run("r1").is_none());
    assert_eq!(setup.result("state.read", json!({}))["loading"], json!([]));

    let (host, mut setup) = slow();
    host.post_only(&api("/api/generate"), ok(r#"{"done":true}"#));
    setup.result("model.delete", json!({ "name": "llama3.2:latest" }));
    assert!(host.run("r1").is_none(), "its load stopped first");
    assert_eq!(host.run("r2").unwrap()["script"], REMOVE);
    let state = setup.result("state.read", json!({}));
    assert_eq!(
        (state["loading"].clone(), state["removing"].clone()),
        (json!([]), json!("llama3.2:latest"))
    );
    // A model being deleted is not loaded again (`ollama run` would download it once gone).
    assert_eq!(
        setup.error("model.load", json!({ "name": "llama3.2:latest" })),
        "llama3.2:latest is being deleted."
    );
    // A stop that fails leaves the load followed and deletes nothing.
    let (host, mut setup) = slow();
    host.0.borrow_mut().stop_refusal = Some("run.stop: not now".into());
    assert_eq!(
        setup.error("model.delete", json!({ "name": "llama3.2:latest" })),
        "run.stop: not now"
    );
    assert_eq!(
        setup.result("state.read", json!({}))["loading"],
        json!(["llama3.2:latest"])
    );
    assert!(host.run("r2").is_none());
}

#[test]
fn each_request_is_given_what_remains_of_the_handlers_budget() {
    let totals = |host: &Shared| -> Vec<Duration> {
        host.0
            .borrow()
            .post_totals
            .iter()
            .map(|(_, t)| *t)
            .collect()
    };
    assert!(Duration::from_millis(BUDGET_MS) + Duration::from_secs(3) <= Duration::from_secs(15));
    // The list took 6 s: the load is given the 6 s left, not its own 8.
    let host = Shared::default();
    host.0.borrow_mut().spend.insert(TAGS_URL.into(), 6_000);
    host.post(&api("/api/generate"), ok(r#"{"done":true}"#));
    Setup::with(host.clone()).result("model.load", json!({ "name": "llama3.2:latest" }));
    assert_eq!(totals(&host), [Duration::from_secs(6)]);
    assert!(LOAD_TOTAL > Duration::from_secs(6));
    // An embedding model's second request gets what the first left.
    let host = Shared::default();
    host.0
        .borrow_mut()
        .spend
        .insert(api("/api/generate"), 5_000);
    host.post(
        &api("/api/generate"),
        Ok((400, br#"{"error":"does not support generate"}"#.to_vec())),
    );
    host.post(&api("/api/embed"), ok("{}"));
    Setup::with(host.clone()).result("model.load", json!({ "name": "nomic-embed-text:latest" }));
    assert_eq!(totals(&host), [LOAD_TOTAL, Duration::from_secs(7)]);
    // A delete: the list, the loaded models and the unload share one budget.
    let host = Shared::default();
    host.0.borrow_mut().spend.insert(TAGS_URL.into(), 4_000);
    host.0.borrow_mut().spend.insert(PS_URL.into(), 4_000);
    host.post(&api("/api/generate"), ok(r#"{"done":true}"#));
    Setup::with(host.clone()).result("model.delete", json!({ "name": "llama3.2:latest" }));
    assert_eq!(totals(&host), [Duration::from_secs(4)]);
    // With too little left, nothing more is asked and it fails at once.
    let host = Shared::default();
    host.0
        .borrow_mut()
        .spend
        .insert(TAGS_URL.into(), BUDGET_MS - 100);
    let mut setup = Setup::with(host.clone());
    assert_eq!(
        setup.error("model.unload", json!({ "name": "llama3.2:latest" })),
        "Ollama answered too slowly for this to finish within 15 seconds: try again."
    );
    assert_eq!(totals(&host), Vec::<Duration>::new());
    assert_eq!(
        setup.result("state.read", json!({}))["loading"],
        Value::Array(vec![])
    );
}
