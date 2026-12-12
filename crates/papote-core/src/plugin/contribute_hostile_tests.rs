//! A hostile manifest's `contribute` map: every malformed or overreaching entry is refused,
//! with the slot and index that broke it.

use crate::plugin::contribute::{Contributions, parse};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn read(v: Value) -> Result<(Contributions, Vec<String>), String> {
    let map: BTreeMap<String, Vec<Value>> = serde_json::from_value(v).unwrap();
    let mut warnings = Vec::new();
    parse(map, &mut warnings).map(|c| (c, warnings))
}

fn refused(v: Value) -> String {
    match read(v.clone()) {
        Err(e) => e,
        Ok(_) => panic!("expected a refusal of {v}"),
    }
}

#[test]
fn an_empty_map_contributes_nothing() {
    let (c, warnings) = read(json!({})).unwrap();
    assert_eq!(c, Contributions::default());
    assert!(warnings.is_empty());
}

#[test]
fn an_entry_that_is_not_an_object_is_refused_in_typed_and_kept_slots() {
    for slot in [
        "shell.tab",
        "shell.status",
        "conversation.card",
        "shell.fence",
        "git.panel",
    ] {
        for bad in [json!("x"), json!(1), json!(null), json!([])] {
            let e = refused(json!({ slot: [bad] }));
            assert!(e.contains(&format!("[{slot:?}][0]")), "{slot}: {e}");
        }
    }
}

#[test]
fn views_reaching_out_of_the_plugin_folder_are_refused() {
    for view in [
        "../evil.js",
        "/etc/evil.js",
        "C:/evil.js",
        "views/../../x.js",
        "x.html",
        "",
    ] {
        let tab = refused(json!({ "shell.tab": [{ "id": "t", "title": "T", "view": view }] }));
        assert!(tab.contains("shell.tab"), "{view}: {tab}");
        let card = refused(json!({ "conversation.card": [{ "kind": "k", "view": view }] }));
        assert!(card.contains("conversation.card"), "{view}: {card}");
        let lent = refused(json!({ "dash.panel": [{ "view": view }] }));
        assert!(lent.contains("dash.panel"), "{view}: {lent}");
    }
    let not_text = refused(json!({ "dash.panel": [{ "view": 7 }] }));
    assert!(not_text.contains("must be a string"), "{not_text}");
}

#[test]
fn a_status_item_is_a_handler_or_a_view_never_both_or_neither() {
    let both = refused(json!({ "shell.status": [{ "id": "s", "handler": "h", "view": "v.js" }] }));
    assert!(both.contains("not both"), "{both}");
    let neither = refused(json!({ "shell.status": [{ "id": "s" }] }));
    assert!(neither.contains("not both"), "{neither}");
    let acts = refused(json!({ "shell.status": [{ "id": "s", "handler": "h",
        "actsForPerson": true }] }));
    assert!(acts.contains("actsForPerson"), "{acts}");
    let (c, _) = read(json!({ "shell.status": [{ "id": "s", "view": "v.js",
        "actsForPerson": true }] }))
    .unwrap();
    assert!(c.status[0].acts_for_person);
}

#[test]
fn names_claimed_twice_are_refused() {
    let tab = json!({ "id": "t", "title": "T", "view": "t.js" });
    let e = refused(json!({ "shell.tab": [tab.clone(), tab] }));
    assert!(e.contains("twice"), "{e}");
    let card = json!({ "kind": "k", "view": "k.js" });
    let e = refused(json!({ "conversation.card": [card.clone(), card] }));
    assert!(e.contains("twice"), "{e}");
    // Two fences may not both draw `mermaid`.
    let e = refused(json!({ "shell.fence": [
        { "id": "a", "langs": ["mermaid"], "frame": "a.js" },
        { "id": "b", "langs": ["mermaid"], "frame": "b.js" }
    ] }));
    assert!(e.contains("\"mermaid\" appears twice"), "{e}");
}

