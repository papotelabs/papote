//! A plugin's lent slots judged against the plugins found: the real Dashboard's `panel` offer,
//! a slot no plugin owns, a slot its owner does not offer, and entries its offer cannot use.

use super::check_lent_slots;
use crate::plugin::added::Found;
use crate::plugin::manifest::{Manifest, parse};
use serde_json::{Value, json};

/// The plugins found: the shipped Dashboard, whose `panel` slot takes `width` as an integer.
fn found() -> Found {
    let dashboard = include_str!("../../../../plugins/dashboard/plugin.json");
    Found {
        valid: vec![parse(dashboard).expect("the Dashboard's manifest reads")],
        ..Found::default()
    }
}

/// A plugin `mine` with `extra` merged into its manifest (`contribute`, `offer`).
fn mine(extra: Value) -> Manifest {
    let mut m = json!({ "id": "mine", "name": "Mine", "description": "A test plugin.",
        "version": "0.1.0", "api": 1 });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    parse(&m.to_string()).expect("the test manifest reads")
}

fn lending(slot: &str, entries: Value) -> Manifest {
    mine(json!({ "contribute": { slot: entries } }))
}

fn refused(m: &Manifest) -> String {
    match check_lent_slots(m, &found()) {
        Err(e) => e,
        Ok(w) => panic!("expected a refusal, got the warnings {w:?}"),
    }
}

#[test]
fn a_slot_no_plugin_owns_is_a_warning_listing_the_slots_offered() {
    let m = lending("probe.slot", json!([{ "id": "x" }]));
    let warnings = check_lent_slots(&m, &found()).expect("not refused");
    let [w] = warnings.as_slice() else {
        panic!("one warning: {warnings:?}")
    };
    assert!(w.starts_with("contribute[\"probe.slot\"]: "), "{w}");
    assert!(w.contains("no plugin Papote knows offers this slot"), "{w}");
    assert!(w.contains("\"probe\""), "{w}");
    assert!(w.contains("dashboard.panel"), "{w}");
}

#[test]
fn a_slot_its_owner_does_not_offer_is_refused_naming_what_it_offers() {
    let e = refused(&lending(
        "dashboard.nope",
        json!([{ "id": "x", "view": "p.js" }]),
    ));
    assert!(e.starts_with("contribute[\"dashboard.nope\"]: "), "{e}");
    assert!(e.contains("does not offer this slot"), "{e}");
    assert!(e.contains("dashboard.panel"), "{e}");
}

#[test]
fn a_panel_without_its_view_or_with_a_bad_width_is_refused_with_why() {
    let no_view = refused(&lending(
        "dashboard.panel",
        json!([{ "id": "p", "title": "P" }]),
    ));
    assert!(
        no_view.starts_with("contribute[\"dashboard.panel\"][0]: "),
        "{no_view}"
    );
    assert!(no_view.contains("has no `view`"), "{no_view}");

    let wide = json!([
        { "id": "ok", "view": "ok.js" },
        { "id": "p", "view": "p.js", "width": "wide" }
    ]);
    let wide = refused(&lending("dashboard.panel", wide));
    assert!(
        wide.starts_with("contribute[\"dashboard.panel\"][1]: "),
        "{wide}"
    );
    assert!(wide.contains("\"width\" must be integer"), "{wide}");

    let twice = json!([{ "id": "p", "view": "p.js" }, { "id": "p", "view": "q.js" }]);
    let twice = refused(&lending("dashboard.panel", twice));
    assert!(twice.contains("[1]: \"p\" appears twice"), "{twice}");
}

#[test]
fn a_valid_panel_is_accepted_with_no_warning() {
    let m = lending(
        "dashboard.panel",
        json!([{ "id": "summary", "title": "Summary", "view": "views/summary.js",
            "description": "What changed.", "width": 4, "height": "fit" }]),
    );
    assert_eq!(check_lent_slots(&m, &found()), Ok(Vec::new()));
}

/// A slot of the plugin's own is judged against its manifest as now written, not the copy
/// found, which may not offer it yet.
#[test]
fn an_own_slot_is_judged_against_the_manifest_being_read() {
    let m = mine(json!({
        "offer": { "cards": { "kind": "many", "accepts": "view", "entry": { "size": "integer" } } },
        "contribute": { "mine.cards": [{ "id": "a", "view": "a.js", "size": 2 }] }
    }));
    assert_eq!(check_lent_slots(&m, &found()), Ok(Vec::new()));
    let bad = mine(json!({
        "offer": { "cards": { "kind": "many", "accepts": "view", "entry": { "size": "integer" } } },
        "contribute": { "mine.cards": [{ "id": "a", "view": "a.js", "size": "big" }] }
    }));
    assert!(refused(&bad).contains("\"size\" must be integer"));
}

/// A data slot calls a handler of the contributor's backend; a menu is filled by `shell.menu`.
#[test]
fn a_data_entry_without_a_backend_and_a_lent_menu_are_refused() {
    let data = mine(json!({
        "offer": { "rows": { "kind": "many", "accepts": "data" } },
        "contribute": { "mine.rows": [{ "handler": "rows" }] }
    }));
    let e = refused(&data);
    assert!(e.starts_with("contribute[\"mine.rows\"][0]: "), "{e}");
    assert!(e.contains("no backend"), "{e}");
    let no_handler = mine(json!({
        "offer": { "rows": { "kind": "many", "accepts": "data" } },
        "contribute": { "mine.rows": [{ "id": "rows" }] }
    }));
    assert!(refused(&no_handler).contains("has no `handler`"));

    let menu = mine(json!({
        "offer": { "row": { "kind": "menu" } },
        "contribute": { "mine.row": [{ "id": "x" }] }
    }));
    let e = refused(&menu);
    assert!(e.contains("is a menu") && e.contains("shell.menu"), "{e}");
    // Named as one of its owner's menus when another slot of it is asked for.
    let nope = mine(json!({
        "offer": { "row": { "kind": "menu" } },
        "contribute": { "mine.nope": [{ "id": "x" }] }
    }));
    let e = refused(&nope);
    assert!(
        e.contains("offers no slot to fill") && e.contains("mine.row"),
        "{e}"
    );
}

#[test]
fn a_when_the_core_cannot_judge_is_refused() {
    let m = lending(
        "dashboard.panel",
        json!([{ "id": "p", "view": "p.js", "when": { "file": "*.rs" } }]),
    );
    assert!(refused(&m).contains("`when.file`"));
}
