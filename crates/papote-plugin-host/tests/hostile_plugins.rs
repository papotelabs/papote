//! The host against plugin processes that break the protocol (Node must be on the PATH): a
//! tool list with repeats and bad names that pages forever, answers with no result, stray ids,
//! two answers to one request, a line that is not JSON or is over the cap, floods of stderr
//! (lines without an end included) and notifications, requests from the plugin to the core, and plugins that never start or quit
//! before starting (wiki: Plugin runtime, As built in the MVP: the plugin host). The rest must
//! run on, and the host must never hang past its timeouts.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view::{PluginState, PluginsSnapshot};
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Timeouts};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn host(dir: &str, timeouts: Timeouts) -> (Host, Arc<RecordingSink>) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/hostile")
        .join(dir);
    let (catalog, warnings) = Catalog::load(&[path]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sink = Arc::new(RecordingSink::default());
    let host = Host::with_timeouts(catalog, sink.clone(), "0.0.0-test", timeouts);
    add_all(&host, &ws());
    (host, sink)
}

/// Adds every plugin found to `ws`, as the person would from the shell.
fn add_all(host: &Host, ws: &WorkspaceSlug) {
    let grants = host
        .found()
        .valid
        .iter()
        .map(|m| PluginGrant::of(m, Timestamp(0)))
        .collect();
    host.set_added(ws, grants);
}

fn quick() -> Timeouts {
    Timeouts {
        start: Duration::from_secs(10),
        tool: Duration::from_secs(10),
        handler: Duration::from_secs(2),
        ..Timeouts::default()
    }
}

fn rogue() -> (Host, Arc<RecordingSink>) {
    host("rogue", quick())
}

/// For calls whose answer is itself the proof (a reply after megabytes of stderr, a crash seen
/// through the exit): how fast a loaded runner drains a pipe is not what they prove, so their
/// handler timeout is only a net for a host that would never answer.
fn patient_rogue() -> (Host, Arc<RecordingSink>) {
    let patient = Timeouts {
        handler: Duration::from_secs(60),
        ..quick()
    };
    host("rogue", patient)
}

