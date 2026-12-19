//! What an update gains beyond its permissions, past the agents, note, confirm marks and slots
//! that `install_tests.rs` covers through a plan.

use super::*;
use crate::plugin::manifest::parse;
use serde_json::{Value, json};

/// A manifest of plugin `demo` with a backend, a person capability and a global key granted,
/// and `contribute` and `settings` as given.
fn manifest(version: &str, contribute: Value, settings: Value) -> Manifest {
    let m = json!({ "id": "demo", "name": "Demo", "version": version, "api": 1,
        "backend": { "kind": "wasm", "component": "b.wasm" },
        "permissions": { "host": ["run", "run.person", "globalKey"] },
        "contribute": contribute, "settings": settings });
    parse(&m.to_string()).unwrap()
}

#[test]
fn a_dropped_sensitive_mark_and_new_reach_of_the_shell_are_gained_powers() {
    let old = manifest(
        "1.0.0",
        json!({
            "shell.tab": [{ "id": "t", "title": "T", "view": "t.js" }],
            "shell.link": [{ "scheme": "dice", "handler": "resolve" }],
            "shell.fence": [{ "id": "f", "langs": ["dice"], "frame": "f.js" }],
            "shell.command": [{ "id": "go", "title": "Go", "handler": "go", "keys": "Mod+G" }]
        }),
        json!({ "cmd": { "type": "string", "default": "", "sensitive": true },
            "gone": { "type": "string", "default": "", "sensitive": true } }),
    );
    let new = manifest(
        "1.0.1",
        json!({
            "shell.tab": [{ "id": "t", "title": "T", "view": "t.js", "actsForPerson": true }],
            "shell.link": [{ "scheme": "dice", "handler": "resolve" },
                { "scheme": "https", "handler": "resolve" }],
            "shell.fence": [{ "id": "f", "langs": ["dice", "mermaid"], "frame": "f.js" }],
            "shell.command": [{ "id": "go", "title": "Go", "handler": "go", "keys": "Mod+G",
                "global": true }]
        }),
        json!({ "cmd": { "type": "string", "default": "" } }),
    );
    let gained = PowerChanges::between(&new, Some(&old));
    assert_eq!(
        gained,
        PowerChanges {
            // A setting that is gone applies nothing: only the one kept without its mark.
            sensitive_dropped: vec!["cmd".into()],
            acting_views_added: vec!["shell.tab:t".into()],
            links_added: vec!["https".into()],
            fence_langs_added: vec!["mermaid".into()],
            global_keys_added: vec!["go".into()],
            ..PowerChanges::default()
        }
    );
    // Going the other way gains none of it.
    assert!(PowerChanges::between(&old, Some(&new)).is_empty());
    assert!(PowerChanges::between(&new, Some(&new)).is_empty());
    // A version replaced that cannot be read: everything the new one claims is gained.
    let blind = PowerChanges::between(&new, None);
    assert_eq!(blind.links_added, ["dice", "https"]);
    assert_eq!(blind.acting_views_added, ["shell.tab:t"]);
    assert!(
        blind.sensitive_dropped.is_empty(),
        "nothing was marked to drop"
    );
}

#[test]
fn a_lent_panel_newly_acting_for_the_person_is_a_gained_power() {
    let panel = |acts: bool| json!({ "dashboard.panel": [{ "id": "quick", "view": "q.js", "actsForPerson": acts }] });
    let old = manifest("1.0.0", panel(false), json!({}));
    let new = manifest("1.0.1", panel(true), json!({}));
    let gained = PowerChanges::between(&new, Some(&old));
    assert_eq!(gained.acting_views_added, ["dashboard.panel:quick"]);
    assert!(
        PowerChanges::between(&old, Some(&new))
            .acting_views_added
            .is_empty()
    );
}
