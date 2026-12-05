//! `slot.call` against real plugin processes (Node on the PATH): the owner's backend asks the
//! core, the core calls the contributors' backends and answers, a contributor too slow is a
//! timeout of its own while the others stand, and a slot the caller does not own is refused.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Timeouts};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// `owner`, `marker` and `slowpoke`, added in that order, with a 3 s handler timeout: a whole
/// slot call then has 2 s.
fn host() -> Host {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slots");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let timeouts = Timeouts {
        handler: Duration::from_secs(3),
        ..Timeouts::default()
    };
    let host = Host::with_timeouts(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        timeouts,
    );
    let found = host.found();
    let grants = ["owner", "marker", "slowpoke"]
        .iter()
        .map(|id| PluginGrant::of(found.get(id).unwrap(), Timestamp(0)))
        .collect();
    host.set_added(&ws(), grants);
    host
}

/// Has the owner's backend send `slot.call` with `params`; what the core answered it.
async fn ask(host: &Host, params: Value) -> Value {
    host.call_handler(&ws(), "owner", "collect", params)
        .await
        .unwrap()
}

#[tokio::test]
async fn the_owner_gets_its_contributors_answers_and_a_late_one_times_out() {
    let host = host();
    let started = Instant::now();
    let got = ask(
        &host,
        json!({ "slot": "owner.marks", "args": { "path": "src/a.rs" } }),
    )
    .await;
    assert!(got["error"].is_null(), "{got}");
    let answer = &got["result"];
    let results = answer["results"].as_array().unwrap();
    assert_eq!(results.len(), 1, "{answer}");
    assert_eq!(results[0]["plugin"], "marker");
    assert_eq!(results[0]["contribution"], "marks");
    assert_eq!(results[0]["priority"], 5);
    assert_eq!(results[0]["result"]["items"][0]["title"], "src/a.rs");
    assert_eq!(
        results[0]["result"]["got"],
        json!({ "workspace": "dev", "slot": "owner.marks", "args": { "path": "src/a.rs" } })
    );
    let errors = answer["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{answer}");
    assert_eq!(errors[0]["plugin"], "slowpoke");
    assert_eq!(errors[0]["code"], -32005);
    // Within the slot call's 2 s, and the owner still answered inside its own 3 s.
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[tokio::test]
async fn a_slot_the_caller_does_not_own_or_a_bad_context_is_refused() {
    let host = host();
    let other = ask(&host, json!({ "slot": "marker.marks", "args": {} })).await;
    assert_eq!(other["error"]["code"], -32001, "{other}");
    assert!(
        other["error"]["message"]
            .as_str()
            .unwrap()
            .contains("only the plugin that offers a slot calls it")
    );
    let lacks = ask(
        &host,
        json!({ "slot": "owner.marks", "args": { "path": 3 } }),
    )
    .await;
    assert_eq!(lacks["error"]["code"], -32602, "{lacks}");
}
