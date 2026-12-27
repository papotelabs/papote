//! The host against real plugin processes: the repository's demo plugin end to end, its wasm
//! component in the real runner (see `demo/mod.rs` for what must be built first), and, with
//! Node on the PATH, a plugin that crashes, a refused manifest, plugins slow to start, and a
//! plugin that tells its views things and has a tool that never answers.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod demo;

use papote_core::fakes::RecordingSink;
use papote_core::history::STOPPED;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::event::PluginEvent;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view::{PluginState, PluginsSnapshot};
use papote_core::plugin::{PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_core::view::PatchOp;
use papote_plugin_host::{Catalog, Host};
use serde_json::json;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn here(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel)
}

fn host(dir: &str) -> (Host, Arc<RecordingSink>) {
    let (catalog, warnings) = Catalog::load(&[here(dir)]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sink = Arc::new(RecordingSink::default());
    let host = Host::new(catalog, sink.clone(), "0.0.0-test");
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

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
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

fn rolls_text(snap: &PluginsSnapshot) -> Option<String> {
    snap.get("demo").unwrap().status[0]
        .value
        .as_ref()
        .map(|v| v.text.clone())
}

#[tokio::test]
async fn the_demo_plugin_end_to_end() {
    let lab = demo::Demo::new();
    let (host, sink) = lab.host();
    host.set_workspace_folder(&ws(), Some(lab.work()));
    // Only the demo and what it requires: adding every plugin found would offer the tools of
    // any other plugin the grant lets start (a native power plugin needs no component hash).
    host.set_added(&ws(), demo::grants(&host, &["dice-faces", "demo"], 0));
    let snap = host.snapshot(&ws());
    let demo = snap.get("demo").unwrap();
    assert_eq!(demo.state, PluginState::Idle);
    assert!(demo.unusable_here.is_empty(), "{demo:?}");
    assert_eq!(demo.tabs[0].view, "dist/views/tab.js");
    assert_eq!(demo.status[0].id, "rolls");
    assert_eq!(demo.cards[0].kind, "dice");

    // Offering the tools starts the runner; the status item gets its first value.
    let tools = host.tools(&ws()).await;
    let names: Vec<&str> = tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["demo__roll_dice", "demo__probe_sandbox"]);
    let snap = until(&host, |s| rolls_text(s).is_some()).await;
    assert_eq!(snap.get("demo").unwrap().state, PluginState::Running);
    assert_eq!(rolls_text(&snap).as_deref(), Some("0 rolls"));

    // A tool call: text for the model and a card.
    let demo_id = PluginId::parse("demo").unwrap();
    let out = host
        .call_tool(
            &ws(),
            &demo_id,
            "roll_dice",
            &json!({ "count": 2, "sides": 6 }),
        )
        .await
        .unwrap();
    assert!(!out.is_error);
    assert!(out.content.starts_with("Rolled 2d6:"), "{}", out.content);
    let card = out.card.unwrap();
    assert_eq!(card.card.kind, "dice");
    assert_eq!(card.card.data["rolls"].as_array().unwrap().len(), 2);
    assert!(card.fallback.starts_with("Dice 2d6:"));
    // The plugin pushed the new count (`status.changed`).
    until(&host, |s| rolls_text(s).as_deref() == Some("1 roll")).await;
    let pushed = sink.ops().into_iter().any(|(t, op)| {
        t.to_string() == "workspace/dev/plugins"
            && matches!(op, PatchOp::Set { ref path, ref value }
                if path.len() == 5 && value["text"] == "1 roll")
    });
    assert!(pushed, "the value is patched on the topic");

    // A tool's own failure is an error result, not a failed plugin.
    let bad = host
        .call_tool(&ws(), &demo_id, "roll_dice", &json!({ "count": 99 }))
        .await
        .unwrap();
    assert!(bad.is_error);
    assert!(
        host.call_tool(&ws(), &demo_id, "nope", &json!({}))
            .await
            .is_err()
    );

    // The sandbox: the workspace folder is readable, not writable.
    let probe = |what: &str| json!({ "what": what });
    let read = host
        .call_tool(&ws(), &demo_id, "probe_sandbox", &probe("read-workspace"))
        .await
        .unwrap();
    assert!(
        read.content.starts_with("Allowed: read"),
        "{}",
        read.content
    );
    assert!(read.content.contains("2 entries"), "{}", read.content);
    let write = host
        .call_tool(&ws(), &demo_id, "probe_sandbox", &probe("write-workspace"))
        .await
        .unwrap();
    assert!(
        write.content.starts_with("Refused, as expected"),
        "{}",
        write.content
    );
    let mut left: Vec<_> = std::fs::read_dir(lab.work())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["a.txt", "b.txt"], "nothing written in the workspace");

    // A view's handler call, and a status refresh.
    let rolled = host
        .call_handler(&ws(), "demo", "roll", json!({ "count": 3 }))
        .await
        .unwrap();
    assert_eq!(rolled["rolls"].as_array().unwrap().len(), 3);
    let value = host.refresh_status(&ws(), "demo", "rolls").await.unwrap();
    assert_eq!(value.text, "2 rolls");
    let refused = host
        .call_handler(&ws(), "demo", "roll", json!({ "sides": 1 }))
        .await;
    assert!(
        matches!(refused, Err(PluginError::Remote { code: -32602, .. })),
        "{refused:?}"
    );
    let protocol = host
        .call_handler(&ws(), "demo", "tools/call", json!({}))
        .await;
    assert!(matches!(protocol, Err(PluginError::Invalid(_))));

    // The rolls are kept in the plugin's data folder: a restart counts them still.
    host.restart(&ws(), "demo").await.unwrap();
    let value = host.refresh_status(&ws(), "demo", "rolls").await.unwrap();
    assert_eq!(value.text, "2 rolls");

    // Views: only those the manifest declares.
    let source = host
        .view_source(&ws(), "demo", "dist/views/tab.js")
        .await
        .unwrap();
    assert!(source.contains("ui-button"));
    // A module in the plugin's folder that no slot names.
    let hidden = host
        .view_source(&ws(), "demo", "scripts/build-backend.mjs")
        .await;
    assert!(
        matches!(hidden, Err(PluginError::NotFound { .. })),
        "{hidden:?}"
    );
    let component = host
        .view_source(&ws(), "demo", "dist/backend/demo.wasm")
        .await;
    assert!(component.is_err(), "{component:?}");
    assert!(host.view_source(&ws(), "demo", "../x.js").await.is_err());
}

