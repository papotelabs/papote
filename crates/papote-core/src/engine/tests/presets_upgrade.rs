//! The one-time rewrite of the person's stored presets: a single `place` becomes `places`, a
//! `{fact}` template becomes MiniJinja marked `jinja`; done once, and by every path that reads
//! the rows.

use super::world;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::presets::{PresetChange, PresetId, PresetRows};
use crate::store::Store;
use serde_json::{Value, json};

fn legacy_rows() -> Vec<(PresetId, PresetChange)> {
    let row = |v: Value| serde_json::from_value::<PresetChange>(v).unwrap();
    vec![
        (
            PresetId::own(1),
            row(json!({ "place": "start", "title": "Plan", "prompt": "Plan {workspace} {{x}}" })),
        ),
        (
            PresetId::parse("files.review").unwrap(),
            row(json!({ "title": "Mine", "prompt": "Check {path}" })),
        ),
        (
            PresetId::of_place("start"),
            row(json!({ "wandHidden": true })),
        ),
    ]
}

fn world_with_legacy_rows() -> super::World {
    let w = world();
    w.plugins.set_snapshot(crate::presets::tests::plugins());
    let rows = PresetRows {
        set: legacy_rows(),
        ..PresetRows::default()
    };
    block_on(w.store.change_prepared_presets(&w.slug, rows)).unwrap();
    w
}

fn stored(w: &super::World) -> std::collections::BTreeMap<PresetId, PresetChange> {
    block_on(w.store.prepared_presets(&w.slug)).unwrap()
}

#[test]
fn listing_rewrites_the_stored_rows_once() {
    let w = world_with_legacy_rows();
    let list = block_on(w.engine.prepared_list(&w.slug)).unwrap();
    let own = list
        .presets
        .iter()
        .find(|p| p.id == PresetId::own(1))
        .unwrap();
    assert_eq!(own.places, ["start"]);
    assert_eq!(own.prompt, "Plan {{ fact.workspace }} {{ \"{\" }}x}");
    assert_eq!(serde_json::to_value(own.syntax).unwrap(), "jinja");

    let rows = stored(&w);
    let row = &rows[&PresetId::own(1)];
    assert_eq!(
        (row.place.as_deref(), row.places.as_deref()),
        (None, Some(["start".to_owned()].as_slice()))
    );
    assert_eq!(
        row.prompt.as_deref(),
        Some("Plan {{ fact.workspace }} {{ \"{\" }}x}")
    );
    let over = &rows[&PresetId::parse("files.review").unwrap()];
    assert_eq!(over.prompt.as_deref(), Some("Check {{ fact.path }}"));
    assert_eq!(
        rows[&PresetId::of_place("start")],
        legacy_rows()[2].1,
        "a place row is kept"
    );

    let commits = w.store.commits();
    let again = block_on(w.engine.prepared_list(&w.slug)).unwrap();
    assert_eq!(again.presets, list.presets);
    assert_eq!(stored(&w), rows);
    assert_eq!(w.store.commits(), commits, "the second read writes nothing");
}

#[test]
fn an_edit_rewrites_the_old_rows_first_and_keeps_them_apart_from_the_edit() {
    let w = world_with_legacy_rows();
    let edit = crate::presets::PresetEdit {
        id: None,
        preset: serde_json::from_value(json!({ "places": ["new-menu"], "title": "N",
            "prompt": "Hi", "syntax": "jinja" }))
        .unwrap(),
    };
    let (_, added) = block_on(w.engine.set_prepared(&w.slug, vec![edit])).unwrap();
    assert_eq!(added, [PresetId::own(2)]);
    let rows = stored(&w);
    assert_eq!(
        rows[&PresetId::own(1)].syntax,
        crate::prepared_template::TemplateSyntax::Jinja
    );
    assert_eq!(
        rows[&PresetId::own(2)].places.as_deref(),
        Some(["new-menu".to_owned()].as_slice())
    );
}

#[test]
fn a_preset_is_found_by_id_with_the_persons_changes_applied() {
    let w = world_with_legacy_rows();
    let (preset, workspace) =
        block_on(w.engine.prepared_preset(&w.slug, &PresetId::own(1))).unwrap();
    assert_eq!(preset.title, "Plan");
    assert_eq!(workspace.slug, w.slug);
    let (over, _) = block_on(
        w.engine
            .prepared_preset(&w.slug, &PresetId::parse("files.review").unwrap()),
    )
    .unwrap();
    assert_eq!(over.title, "Mine");
    let err = block_on(w.engine.prepared_preset(&w.slug, &PresetId::own(9))).unwrap_err();
    assert!(
        matches!(&err, EngineError::Invalid(m) if m.contains("own.9")),
        "{err}"
    );
}