#[test]
fn a_global_command_left_with_only_reserved_keys_is_refused() {
    let e = refused(
        json!({ "shell.command": [{ "id": "c", "title": "C", "handler": "h",
        "keys": ["Mod+K", "Esc"], "global": true }] }),
    );
    assert!(e.contains("`global` needs `keys`"), "{e}");
    let e = refused(
        json!({ "shell.command": [{ "id": "c", "title": "C", "handler": "h",
        "global": true }] }),
    );
    assert!(e.contains("`global` needs `keys`"), "{e}");
}

#[test]
fn a_global_key_needs_a_modifier() {
    for keys in [json!("Enter"), json!(["Alt+P", "F2"]), json!("Shift+A")] {
        let e = refused(
            json!({ "shell.command": [{ "id": "c", "title": "C", "handler": "h",
            "keys": keys, "global": true }] }),
        );
        assert!(e.contains("needs Mod, Ctrl or Alt"), "{keys}: {e}");
    }
    let e = refused(
        json!({ "shell.command": [{ "id": "c", "title": "C", "handler": "h",
        "keys": "Enter", "global": true }] }),
    );
    assert!(e.contains("\"Enter\""), "{e}");
    for keys in ["Alt+P", "Mod+Shift+F", "Ctrl+Enter"] {
        assert!(
            read(
                json!({ "shell.command": [{ "id": "c", "title": "C", "handler": "h",
            "keys": keys, "global": true }] })
            )
            .is_ok(),
            "{keys}"
        );
    }
    // A bare key stays allowed for a command that is not global.
    assert!(
        read(
            json!({ "shell.command": [{ "id": "c", "title": "C", "handler": "h",
        "keys": "Enter" }] })
        )
        .is_ok()
    );
}

#[test]
fn a_command_names_one_action_and_a_well_formed_one() {
    let base = |extra: Value| {
        let mut c = json!({ "id": "c", "title": "C" });
        for (k, v) in extra.as_object().unwrap() {
            c[k] = v.clone();
        }
        json!({ "shell.command": [c] })
    };
    assert!(refused(base(json!({}))).contains("exactly one"));
    assert!(refused(base(json!({ "link": "  \t" }))).contains("`link` is empty"));
    assert!(refused(base(json!({ "event": "Bad Event" }))).contains("event:"));
    assert!(refused(base(json!({ "event": "e", "handler": "h" }))).contains("exactly one"));
    assert!(read(base(json!({ "event": "e" }))).is_ok());
}

#[test]
fn slot_ids_that_are_not_owner_dot_name_are_refused() {
    for slot in [
        "nodot",
        "git.",
        ".panel",
        "Git.panel",
        "../x.panel",
        "a b.c",
    ] {
        let e = refused(json!({ slot: [{}] }));
        assert!(e.contains("not a slot id"), "{slot}: {e}");
    }
    for slot in ["shell.sidebar", "conversation.header"] {
        let e = refused(json!({ slot: [{}] }));
        assert!(e.contains("unknown core slot"), "{slot}: {e}");
    }
}

/// A near miss of a core slot (`shell.tabs`) is refused naming every core slot, so the fix is
/// in the error; and each slot named there is one the reader takes.
#[test]
fn an_unknown_core_slot_lists_the_core_slots() {
    let e = refused(json!({ "shell.tabs": [{}] }));
    assert!(e.contains("\"shell.tabs\""), "{e}");
    for slot in crate::plugin::contribute::CORE_SLOTS {
        assert!(e.contains(slot), "{slot}: {e}");
        assert!(read(json!({ slot: [] })).is_ok(), "{slot} is read");
    }
}

#[test]
fn a_lent_entry_is_kept_and_only_its_view_is_checked() {
    let (c, _) =
        read(json!({ "dash.panel": [{ "view": "p.js", "anything": [1, 2] }, {}] })).unwrap();
    assert_eq!(c.other["dash.panel"].len(), 2);
    assert_eq!(c.lent_views().collect::<Vec<_>>(), ["p.js"]);
}

#[test]
fn the_first_bad_entry_is_named_by_its_index() {
    let e = refused(json!({ "shell.tab": [
        { "id": "a", "title": "A", "view": "a.js" },
        { "id": "b", "title": " ", "view": "b.js" }
    ] }));
    assert!(e.starts_with("contribute[\"shell.tab\"][1]:"), "{e}");
}
