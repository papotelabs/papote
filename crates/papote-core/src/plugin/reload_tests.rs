// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::plugin::host::HostCapability;
use serde_json::json;

fn perms(v: serde_json::Value) -> Permissions {
    serde_json::from_value(v).unwrap()
}

#[test]
fn the_same_permissions_ask_for_nothing() {
    let p = perms(json!({ "files": { "write": ["${workspace}/.papote"] },
        "programs": { "always": ["git>=2.40"] }, "network": ["https://example.com"] }));
    assert!(is_empty(&ungranted(&p, &p)));
}

#[test]
fn only_what_is_new_is_listed() {
    let granted = perms(json!({ "files": { "read": ["${workspace}"] },
        "network": ["https://a.example"], "host": ["capture.window"],
        "secrets": [{ "id": "token", "label": "Token", "description": "d" }] }));
    let asked = perms(
        json!({ "files": { "read": ["${workspace}"], "write": ["${data}"] },
        "network": ["https://a.example", "https://b.example"],
        "host": ["capture.window", "globalKey"],
        "secrets": [{ "id": "token", "label": "Renamed", "description": "d" },
                    { "id": "key", "label": "Key", "description": "d" }] }),
    );
    let new = ungranted(&asked, &granted);
    assert_eq!(new.files.read, Vec::<String>::new());
    assert_eq!(new.files.write, vec!["${data}"]);
    assert_eq!(new.network, vec!["https://b.example"]);
    assert_eq!(new.host, vec![HostCapability::GlobalKey]);
    assert_eq!(new.secrets.len(), 1);
    assert_eq!(new.secrets[0].id, "key");
}

#[test]
fn a_program_is_new_by_its_name_not_its_version() {
    let granted = perms(json!({ "programs": { "always": ["git>=2.40"], "detect": ["cargo"] } }));
    let asked = perms(json!({ "programs": {
        "always": ["git>=2.50", "cargo", "node"], "detect": ["cargo", "rg"] } }));
    let new = ungranted(&asked, &granted);
    // `cargo` was granted under `detect` only: asked under `always`, it is new there.
    assert_eq!(new.programs.always, vec!["cargo", "node"]);
    assert_eq!(new.programs.detect, vec!["rg"]);
}

#[test]
fn a_manifest_asking_for_less_asks_for_nothing() {
    let granted = perms(json!({ "network": ["https://a.example", "https://b.example"] }));
    let asked = perms(json!({ "network": ["https://a.example"] }));
    assert!(is_empty(&ungranted(&asked, &granted)));
}

#[test]
fn granting_more_covers_what_was_asked_and_keeps_the_rest() {
    let mut granted = perms(json!({ "network": ["https://a.example"],
        "programs": { "detect": ["cargo"] } }));
    let asked = perms(json!({ "network": ["https://b.example"],
        "programs": { "always": ["cargo"] }, "files": { "cache": ["${cache}"] } }));
    let new = ungranted(&asked, &granted);
    grant_more(&mut granted, &new);
    assert!(is_empty(&ungranted(&asked, &granted)));
    assert_eq!(
        granted.network,
        vec!["https://a.example", "https://b.example"]
    );
    assert_eq!(granted.programs.always, vec!["cargo"]);
    assert!(granted.programs.detect.is_empty());
    granted.validate().unwrap();
}

#[test]
fn a_tool_home_is_new_even_for_a_program_already_granted() {
    let mut granted = perms(json!({ "programs": { "always": ["cargo"],
        "homes": { "cargo": ["CARGO_HOME"] } } }));
    let asked = perms(json!({ "programs": { "always": ["cargo"],
        "homes": { "cargo": ["CARGO_HOME", "RUSTUP_HOME"] } } }));
    let new = ungranted(&asked, &granted);
    assert!(new.programs.always.is_empty());
    assert_eq!(new.programs.homes_of("cargo"), [ToolHome::RustupHome]);
    assert!(!is_empty(&new), "a new tool home is asked for");
    grant_more(&mut granted, &new);
    assert_eq!(
        granted.programs.homes_of("cargo"),
        [ToolHome::CargoHome, ToolHome::RustupHome]
    );
    assert!(is_empty(&ungranted(&asked, &granted)));
    granted.validate().unwrap();
    // Asking for fewer homes asks for nothing.
    let fewer = perms(json!({ "programs": { "always": ["cargo"] } }));
    assert!(is_empty(&ungranted(&fewer, &granted)));
}

#[test]
fn granting_twice_or_with_repeats_adds_each_entry_once() {
    let mut granted = perms(json!({ "programs": { "detect": ["cargo>=1.70"] } }));
    let more = perms(json!({
        "network": ["https://a.example", "https://a.example"],
        "host": ["globalKey", "globalKey"],
        "programs": { "always": ["cargo>=1.80", "cargo>=1.80"],
                      "homes": { "cargo": ["CARGO_HOME", "CARGO_HOME"] } },
        "secrets": [{ "id": "token", "label": "A", "description": "d" },
                    { "id": "token", "label": "B", "description": "d" }] }));
    grant_more(&mut granted, &more);
    let once = granted.clone();
    grant_more(&mut granted, &more);
    assert_eq!(granted, once, "granting again changes nothing");
    assert_eq!(granted.network, ["https://a.example"]);
    assert_eq!(granted.host, [HostCapability::GlobalKey]);
    assert_eq!(granted.secrets.len(), 1);
    assert_eq!(granted.secrets[0].label, "A", "the first declaration wins");
    // `cargo` moved from detect to always, whatever the versions say.
    assert_eq!(granted.programs.always, ["cargo>=1.80"]);
    assert!(granted.programs.detect.is_empty());
    assert_eq!(granted.programs.homes_of("cargo"), [ToolHome::CargoHome]);
}

#[test]
fn an_unreadable_program_entry_is_its_own_name() {
    // A grant saved by an older Papote may hold an entry that no longer reads: compared whole.
    let granted = perms(json!({ "programs": { "always": ["no de"] } }));
    let asked = perms(json!({ "programs": { "always": ["no de", "node"] } }));
    assert_eq!(ungranted(&asked, &granted).programs.always, ["node"]);
}
