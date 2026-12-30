//! Settings › Prepared conversations: the person's presets of a workspace, checked, stored,
//! published on the workspace's topic and merged with what its plugins ship.

use super::world;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::presets::{PresetChange, PresetEdit, PresetId};
use crate::view::{PatchOp, Topic};
use serde_json::{Value, json};

fn edit(id: Option<&str>, preset: Value) -> PresetEdit {
    PresetEdit {
        id: id.map(|i| PresetId::parse(i).unwrap()),
        preset: serde_json::from_value(preset).unwrap(),
    }
}

fn ids(list: &crate::presets::merge::PresetList) -> Vec<&str> {
    list.presets.iter().map(|p| p.id.as_str()).collect()
}

fn with_plugins() -> super::World {
    let w = world();
    w.plugins.set_snapshot(crate::presets::tests::plugins());
    w
}

#[test]
fn an_own_preset_is_numbered_stored_published_and_listed() {
    let w = with_plugins();
    let plan = json!({ "place": "start", "title": "Plan", "prompt": "Plan for {workspace}" });
    let (list, added) = block_on(w.engine.set_prepared(
        &w.slug,
        vec![edit(None, plan.clone()), edit(None, plan.clone())],
    ))
    .unwrap();
    assert_eq!(
        added,
        [PresetId::own(1), PresetId::own(2)],
        "numbered within the workspace"
    );
    assert_eq!(
        ids(&list),
        [
            "files.explain-lines",
            "files.review",
            "wiki.update-page",
            "own.1",
            "own.2"
        ]
    );
    let stored: PresetChange = serde_json::from_value(plan).unwrap();
    let published = w.sink.ops().into_iter().any(|(t, op)| {
        t == Topic::Workspace(w.slug.clone())
            && op == PatchOp::set(path!["prepared", "own.2"], &stored)
    });
    assert!(published, "every window on the workspace sees it");
    let snapshot = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert_eq!(
        snapshot.prepared.get(&PresetId::own(1)),
        Some(&Some(stored))
    );

    let list = block_on(w.engine.delete_prepared(&w.slug, vec![PresetId::own(1)])).unwrap();
    assert_eq!(ids(&list)[3..], ["own.2"]);
    let gone = w
        .sink
        .ops()
        .into_iter()
        .any(|(_, op)| op == PatchOp::set(path!["prepared", "own.1"], &None::<PresetChange>));
    assert!(gone, "a deletion is published as null");
    let (_, added) = block_on(w.engine.set_prepared(
        &w.slug,
        vec![edit(
            None,
            json!({ "place": "start", "title": "Third", "prompt": "c" }),
        )],
    ))
    .unwrap();
    assert_eq!(added, [PresetId::own(3)]);
}

#[test]
fn an_override_keeps_what_differs_and_reset_keeps_hidden_and_order() {
    let w = with_plugins();
    let (list, _) = block_on(w.engine.set_prepared(
        &w.slug,
        vec![edit(
            Some("files.review"),
            json!({ "title": "Review it", "prompt": "Review {path}", "hidden": true, "order": 3 }),
        )],
    ))
    .unwrap();
    let review = &list.presets[1];
    assert!(review.edited && review.hidden);
    let snapshot = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    let kept: PresetChange =
        serde_json::from_value(json!({ "title": "Review it", "hidden": true, "order": 3 }))
            .unwrap();
    assert_eq!(
        snapshot
            .prepared
            .get(&PresetId::parse("files.review").unwrap()),
        Some(&Some(kept)),
        "the prompt equal to the plugin's is not kept"
    );

    let list = block_on(
        w.engine
            .reset_prepared(&w.slug, vec![PresetId::parse("files.review").unwrap()]),
    )
    .unwrap();
    let review = &list.presets[1];
    assert_eq!(review.title, "Review");
    assert!(!review.edited && review.hidden);
    assert_eq!(review.order, Some(3));

    let list = block_on(
        w.engine
            .delete_prepared(&w.slug, vec![PresetId::parse("files.review").unwrap()]),
    )
    .unwrap();
    assert!(!list.presets[1].hidden, "delete forgets every change");
    let snapshot = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert!(snapshot.prepared.is_empty());
}

