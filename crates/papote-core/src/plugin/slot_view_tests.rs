//! The views a plugin lends: which are served in its view, and the manifest's check of a lent
//! `view` path.

use super::*;
use crate::plugin::manifest::parse;
use serde_json::json;
use std::collections::BTreeMap;

fn manifest(id: &str, extra: Value) -> Result<Manifest, String> {
    let mut m = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1 });
    if let (Some(m), Some(extra)) = (m.as_object_mut(), extra.as_object()) {
        m.extend(extra.clone());
    }
    parse(&m.to_string()).map_err(|e| e.to_string())
}

fn found() -> Result<Found, String> {
    let dashboard = manifest(
        "dashboard",
        json!({ "offer": {
            "panel": { "kind": "many", "accepts": "view", "entry": { "width": "integer" } },
            "sources": { "kind": "many", "accepts": "data" }
        } }),
    )?;
    Ok(Found {
        valid: vec![dashboard],
        refused: Default::default(),
    })
}

#[test]
fn serves_the_views_lent_to_a_view_slot_of_a_plugin_found() -> Result<(), String> {
    let runner = manifest(
        "runner",
        json!({ "contribute": {
            "dashboard.panel": [
                { "id": "runs", "title": "Runs", "icon": "play", "view": "panels/runs.js",
                  "width": 2 },
                { "id": "last", "view": "panels/last.js", "width": "wide" },
                { "id": "runs", "view": "panels/again.js" },
                { "id": "no-view" }
            ],
            "dashboard.sources": [{ "handler": "runs", "view": "panels/source.js" }],
            "gone.panel": [{ "id": "x", "view": "panels/gone.js" }],
            "shell.widget": [{ "id": "w", "title": "W", "view": "panels/widget.js",
                "props": { "n": "integer" } }]
        } }),
    )?;
    let views = slot_views(&runner, &found()?);
    assert_eq!(
        views,
        vec![
            SlotViewEntry {
                slot: "shell.widget".into(),
                id: "w".into(),
                title: Some("W".into()),
                icon: None,
                view: "panels/widget.js".into(),
                props: Some(BTreeMap::from([("n".to_owned(), PropType::Integer)])),
                runtime: ViewRuntime::Worker,
                shadow: true,
            },
            SlotViewEntry {
                slot: "dashboard.panel".into(),
                id: "runs".into(),
                title: Some("Runs".into()),
                icon: Some("play".into()),
                view: "panels/runs.js".into(),
                props: None,
                runtime: ViewRuntime::Worker,
                shadow: true,
            }
        ],
        "widgets, then only a readable entry of a view slot, once per id"
    );
    let wire = serde_json::to_value(&views).map_err(|e| e.to_string())?;
    assert_eq!(
        wire,
        json!([
            { "slot": "shell.widget", "id": "w", "title": "W", "view": "panels/widget.js",
              "props": { "n": "integer" } },
            { "slot": "dashboard.panel", "id": "runs", "title": "Runs", "icon": "play",
              "view": "panels/runs.js" }
        ])
    );
    // `last` is not served: its `width` breaks the offer, and `slot.list` says why.
    let last = json!({ "id": "last", "view": "panels/last.js", "width": "wide" });
    let offer = &found()?.valid[0].offer["panel"];
    assert_eq!(
        read_view_entry(&last, offer).err().as_deref(),
        Some("\"width\" must be integer")
    );
    Ok(())
}

#[test]
fn the_manifest_checks_a_lent_view_and_declares_it() -> Result<(), String> {
    let lent = |view: Value| {
        manifest(
            "runner",
            json!({ "contribute": { "dashboard.panel": [{ "id": "runs", "view": view }] } }),
        )
    };
    let m = lent(json!("panels/runs.js"))?;
    // Declared, so the host serves its file and the catalog checks it exists.
    assert!(m.contribute.views().contains("panels/runs.js"));
    assert_eq!(
        m.contribute.lent_views().collect::<Vec<_>>(),
        ["panels/runs.js"]
    );
    for (bad, why) in [
        (json!("../out.js"), ".."),
        (json!("panels/runs.ts"), ".js"),
        (json!(3), "must be a string"),
    ] {
        let e = lent(bad.clone()).err().unwrap_or_default();
        assert!(
            e.contains("contribute[\"dashboard.panel\"][0]") && e.contains(why),
            "{bad}: {e}"
        );
    }
    // A widget is typed: its view is declared with the manifest's views, not as a lent one,
    // and a bad one refuses the manifest.
    let widget = manifest(
        "w",
        json!({ "contribute": { "shell.widget": [
            { "id": "x", "view": "w/x.js", "props": {} }] } }),
    )?;
    assert_eq!(widget.contribute.lent_views().count(), 0);
    assert!(widget.contribute.views().contains("w/x.js"));
    let bad = manifest(
        "w",
        json!({ "contribute": { "shell.widget": [{ "id": "x", "view": 3, "props": {} }] } }),
    );
    assert!(bad.is_err());
    // `conversation.workingFolder` is typed: it has a `handler` and no view.
    let typed = manifest(
        "w",
        json!({ "backend": { "kind": "wasm", "component": "plugin.wasm" },
            "contribute": { "conversation.workingFolder": [{ "handler": "wf" }] } }),
    )?;
    assert_eq!(typed.contribute.lent_views().count(), 0);
    let with_view = manifest(
        "w",
        json!({ "backend": { "kind": "wasm", "component": "plugin.wasm" },
            "contribute": { "conversation.workingFolder": [
                { "handler": "wf", "view": "x.js" }] } }),
    );
    assert!(with_view.is_err_and(|e| e.contains("view")));
    Ok(())
}
