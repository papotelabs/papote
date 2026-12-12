//! One change of a workspace's record or presets at a time: two windows saving at once each
//! keep their change, and the cap of own presets holds. The store pauses each read once, so
//! the two changes would interleave between their read and their write.

use super::{both, world};
use crate::conversation::SettingsPatch;
use crate::fakes::block_on;
use crate::presets::{MAX_OWN, PresetEdit};
use crate::store::Store;
use crate::view::{PatchOp, Topic};
use serde_json::{Value, json};

#[test]
fn a_rename_and_a_settings_change_at_once_both_stand() {
    let w = world();
    w.store.pause_reads(true);
    let patch = SettingsPatch {
        max_steps_per_turn: Some(7),
        ..Default::default()
    };
    let (renamed, set) = both(
        w.engine.rename_workspace(&w.slug, "Renamed"),
        w.engine.set_settings(&w.slug, &patch),
    );
    renamed.unwrap();
    set.unwrap();
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.name, "Renamed");
    assert_eq!(ws.settings.max_steps_per_turn, 7);
}

#[test]
fn a_deletion_during_a_settings_change_is_never_published_over() {
    let w = world();
    w.store.pause_reads(true);
    let patch = SettingsPatch {
        max_steps_per_turn: Some(7),
        ..Default::default()
    };
    let (set, deleted) = both(
        w.engine.set_settings(&w.slug, &patch),
        w.engine.delete_workspace(&w.slug, false),
    );
    set.unwrap();
    deleted.unwrap();
    let listed: Vec<Value> = w
        .sink
        .ops()
        .into_iter()
        .filter(|(t, _)| *t == Topic::Workspaces)
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value }
                if json!(path) == json!(["workspaces", w.slug.to_string()]) =>
            {
                Some(value)
            }
            _ => None,
        })
        .collect();
    assert_eq!(listed.last(), Some(&Value::Null), "{listed:?}");
}

#[test]
fn two_adds_at_once_cannot_pass_the_cap_of_own_presets() {
    let w = world();
    w.plugins.set_snapshot(crate::presets::tests::plugins());
    let own = || PresetEdit {
        id: None,
        preset: serde_json::from_value(json!({ "place": "start", "title": "t", "prompt": "p" }))
            .unwrap(),
    };
    block_on(w.engine.set_prepared(&w.slug, vec![own(); MAX_OWN - 1])).unwrap();
    w.store.pause_reads(true);
    let (a, b) = both(
        w.engine.set_prepared(&w.slug, vec![own()]),
        w.engine.set_prepared(&w.slug, vec![own()]),
    );
    assert!(a.is_ok(), "{a:?}");
    let err = b.unwrap_err();
    assert!(err.to_string().contains("at most"), "{err}");
    let saved = block_on(w.store.prepared_presets(&w.slug)).unwrap();
    let kept = saved.keys().filter(|id| id.own_number().is_some()).count();
    assert_eq!(kept, MAX_OWN);
}