#[test]
fn a_change_that_sets_nothing_is_removed() {
    let w = with_plugins();
    let review = || Some("files.review");
    block_on(
        w.engine
            .set_prepared(&w.slug, vec![edit(review(), json!({ "hidden": true }))]),
    )
    .unwrap();
    block_on(
        w.engine
            .set_prepared(&w.slug, vec![edit(review(), json!({ "title": "Review" }))]),
    )
    .unwrap();
    let snapshot = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert!(snapshot.prepared.is_empty());
}

#[test]
fn a_bad_batch_changes_nothing() {
    let w = with_plugins();
    let commits = w.store.commits();
    let good = edit(
        None,
        json!({ "place": "start", "title": "Plan", "prompt": "Plan" }),
    );
    let cases = [
        (
            edit(Some("files.nope"), json!({ "hidden": true })),
            "no plugin added to this workspace ships the preset files.nope",
        ),
        (
            edit(
                Some("own.4"),
                json!({ "place": "start", "title": "t", "prompt": "p" }),
            ),
            "no preset own.4",
        ),
        (
            edit(Some("files.review"), json!({ "place": "start" })),
            "keeps its `places`",
        ),
        (
            edit(None, json!({ "place": "start", "title": "t" })),
            "needs a `prompt`",
        ),
    ];
    for (bad, why) in cases {
        let err = block_on(w.engine.set_prepared(&w.slug, vec![good.clone(), bad])).unwrap_err();
        assert!(
            matches!(&err, EngineError::Invalid(m) if m.contains(why) && m.starts_with("presets[1]")),
            "{err} should say {why:?}"
        );
    }
    let twice = vec![
        edit(Some("files.review"), json!({ "hidden": true })),
        edit(Some("files.review"), json!({ "hidden": false })),
    ];
    assert!(block_on(w.engine.set_prepared(&w.slug, twice)).is_err());
    let own = block_on(w.engine.reset_prepared(&w.slug, vec![PresetId::own(1)])).unwrap_err();
    assert!(own.to_string().contains("delete it instead"), "{own}");
    assert_eq!(w.store.commits(), commits, "nothing was written");
    let snapshot = block_on(w.engine.workspace_snapshot(&w.slug)).unwrap();
    assert!(snapshot.prepared.is_empty());
}

#[test]
fn presets_are_per_workspace_and_go_with_it() {
    let w = with_plugins();
    let other = WorkspaceSlug::parse("other").unwrap();
    block_on(w.engine.create_workspace("Other", None)).unwrap();
    let own = json!({ "place": "start", "title": "Plan", "prompt": "Plan" });
    block_on(w.engine.set_prepared(&w.slug, vec![edit(None, own)])).unwrap();
    let list = block_on(w.engine.prepared_list(&other)).unwrap();
    assert!(
        !ids(&list).contains(&"own.1"),
        "not offered in another workspace"
    );

    block_on(w.engine.delete_workspace(&w.slug, false)).unwrap();
    let again = block_on(w.engine.create_workspace("Dev", None)).unwrap();
    assert_eq!(again.slug, w.slug, "the slug is free again");
    let list = block_on(w.engine.prepared_list(&w.slug)).unwrap();
    assert!(!ids(&list).contains(&"own.1"), "deleted with the workspace");
}

#[test]
fn an_unknown_workspace_is_not_found() {
    let w = world();
    let nowhere = WorkspaceSlug::parse("nowhere").unwrap();
    let err = block_on(w.engine.prepared_list(&nowhere)).unwrap_err();
    assert!(matches!(err, EngineError::NotFound { .. }), "{err}");
}

