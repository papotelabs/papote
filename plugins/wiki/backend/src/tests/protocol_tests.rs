//! The protocol, as reviewed on 2026-12-07: a Folder outside `.papote` is refused with a clear
//! message (the sandbox refuses such a path inside the component, so no permission card would
//! come), and `wiki:` links resolve while another writer holds the lock.

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::{FakeClock, TempDir};
use crate::lock;
use crate::plugin::Wiki;

fn server_in(dir: &TempDir, settings: Value) -> Server<Wiki> {
    std::fs::create_dir_all(dir.path().join(".papote")).unwrap();
    let wiki = Wiki::new(dir.path(), Box::new(FakeClock::default()), Box::new(papote_plugin_sdk::ids::new_uuid));
    let mut server = Server::new(wiki);
    server.handle(&json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": {}, "settings": settings } }).to_string());
    server
}

fn request(server: &mut Server<Wiki>, method: &str, params: Value) -> Value {
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
    serde_json::from_str(&server.handle(&message).expect("an answer")).unwrap()
}

#[test]
fn a_folder_outside_papote_is_refused_by_every_call_saying_why() {
    let dir = TempDir::new();
    let mut server = server_in(&dir, json!({ "folder": "docs/wiki" }));

    let listing = request(&mut server, "list", json!({}));
    let create = request(&mut server, "create", json!({ "name": "x", "description": "" }));
    let tool = request(&mut server, "tools/call", json!({ "name": "list", "arguments": {} }))["result"].clone();
    let links = request(&mut server, "resolveLink", json!({ "workspace": "dev", "links": ["wiki:x"] }))["result"].clone();

    for error in [&listing["error"], &create["error"]] {
        assert_eq!(error["data"]["reason"], "unavailable", "{error}");
        let message = error["message"].as_str().unwrap();
        assert!(
            message.contains("\"docs/wiki\" is outside .papote") && message.contains(".papote/wiki"),
            "{message}"
        );
    }
    assert_eq!(tool["isError"], true);
    assert!(tool["content"][0]["text"].as_str().unwrap().contains("outside .papote"), "{tool}");
    assert_eq!(links, json!({ "results": [{ "error": "unavailable" }] }));
    assert!(!dir.path().join("docs").exists(), "nothing written outside the grant");
}

#[test]
fn a_folder_inside_papote_is_used() {
    let dir = TempDir::new();
    let mut server = server_in(&dir, json!({ "folder": ".papote/docs" }));

    let listing = request(&mut server, "list", json!({}));

    assert_eq!(listing["result"]["folder"], ".papote/docs");
}

#[test]
fn links_resolve_while_another_writer_holds_the_lock_and_an_entry_waits_for_its_id() {
    let dir = TempDir::new();
    let mut server = server_in(&dir, json!({}));
    let state = dir.path().join(".papote");
    std::fs::write(
        state.join("wiki.json"),
        json!({ "docs": [{ "id": "a1", "name": "Runner", "page": "wiki/runner.md" }, { "name": "Added by hand" }] }).to_string(),
    )
    .unwrap();
    let _held = lock::take(&state.join("wiki.lock"), &mut FakeClock::default(), "agent").expect("free");

    let answer = request(
        &mut server,
        "resolveLink",
        json!({ "workspace": "dev", "links": ["wiki:Runner", "wiki:Added by hand"] }),
    );

    assert_eq!(answer["error"], Value::Null, "not busy: {answer}");
    let results = &answer["result"]["results"];
    assert_eq!(results[0]["route"], "/w/dev/wiki/a1");
    assert_eq!(results[1]["route"], "/w/dev/wiki/Added%20by%20hand", "an id not kept yet is not given out");
}