#[tokio::test]
async fn a_crash_marks_the_plugin_failed_and_the_rest_runs_on() {
    let (host, _sink) = host("tests/fixtures");
    let snap = host.snapshot(&ws());
    let broken = snap.get("folder:broken").unwrap();
    assert_eq!(broken.state, PluginState::Failed);
    assert!(
        broken.error.as_deref().unwrap().contains("api 2"),
        "{broken:?}"
    );

    let tools = host.tools(&ws()).await;
    assert_eq!(tools[0].name, "crashy__crash");
    let crashy = PluginId::parse("crashy").unwrap();
    let err = host
        .call_tool(&ws(), &crashy, "crash", &json!({}))
        .await
        .unwrap_err();
    assert!(matches!(err, PluginError::Unavailable(_)), "{err:?}");
    let snap = until(&host, |s| {
        s.get("crashy").unwrap().state == PluginState::Failed
    })
    .await;
    let why = snap.get("crashy").unwrap().error.clone().unwrap();
    assert!(why.contains("about to crash"), "{why}");

    // Failed stays failed (no tools offered) until a restart.
    assert!(host.tools(&ws()).await.is_empty());
    assert!(matches!(
        host.call_tool(&ws(), &crashy, "crash", &json!({})).await,
        Err(PluginError::Unavailable(_))
    ));
    host.restart(&ws(), "crashy").await.unwrap();
    assert_eq!(
        host.snapshot(&ws()).get("crashy").unwrap().state,
        PluginState::Running
    );
    assert!(matches!(
        host.restart(&ws(), "folder:broken").await,
        Err(PluginError::Unavailable(_))
    ));
    // Wiki row 112: a refused manifest is never reached by its bare folder name.
    assert!(matches!(
        host.restart(&ws(), "broken").await,
        Err(PluginError::NotFound { .. })
    ));
}

