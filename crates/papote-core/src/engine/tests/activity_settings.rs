//! The Activity log's retention through `settings.set`: defaults, ranges, all-or-nothing, and
//! workspaces saved before the settings existed.

use super::world;
use crate::conversation::{SettingsPatch, Workspace, WorkspaceSettings};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::store::Store;
use serde_json::json;

fn retention(days: Option<u32>, entries: Option<u32>) -> SettingsPatch {
    SettingsPatch {
        activity_keep_days: days,
        activity_max_entries: entries,
        ..Default::default()
    }
}

#[test]
fn the_defaults_are_thirty_days_and_ten_thousand_entries() {
    let s = WorkspaceSettings::default();
    assert_eq!((s.activity_keep_days, s.activity_max_entries), (30, 10_000));
    // A workspace saved before these settings existed loads the defaults.
    let old = json!({
        "slug": "dev",
        "name": "Dev",
        "settings": { "maxStepsPerTurn": 7, "maxCostPerTurn": 2.0 }
    });
    let ws: Workspace = serde_json::from_value(old).unwrap();
    assert_eq!(ws.settings.max_steps_per_turn, 7);
    assert_eq!(ws.settings.activity_keep_days, 30);
    assert_eq!(ws.settings.activity_max_entries, 10_000);
    // On the wire, camelCase beside the caps.
    let out = serde_json::to_value(&ws.settings).unwrap();
    assert_eq!(out["activityKeepDays"], 30);
    assert_eq!(out["activityMaxEntries"], 10_000);
}

#[test]
fn retention_is_saved_and_returned() {
    let w = world();
    let s = block_on(
        w.engine
            .set_settings(&w.slug, &retention(Some(7), Some(2_000))),
    )
    .unwrap();
    assert_eq!((s.activity_keep_days, s.activity_max_entries), (7, 2_000));
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings, s);
    // The bounds themselves are allowed.
    block_on(
        w.engine
            .set_settings(&w.slug, &retention(Some(1), Some(1_000))),
    )
    .unwrap();
    block_on(
        w.engine
            .set_settings(&w.slug, &retention(Some(3_650), Some(1_000_000))),
    )
    .unwrap();
}

#[test]
fn out_of_range_retention_is_refused_and_changes_nothing() {
    let w = world();
    for bad in [
        retention(Some(0), None),
        retention(Some(3_651), None),
        retention(None, Some(999)),
        retention(None, Some(1_000_001)),
        // One good field beside a bad one: nothing changes.
        retention(Some(5), Some(0)),
    ] {
        let err = block_on(w.engine.set_settings(&w.slug, &bad)).unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)), "{err:?}");
    }
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings.activity_keep_days, 30);
    assert_eq!(ws.settings.activity_max_entries, 10_000);
}

#[test]
fn the_patch_reads_the_retention_keys() {
    let p: SettingsPatch =
        serde_json::from_value(json!({ "activityKeepDays": 3, "activityMaxEntries": 5000 }))
            .unwrap();
    assert_eq!(p, retention(Some(3), Some(5_000)));
    assert_eq!(
        serde_json::to_value(&p).unwrap(),
        json!({ "activityKeepDays": 3, "activityMaxEntries": 5000 })
    );
    assert!(serde_json::from_value::<SettingsPatch>(json!({ "activityKeepDays": -1 })).is_err());
}