/// Polls the snapshot until `ok` holds (at most 10 s).
async fn until(host: &Host, ok: impl Fn(&PluginsSnapshot) -> bool) -> PluginsSnapshot {
    let start = Instant::now();
    loop {
        let snap = host.snapshot(&ws());
        if ok(&snap) {
            return snap;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{snap:#?}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

fn state(host: &Host, plugin: &str) -> PluginState {
    host.snapshot(&ws()).get(plugin).unwrap().state
}

async fn call(host: &Host, handler: &str, args: Value) -> Result<Value, PluginError> {
    // Past every handler timeout these tests set (60 s at most).
    let limit = Duration::from_secs(90);
    tokio::time::timeout(limit, host.call_handler(&ws(), "rogue", handler, args))
        .await
        .expect("the host hung past its own timeouts")
}

#[tokio::test]
async fn a_tool_list_with_repeats_and_bad_names_offers_each_good_name_once() {
    let (host, _) = rogue();
    let started = Instant::now();
    let tools = host.tools(&ws()).await;
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "the endless pages were not cut"
    );
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["rogue__dup", "rogue__ok"]);
    assert_eq!(tools[0].description, "first");
    assert_eq!(tools[1].input_schema, json!({ "type": "object" }));

    let id = PluginId::parse("rogue").unwrap();
    let ok = host.call_tool(&ws(), &id, "ok", &json!({})).await.unwrap();
    assert_eq!(ok.content, "fine");
    assert!(
        ok.card.is_none(),
        "a card over 256 KiB is dropped, the result kept"
    );
    let odd = host.call_tool(&ws(), &id, "dup", &json!({})).await.unwrap();
    assert_eq!((odd.content.as_str(), odd.is_error), ("", false));
    // Names the host left out cannot be called, though the plugin would answer.
    for name in ["Bad Name", &"x".repeat(39), "../ok"] {
        let refused = host.call_tool(&ws(), &id, name, &json!({})).await;
        assert!(
            matches!(refused, Err(PluginError::NotFound { .. })),
            "{name}: {refused:?}"
        );
    }
}

#[tokio::test]
async fn off_protocol_answers_are_errors_and_the_plugin_runs_on() {
    let (host, _) = rogue();
    let none = call(&host, "no_result", json!({})).await;
    assert!(matches!(none, Err(PluginError::Protocol(_))), "{none:?}");
    // The first of two answers counts; the second is dropped.
    assert_eq!(
        call(&host, "twice", json!({})).await.unwrap(),
        json!({ "n": 1 })
    );
    // Answers to ids never asked (a number, a string, none) are ignored; the call times out.
    let started = Instant::now();
    let stray = call(&host, "wrong_id", json!({})).await;
    assert!(matches!(stray, Err(PluginError::Timeout(_))), "{stray:?}");
    assert!(started.elapsed() >= Duration::from_secs(2));
    assert_eq!(state(&host, "rogue"), PluginState::Running);
    assert_eq!(
        call(&host, "echo", json!({ "a": 1 })).await.unwrap(),
        json!({ "a": 1 })
    );
    // A handler the plugin lacks is its own error, not a failed plugin.
    let missing = call(&host, "nothing_here", json!({})).await;
    assert!(
        matches!(missing, Err(PluginError::Remote { code: -32601, .. })),
        "{missing:?}"
    );
    // Arguments must be an object.
    for args in [json!([1]), json!("x"), json!(3)] {
        let bad = call(&host, "echo", args.clone()).await;
        assert!(matches!(bad, Err(PluginError::Invalid(_))), "{args}");
    }
}

#[tokio::test]
async fn a_line_that_is_not_json_fails_the_plugin_until_a_restart() {
    let (host, _) = rogue();
    let garbled = call(&host, "garble", json!({})).await;
    assert!(
        matches!(garbled, Err(PluginError::Unavailable(_))),
        "{garbled:?}"
    );
    let snap = until(&host, |s| {
        s.get("rogue").unwrap().state == PluginState::Failed
    })
    .await;
    let why = snap.get("rogue").unwrap().error.clone().unwrap();
    assert!(why.contains("not JSON"), "{why}");
    assert!(matches!(
        call(&host, "echo", json!({})).await,
        Err(PluginError::Unavailable(_))
    ));
    host.restart(&ws(), "rogue").await.unwrap();
    assert_eq!(
        call(&host, "echo", json!({ "b": 2 })).await.unwrap(),
        json!({ "b": 2 })
    );
}

#[tokio::test]
async fn a_line_over_the_cap_fails_the_plugin() {
    let (host, _) = rogue();
    let huge = call(&host, "huge_line", json!({})).await;
    assert!(matches!(huge, Err(PluginError::Unavailable(_))), "{huge:?}");
    let snap = until(&host, |s| {
        s.get("rogue").unwrap().state == PluginState::Failed
    })
    .await;
    let why = snap.get("rogue").unwrap().error.clone().unwrap();
    assert!(why.contains("bytes"), "{why}");
    assert!(
        why.len() < 4096,
        "the failure does not carry the line: {} bytes",
        why.len()
    );
}

#[tokio::test]
async fn a_stderr_flood_does_not_block_and_a_loud_crash_stays_capped() {
    let (host, _) = patient_rogue();
    // ~3.6 MB of stderr, answered only once all of it is in the pipe: the answer comes only
    // if the host drains stderr while it waits for it.
    let flooded = call(&host, "stderr_flood", json!({})).await.unwrap();
    assert_eq!(flooded, json!({ "flooded": true }));
    // The crash ends the call through the exit (Unavailable), however long 1 MiB takes to read.
    let crash = call(&host, "crash_loud", json!({})).await;
    assert!(
        matches!(crash, Err(PluginError::Unavailable(_))),
        "{crash:?}"
    );
    let snap = until(&host, |s| {
        s.get("rogue").unwrap().state == PluginState::Failed
    })
    .await;
    let why = snap.get("rogue").unwrap().error.clone().unwrap();
    assert!(why.contains("last words"), "{why:.300}");
    assert!(
        why.len() <= 64 * 1024 + 512,
        "stderr kept capped: {} bytes",
        why.len()
    );
}

/// Stderr with no newline is read through a cap, cut, and the line after it still kept.
#[tokio::test]
async fn an_endless_stderr_line_is_cut_and_reading_goes_on() {
    // 16 MiB of stderr before the exit: the exit, not a speed, ends the call.
    let (host, _) = patient_rogue();
    let crash = call(&host, "crash_endless", json!({})).await;
    assert!(
        matches!(crash, Err(PluginError::Unavailable(_))),
        "{crash:?}"
    );
    let snap = until(&host, |s| {
        s.get("rogue").unwrap().state == PluginState::Failed
    })
    .await;
    let why = snap.get("rogue").unwrap().error.clone().unwrap();
    assert!(why.contains("last words"), "{why:.300}");
    assert!(
        why.contains("[cut: longer than the line limit]"),
        "{why:.300}"
    );
    assert!(why.len() <= 64 * 1024 + 512, "{} bytes", why.len());
}

#[tokio::test]
async fn floods_of_notifications_are_held_to_the_rate_without_stalling() {
    let (host, sink) = rogue();
    let start = Instant::now();
    let sent = call(&host, "notify_flood", json!({})).await.unwrap();
    assert_eq!(sent, json!({ "sent": 5000 }));
    let ticks = || {
        sink.events()
            .into_iter()
            .filter(|e| e.name == "tick")
            .count()
    };
    // The burst goes through at once.
    while ticks() < 120 {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{} ticks relayed",
            ticks()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    // The rest of 5000 is dropped: at most the burst and 60 a second since the start.
    let relayed = ticks();
    let allowed = 120 + (start.elapsed().as_secs_f64() * 60.0) as usize + 1;
    assert!(
        relayed <= allowed,
        "{relayed} ticks relayed, {allowed} allowed"
    );
    assert_eq!(state(&host, "rogue"), PluginState::Running);
    assert_eq!(call(&host, "echo", json!({})).await.unwrap(), json!({}));
}

#[tokio::test]
async fn requests_from_a_plugin_to_the_core_are_refused() {
    let (host, _) = rogue();
    for (method, params) in [
        (
            "tools/call",
            json!({ "name": "papote__ask", "arguments": {} }),
        ),
        (
            "plugin.call",
            json!({ "plugin": "demo", "handler": "roll" }),
        ),
        ("conversation.send", json!({ "text": "hi" })),
        ("secrets/get", json!({ "id": "token" })),
        // A wasm plugin's runner only: never a native plugin.
        ("claude.status", json!({})),
        ("provider.status", json!({ "provider": "rogue" })),
        // The person's press, sent by the shell: never a plugin's request.
        (
            "automation.approve",
            json!({ "workspace": "dev", "plugin": "rogue", "key": "p1", "hash": "h" }),
        ),
        ("automation.runNow", json!({ "key": "p1", "hash": "h" })),
        ("automation.sync", json!({ "automations": [] })),
    ] {
        let reply = call(
            &host,
            "ask_core",
            json!({ "method": method, "params": params }),
        )
        .await
        .unwrap();
        assert_eq!(reply["error"]["code"], -32601, "{method}: {reply}");
        assert!(reply.get("result").is_none(), "{method}: {reply}");
    }
    assert_eq!(state(&host, "rogue"), PluginState::Running);
}

#[tokio::test]
async fn concurrent_calls_each_get_their_own_answer() {
    let (host, _) = rogue();
    let calls: Vec<_> = (0..64)
        .map(|n| {
            let host = host.clone();
            tokio::spawn(async move { (n, call(&host, "echo", json!({ "n": n })).await) })
        })
        .collect();
    for c in calls {
        let (n, answer) = c.await.unwrap();
        assert_eq!(answer.unwrap(), json!({ "n": n }));
    }
}

#[tokio::test]
async fn a_restart_ends_the_calls_in_flight_at_once() {
    let long = Timeouts {
        handler: Duration::from_secs(60),
        ..quick()
    };
    let (host, sink) = host("rogue", long);
    call(&host, "echo", json!({})).await.unwrap();
    let pending = {
        let host = host.clone();
        tokio::spawn(async move { call(&host, "wrong_id", json!({})).await })
    };
    // The call is in flight once the plugin says it holds it; restart under it.
    let start = Instant::now();
    while !sink.events().iter().any(|e| e.name == "stalled") {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "the plugin never got the call"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let started = Instant::now();
    host.restart(&ws(), "rogue").await.unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(10), pending)
        .await
        .expect("the call in flight outlived the restart")
        .unwrap();
    assert!(
        matches!(ended, Err(PluginError::Unavailable(_))),
        "{ended:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(
        call(&host, "echo", json!({ "c": 3 })).await.unwrap(),
        json!({ "c": 3 })
    );
}

#[tokio::test]
async fn a_plugin_that_never_answers_initialize_fails_within_the_start_timeout() {
    let short = Timeouts {
        start: Duration::from_secs(1),
        ..quick()
    };
    let (host, _) = host("mute", short);
    let started = Instant::now();
    assert!(host.tools(&ws()).await.is_empty());
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    let snap = until(&host, |s| {
        s.get("mute").unwrap().state == PluginState::Failed
    })
    .await;
    let why = snap.get("mute").unwrap().error.clone().unwrap();
    assert!(
        why.contains("could not start") && why.contains("initialize"),
        "{why}"
    );
    let again = host.call_handler(&ws(), "mute", "status", json!({})).await;
    assert!(
        matches!(again, Err(PluginError::Unavailable(_))),
        "failed stays failed"
    );
}

#[tokio::test]
async fn a_plugin_that_quits_before_initialize_reports_its_stderr() {
    let (host, _) = host("quitter", quick());
    assert!(host.tools(&ws()).await.is_empty());
    let snap = until(&host, |s| {
        s.get("quitter").unwrap().state == PluginState::Failed
    })
    .await;
    let why = snap.get("quitter").unwrap().error.clone().unwrap();
    assert!(why.contains("missing configuration"), "{why}");
    // A restart tries again and fails the same way, without hanging.
    let restarted = tokio::time::timeout(Duration::from_secs(15), host.restart(&ws(), "quitter"))
        .await
        .expect("the restart hung");
    assert!(
        matches!(restarted, Err(PluginError::Unavailable(_))),
        "{restarted:?}"
    );
}
