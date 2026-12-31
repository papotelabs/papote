//! [`asked_beyond`]: what is new is what no grant covers, nothing blocked, nothing dismissed.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::plugin::manifest::{Manifest, parse};
use crate::plugin::permissions::ToolHome;
use crate::plugin::reload;
use crate::time::Timestamp;
use serde_json::{Value, json};

fn manifest(permissions: Value) -> Manifest {
    let m = json!({ "id": "tools", "name": "Tools", "version": "1.0.0", "api": 1,
        "permissions": permissions });
    parse(&m.to_string()).unwrap()
}

/// The grant of a manifest asking for `permissions`, as **Add** records it.
fn granted(permissions: Value) -> PluginGrant {
    PluginGrant::of(&manifest(permissions), Timestamp(0))
}

fn asked(permissions: Value) -> Permissions {
    manifest(permissions).permissions
}

fn item(text: &str) -> Item {
    Item::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
}

#[test]
fn an_older_grant_lacks_what_the_newer_manifest_asks_for() {
    let grant = granted(json!({ "host": ["browser"] }));
    let new = asked_beyond(
        &grant,
        &asked(json!({ "host": ["browser", "browser.person"] })),
    );
    let expected = Permissions {
        host: vec![crate::plugin::host::HostCapability::BrowserPerson],
        ..Permissions::default()
    };
    assert_eq!(new, expected);
}

#[test]
fn a_folder_granted_covers_what_lies_inside_it() {
    let grant = granted(json!({ "files": { "write": ["${workspace}/.papote"] } }));
    let inside = asked(json!({ "files": { "write": ["${workspace}/.papote/mockups"] } }));
    assert!(reload::is_empty(&asked_beyond(&grant, &inside)));
    // Another kind is not covered by it, nor is a folder beside it.
    let other = asked(json!({ "files": {
        "read": ["${workspace}/.papote"], "write": ["${workspace}/src"] } }));
    assert_eq!(asked_beyond(&grant, &other), other);
}

#[test]
fn a_glob_granted_covers_its_values_and_a_program_stays_compared_by_name() {
    let mut grant = granted(json!({ "programs": { "detect": ["git"] } }));
    assert!(grant.grant_item(item("network:https://*.example.com")));
    let wanted = asked(json!({
        "network": ["https://api.example.com", "https://other.org"],
        "programs": { "always": ["git>=2.40"] },
    }));
    let new = asked_beyond(&grant, &wanted);
    assert_eq!(new.network, ["https://other.org"]);
    assert_eq!(
        new.programs.always,
        ["git>=2.40"],
        "granted under detect, asked under always: still new"
    );
    assert!(grant.grant_item(item("program:g*")));
    assert!(asked_beyond(&grant, &wanted).programs.always.is_empty());
}

#[test]
fn a_new_tool_folder_of_a_granted_program_stays_new_when_something_else_is_left_out() {
    let grant = granted(json!({ "programs": { "always": ["cargo"] },
        "files": { "read": ["${workspace}"] } }));
    let wanted = asked(json!({
        "programs": { "always": ["cargo"], "homes": { "cargo": ["CARGO_HOME"] } },
        "files": { "read": ["${workspace}/src"] },
    }));
    let new = asked_beyond(&grant, &wanted);
    assert!(new.files.read.is_empty());
    assert_eq!(
        new.programs.homes,
        Some([("cargo".to_owned(), vec![ToolHome::CargoHome])].into())
    );
}

#[test]
fn what_was_dismissed_is_not_asked_again_but_something_new_is() {
    let mut grant = granted(json!({ "network": ["https://a.example"] }));
    assert!(grant.dismiss([item("network:https://b.example")]));
    assert!(!grant.dismiss([item("network:https://b.example")]), "once");
    let same = asked(json!({ "network": ["https://a.example", "https://b.example"] }));
    assert!(reload::is_empty(&asked_beyond(&grant, &same)));
    let more = asked(json!({ "network":
        ["https://a.example", "https://b.example", "https://c.example"] }));
    assert_eq!(asked_beyond(&grant, &more).network, ["https://c.example"]);
    // Dismissed is neither granted nor blocked.
    let b = crate::permission_items::Act::new(item("network:https://b.example")).unwrap();
    assert_eq!(
        grant.decide(&b),
        crate::permission_items::Decision::NotListed
    );
}

#[test]
fn what_is_blocked_is_not_asked() {
    let mut grant = granted(json!({}));
    grant.block_item(item("network:https://*.evil.example"));
    let wanted = asked(json!({ "network": ["https://x.evil.example", "https://ok.example"] }));
    assert_eq!(
        asked_beyond(&grant, &wanted).network,
        ["https://ok.example"]
    );
}

#[test]
fn a_grant_saved_before_the_dismissed_list_reads_with_none() {
    let mut value = serde_json::to_value(granted(json!({}))).unwrap();
    assert!(
        value["items"].get("dismissed").is_none(),
        "empty: not written"
    );
    value["items"].as_object_mut().unwrap().remove("dismissed");
    let back: PluginGrant = serde_json::from_value(value).unwrap();
    assert!(back.items.dismissed.is_empty());
    let mut grant = back;
    grant.dismiss([item("capability:terminal")]);
    let written = serde_json::to_value(&grant).unwrap();
    assert_eq!(
        written["items"]["dismissed"],
        json!(["capability:terminal"])
    );
}
