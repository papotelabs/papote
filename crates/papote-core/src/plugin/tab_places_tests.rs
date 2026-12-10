//! `places` on a `shell.tab` entry, read by the manifest reader: kept as written when well
//! formed, and every broken rule refuses the manifest.

use super::*;
use crate::plugin::manifest::parse;
use serde_json::{Value, json};

fn manifest(id: &str, tabs: Value) -> Result<crate::plugin::manifest::Manifest, String> {
    let m = json!({ "id": id, "name": "Runner", "version": "1.0.0", "api": 1,
        "contribute": { "shell.tab": tabs } });
    parse(&m.to_string()).map_err(|e| e.to_string())
}

fn with_places(places: Value) -> Result<crate::plugin::manifest::Manifest, String> {
    manifest(
        "runner",
        json!([{ "id": "runner", "title": "Runner", "view": "r.js", "places": places }]),
    )
}

#[test]
fn well_formed_places_are_kept() {
    let m = with_places(json!([
        { "anchor": "add-script", "title": "Add a script",
          "description": "The button that saves a new script." },
        { "anchor": "History_1", "title": "Past runs", "path": ["history", "a/b"],
          "query": { "filter": "failed" } }
    ]))
    .unwrap_or_else(|e| panic!("{e}"));
    let places = &m.contribute.tabs[0].places;
    assert_eq!(places.len(), 2);
    assert_eq!(places[1].path, ["history", "a/b"]);
    assert_eq!(
        places[1].query.get("filter").map(String::as_str),
        Some("failed")
    );
    // Written back as read; absent fields stay absent.
    let back = serde_json::to_value(&places[0]).unwrap_or_default();
    assert_eq!(
        back,
        json!({ "anchor": "add-script", "title": "Add a script",
            "description": "The button that saves a new script." })
    );
    // A tab without places writes no `places`.
    let bare = with_places(json!([])).unwrap_or_else(|e| panic!("{e}"));
    let tab = serde_json::to_value(&bare.contribute.tabs[0]).unwrap_or_default();
    assert!(tab.get("places").is_none(), "{tab}");
}

#[test]
fn a_broken_place_refuses_the_manifest() {
    let place = |extra: Value| {
        let mut p = json!({ "anchor": "a", "title": "A" });
        if let (Some(p), Some(extra)) = (p.as_object_mut(), extra.as_object()) {
            p.extend(extra.clone());
        }
        p
    };
    for (bad, says) in [
        (place(json!({ "selector": "#x" })), "unknown field"),
        (place(json!({ "anchor": "" })), "`anchor`"),
        (place(json!({ "anchor": "a.b" })), "`anchor`"),
        (place(json!({ "anchor": "a b" })), "`anchor`"),
        (
            place(json!({ "anchor": "a".repeat(PLUGIN_ANCHOR_MAX + 1) })),
            "`anchor`",
        ),
        (place(json!({ "title": "  " })), "`title` is empty"),
        (place(json!({ "title": "two\nlines" })), "`title`"),
        (
            place(json!({ "title": "t".repeat(PLACE_TITLE_MAX + 1) })),
            "`title`",
        ),
        (
            place(json!({ "description": "d".repeat(PLACE_DESCRIPTION_MAX + 1) })),
            "`description`",
        ),
        (place(json!({ "path": [".."] })), "`path`"),
        (place(json!({ "path": [""] })), "`path`"),
        (place(json!({ "query": { "c": "c_1" } })), "`query`"),
        (place(json!({ "query": { "a b": "x" } })), "`query`"),
        (json!({ "title": "No anchor" }), "anchor"),
    ] {
        let err = with_places(json!([bad])).expect_err("refused");
        assert!(err.contains(says), "{bad}: {err}");
        assert!(err.contains("shell.tab"), "{err}");
    }
    let many: Vec<Value> = (0..=PLACES_MAX)
        .map(|i| json!({ "anchor": format!("a{i}"), "title": "A" }))
        .collect();
    let err = with_places(json!(many)).expect_err("too many");
    assert!(err.contains("at most 32"), "{err}");
    let most: Vec<Value> = (0..PLACES_MAX)
        .map(|i| json!({ "anchor": format!("a{i}"), "title": "A" }))
        .collect();
    assert!(with_places(json!(most)).is_ok());
}

#[test]
fn an_anchor_is_unique_among_all_the_plugins_tabs() {
    let tabs = json!([
        { "id": "one", "title": "One", "view": "1.js", "places": [{ "anchor": "go", "title": "Go" }] },
        { "id": "two", "title": "Two", "view": "2.js", "places": [{ "anchor": "go", "title": "Go" }] }
    ]);
    let err = manifest("runner", tabs).expect_err("twice");
    assert!(err.contains("\"go\" appears twice"), "{err}");
    let same_tab = with_places(json!([
        { "anchor": "go", "title": "Go" }, { "anchor": "go", "title": "Again" }
    ]));
    assert!(same_tab.is_err());
}

#[test]
fn plugin_id_and_anchor_together_fit_a_show_links_anchor() {
    let id = "p".repeat(24);
    let fits = "a".repeat(ANCHOR_MAX - 25);
    let one = |anchor: &str| {
        json!([{ "id": "t", "title": "T", "view": "t.js",
            "places": [{ "anchor": anchor, "title": "A" }] }])
    };
    assert!(manifest(&id, one(&fits)).is_ok());
    let err = manifest(&id, one(&format!("{fits}a"))).expect_err("too long");
    assert!(err.contains("too long for this plugin id"), "{err}");
    // A short id leaves room for the longest anchor.
    assert!(manifest("runner", one(&"a".repeat(PLUGIN_ANCHOR_MAX))).is_ok());
}