fn names(tools: &[papote_core::provider::ToolSpec]) -> Vec<String> {
    let mut names: Vec<String> = tools.iter().map(|t| t.name.clone()).collect();
    names.sort();
    names
}

#[tokio::test]
async fn a_plugin_still_starting_is_left_out_of_the_step() {
    let (host, _sink) = host("tests/fixtures/slow");
    // Something else starts both (a restart); the step does not wait for them.
    let starts: Vec<_> = ["slow-a", "slow-b"]
        .into_iter()
        .map(|p| {
            let host = host.clone();
            tokio::spawn(async move { host.restart(&ws(), p).await })
        })
        .collect();
    until(&host, |s| {
        s.views().all(|p| p.state == PluginState::Starting)
    })
    .await;
    let started = Instant::now();
    assert!(host.tools(&ws()).await.is_empty());
    assert!(started.elapsed() < Duration::from_millis(500));
    for start in starts {
        start.await.unwrap().unwrap();
    }
    // Once their lists are known, the next step offers them.
    assert_eq!(
        names(&host.tools(&ws()).await),
        ["slow-a__nap", "slow-b__nap"]
    );
}

#[tokio::test]
async fn the_starts_under_way_can_be_waited_for_before_a_list_is_read() {
    let (host, _sink) = host("tests/fixtures/slow");
    assert_eq!(host.tools(&ws()).await.len(), 2, "both run");
    // Read again from its folder while it runs: its new slot has no list, and starts in a task.
    let id = host.reread("slow-a").await.unwrap();
    host.reloaded(&id);
    until(&host, |s| {
        s.get("slow-a").unwrap().state == PluginState::Starting
    })
    .await;
    assert_eq!(names(&host.tools(&ws()).await), ["slow-b__nap"]);
    assert_eq!(host.unsettled(&ws()), only("slow-a"));
    // What the engine does after a call that may have changed an outside agent's tools.
    let none = BTreeSet::new();
    host.settle_starts(&ws(), &none).await;
    assert_eq!(
        names(&host.tools(&ws()).await),
        ["slow-a__nap", "slow-b__nap"]
    );
    // Nothing under way: it returns at once.
    assert!(host.unsettled(&ws()).is_empty());
    host.settle_starts(&ws(), &none).await;
}

fn only(plugin: &str) -> BTreeSet<String> {
    BTreeSet::from([plugin.to_owned()])
}

#[tokio::test]
async fn a_plugin_just_added_is_started_and_waited_for_unless_it_is_left_out() {
    let (host, _sink) = host("tests/fixtures/slow");
    // Neither has started: both starts are due at the next list.
    assert_eq!(host.unsettled(&ws()).len(), 2);
    // `slow-b` was starting before the call: the wait is for `slow-a` alone.
    host.settle_starts(&ws(), &only("slow-b")).await;
    let snap = host.snapshot(&ws());
    assert_eq!(snap.get("slow-a").unwrap().state, PluginState::Running);
    assert_eq!(snap.get("slow-b").unwrap().state, PluginState::Idle);
    assert_eq!(host.unsettled(&ws()), only("slow-b"));
}