#[test]
fn a_place_row_hides_the_wand_and_is_never_a_preset() {
    let w = with_plugins();
    let (list, added) = block_on(w.engine.set_prepared(
        &w.slug,
        vec![
            edit(Some("place:start"), json!({ "wandHidden": true })),
            edit(
                Some("place:conversation/message"),
                json!({ "wandHidden": true }),
            ),
        ],
    ))
    .unwrap();
    assert!(added.is_empty());
    assert_eq!(list.wand_hidden, ["conversation/message", "start"]);
    assert_eq!(ids(&list).len(), 3, "a place row is no preset");
    assert!(list.gone.is_empty(), "nor a change whose plugin is gone");
    let published = w.sink.ops().into_iter().any(|(_, op)| {
        op == PatchOp::set(
            path!["prepared", "place:start"],
            &PresetChange {
                wand_hidden: true,
                ..PresetChange::default()
            },
        )
    });
    assert!(published);

    // `false` is the default: the row goes.
    let (list, _) = block_on(
        w.engine
            .set_prepared(&w.slug, vec![edit(Some("place:start"), json!({}))]),
    )
    .unwrap();
    assert_eq!(list.wand_hidden, ["conversation/message"]);

    let list = block_on(
        w.engine
            .reset_prepared(&w.slug, vec![PresetId::of_place("conversation/message")]),
    )
    .unwrap();
    assert!(list.wand_hidden.is_empty(), "reset drops the row");
    block_on(w.engine.set_prepared(
        &w.slug,
        vec![edit(Some("place:start"), json!({ "wandHidden": true }))],
    ))
    .unwrap();
    let list = block_on(
        w.engine
            .delete_prepared(&w.slug, vec![PresetId::of_place("start")]),
    )
    .unwrap();
    assert!(list.wand_hidden.is_empty());
}

#[test]
fn a_place_row_takes_only_wand_hidden_and_a_preset_never_does() {
    let w = with_plugins();
    for (id, preset, why) in [
        (
            Some("place:start"),
            json!({ "title": "x" }),
            "only `wandHidden`",
        ),
        (
            Some("place:start"),
            json!({ "hidden": true }),
            "only `wandHidden`",
        ),
        (
            Some("files.review"),
            json!({ "wandHidden": true }),
            "belongs to a place",
        ),
    ] {
        let r = block_on(w.engine.set_prepared(&w.slug, vec![edit(id, preset)]));
        let Err(EngineError::Invalid(m)) = r else {
            panic!("{id:?} should be refused");
        };
        assert!(m.contains(why), "{m}");
    }
    assert!(PresetId::parse("place:bogus").is_err());
    let own = json!({ "place": "start", "title": "t", "prompt": "p", "wandHidden": true });
    assert!(block_on(w.engine.set_prepared(&w.slug, vec![edit(None, own)])).is_err());
}

#[test]
fn the_caps_hold_at_their_bounds() {
    use crate::presets::{MAX_CHANGE, MAX_OWN};
    let w = with_plugins();
    let own = || {
        edit(
            None,
            json!({ "place": "start", "title": "t", "prompt": "p" }),
        )
    };
    let over = vec![own(); MAX_CHANGE + 1];
    let err = block_on(w.engine.set_prepared(&w.slug, over)).unwrap_err();
    assert!(err.to_string().contains("a call"), "{err}");
    let reset = vec![PresetId::parse("files.review").unwrap(); MAX_CHANGE + 1];
    assert!(block_on(w.engine.reset_prepared(&w.slug, reset)).is_err());

    // Exactly the cap of own presets fits; one more, in a later call, does not.
    let (_, added) = block_on(w.engine.set_prepared(&w.slug, vec![own(); MAX_OWN])).unwrap();
    assert_eq!(added.len(), MAX_OWN);
    let err = block_on(w.engine.set_prepared(&w.slug, vec![own()])).unwrap_err();
    assert!(err.to_string().contains("at most"), "{err}");
}

#[test]
fn an_id_is_named_once_a_batch_whatever_its_kind() {
    let w = with_plugins();
    // In the current form, so the rewrite of old rows has nothing to write.
    let plan = json!({ "places": ["start"], "title": "t", "prompt": "p", "syntax": "jinja" });
    block_on(
        w.engine
            .set_prepared(&w.slug, vec![edit(None, plan.clone())]),
    )
    .unwrap();
    let commits = w.store.commits();
    for (id, preset) in [
        ("place:start", json!({ "wandHidden": true })),
        ("own.1", plan),
    ] {
        let twice = vec![edit(Some(id), preset.clone()), edit(Some(id), preset)];
        let err = block_on(w.engine.set_prepared(&w.slug, twice)).unwrap_err();
        assert!(
            matches!(&err, EngineError::Invalid(m) if m.starts_with("presets[1]") && m.contains("twice")),
            "{id}: {err}"
        );
    }
    assert_eq!(w.store.commits(), commits, "nothing was written");
}