/// Waits until the sink holds an event named `name` (at most 10 s).
async fn event(sink: &RecordingSink, name: &str) -> PluginEvent {
    let start = Instant::now();
    loop {
        if let Some(e) = sink.events().into_iter().find(|e| e.name == name) {
            return e;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{:?}",
            sink.events()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn a_dropped_tool_call_is_cancelled_at_the_plugin() {
    let (host, sink) = host("tests/fixtures/events");
    let teller = PluginId::parse("teller").unwrap();
    assert_eq!(names(&host.tools(&ws()).await), ["teller__wait"]);

    // The engine drops the call when the person stops the turn.
    let (dev, input) = (ws(), json!({}));
    let call = host.call_tool(&dev, &teller, "wait", &input);
    let dropped = tokio::time::timeout(Duration::from_millis(300), call).await;
    assert!(dropped.is_err(), "the tool never answers");

    // The plugin got `notifications/cancelled` (it says so with an event); it still runs.
    let told = event(&sink, "cancelled").await;
    assert_eq!(told.data["reason"], STOPPED);
    assert!(told.data["requestId"].is_u64(), "{told:?}");
    assert_eq!(
        host.snapshot(&ws()).get("teller").unwrap().state,
        PluginState::Running
    );
}

#[tokio::test]
async fn view_events_are_relayed_and_bad_ones_dropped() {
    let (host, sink) = host("tests/fixtures/events");
    let tell = json!({ "name": "rolled", "data": { "total": 8 } });
    host.call_handler(&ws(), "teller", "tell", tell)
        .await
        .unwrap();
    let rolled = event(&sink, "rolled").await;
    assert_eq!(rolled.workspace, ws());
    assert_eq!(rolled.plugin.as_str(), "teller");
    assert_eq!(rolled.data, json!({ "total": 8 }));

    // Over 64 KiB, or a name that is not an identifier: dropped and logged.
    host.call_handler(&ws(), "teller", "tell_big", json!({}))
        .await
        .unwrap();
    let after = json!({ "name": "after" });
    host.call_handler(&ws(), "teller", "tell", after)
        .await
        .unwrap();
    event(&sink, "after").await;
    let names: Vec<String> = sink.events().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["rolled", "after"]);
}

#[tokio::test]
async fn links_changed_is_relayed_for_the_owners_own_schemes_only() {
    let (host, sink) = host("tests/fixtures/events");
    let foreign = json!({ "schemes": ["file"] });
    host.call_handler(&ws(), "teller", "change_links", foreign)
        .await
        .unwrap();
    let own = json!({ "schemes": ["tell", "file"], "links": ["tell:a", "file:b"] });
    host.call_handler(&ws(), "teller", "change_links", own)
        .await
        .unwrap();
    for _ in 0..100 {
        if !sink.links_changed().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let changed = sink.links_changed();
    assert_eq!(changed.len(), 1, "the foreign one is dropped: {changed:?}");
    assert_eq!(changed[0].plugin.as_str(), "teller");
    assert_eq!(
        changed[0].schemes.as_deref(),
        Some(&["tell".to_owned()][..])
    );
    assert_eq!(
        changed[0].links.as_deref(),
        Some(&["tell:a".to_owned()][..])
    );
}

/// A restart kills the running process; the old process's events see its exit only after the
/// reset raised the generation. That exit must neither mark the new process failed nor
/// withdraw its credential.
#[tokio::test]
async fn the_old_process_exiting_after_a_restart_leaves_the_new_one_running() {
    let (host, _sink) = host("tests/fixtures");
    assert_eq!(host.tools(&ws()).await[0].name, "crashy__crash");
    assert_eq!(
        host.snapshot(&ws()).get("crashy").unwrap().state,
        PluginState::Running
    );
    for _ in 0..3 {
        host.restart(&ws(), "crashy").await.unwrap();
        // Time for the killed process's exit to reach its events.
        tokio::time::sleep(Duration::from_millis(300)).await;
        let snap = host.snapshot(&ws());
        let crashy = snap.get("crashy").unwrap();
        assert_eq!(crashy.state, PluginState::Running, "{:?}", crashy.error);
        assert_eq!(crashy.error, None);
    }
    assert_eq!(host.tools(&ws()).await[0].name, "crashy__crash");
}
