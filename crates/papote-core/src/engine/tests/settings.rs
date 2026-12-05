//! The workspace's folder through `settings.set`: set, kept, cleared, published, and given to
//! the plugin host only when it changes.

use super::world;
use crate::conversation::SettingsPatch;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::path;
use crate::store::Store;
use crate::view::{PatchOp, Topic};
use serde_json::json;
use std::path::PathBuf;

fn folder(f: Option<&str>) -> SettingsPatch {
    SettingsPatch {
        folder: Some(f.map(str::to_owned)),
        ..Default::default()
    }
}

#[test]
fn a_folder_is_saved_published_and_given_to_the_host() {
    let w = world();
    let dir = if cfg!(windows) {
        r"C:\work\dev"
    } else {
        "/work/dev"
    };
    block_on(w.engine.set_settings(&w.slug, &folder(Some(dir)))).unwrap();

    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.folder.as_deref(), Some(dir));
    let published = PatchOp::set(path!["workspace", "folder"], &Some(dir));
    assert!(
        w.sink
            .ops()
            .contains(&(Topic::Workspace(w.slug.clone()), published))
    );
    assert_eq!(
        w.plugins.folders(),
        vec![(w.slug.clone(), Some(PathBuf::from(dir)))]
    );

    // Setting it again, or patching only a cap, changes nothing for the host.
    block_on(w.engine.set_settings(&w.slug, &folder(Some(dir)))).unwrap();
    let cap = SettingsPatch {
        max_steps_per_turn: Some(3),
        ..Default::default()
    };
    block_on(w.engine.set_settings(&w.slug, &cap)).unwrap();
    assert_eq!(w.plugins.folders().len(), 1);
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(
        ws.folder.as_deref(),
        Some(dir),
        "kept by a patch without it"
    );

    // `null` clears it.
    block_on(w.engine.set_settings(&w.slug, &folder(None))).unwrap();
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.folder, None);
    assert_eq!(w.plugins.folders()[1], (w.slug.clone(), None));
}

#[test]
fn a_blank_folder_is_refused_and_changes_nothing() {
    let w = world();
    let patch = SettingsPatch {
        max_steps_per_turn: Some(7),
        folder: Some(Some("  ".into())),
        ..Default::default()
    };
    let err = block_on(w.engine.set_settings(&w.slug, &patch)).unwrap_err();
    assert!(matches!(err, EngineError::Invalid(_)), "{err:?}");
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_ne!(ws.settings.max_steps_per_turn, 7);
    assert!(w.plugins.folders().is_empty());
}

#[test]
fn the_patch_tells_absent_from_null() {
    let keep: SettingsPatch = serde_json::from_value(json!({})).unwrap();
    assert_eq!(keep.folder, None);
    let clear: SettingsPatch = serde_json::from_value(json!({ "folder": null })).unwrap();
    assert_eq!(clear.folder, Some(None));
    let set: SettingsPatch = serde_json::from_value(json!({ "folder": "/w" })).unwrap();
    assert_eq!(set.folder, Some(Some("/w".into())));
    assert!(serde_json::from_value::<SettingsPatch>(json!({ "folder": 3 })).is_err());
}

#[test]
fn a_workspace_saved_before_the_folder_loads_without_one() {
    let old = json!({
        "slug": "dev",
        "name": "Dev",
        "settings": { "maxStepsPerTurn": 100, "maxCostPerTurn": 5.0 }
    });
    let ws: crate::conversation::Workspace = serde_json::from_value(old).unwrap();
    assert_eq!(ws.folder, None);
}

#[test]
fn the_patch_refuses_unknown_fields_and_round_trips() {
    assert!(serde_json::from_value::<SettingsPatch>(json!({ "foldr": "/w" })).is_err());
    let full = json!({ "maxStepsPerTurn": 3, "maxCostPerTurn": 1.5, "folder": null });
    let patch: SettingsPatch = serde_json::from_value(full.clone()).unwrap();
    assert_eq!(patch.max_steps_per_turn, Some(3));
    assert_eq!(serde_json::to_value(&patch).unwrap(), full);
    // Absent stays absent on the way out.
    let keep = SettingsPatch::default();
    assert_eq!(serde_json::to_value(&keep).unwrap(), json!({}));
}

#[test]
fn the_idle_stop_is_checked_saved_and_given_to_the_host() {
    use std::time::Duration;
    let w = world();
    let idle = |m| SettingsPatch {
        plugin_idle_minutes: Some(m),
        ..Default::default()
    };
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings.plugin_idle_minutes, 10, "the default");
    assert_eq!(
        ws.settings.plugin_idle_stop(),
        Some(Duration::from_secs(600))
    );

    block_on(w.engine.set_settings(&w.slug, &idle(3))).unwrap();
    block_on(w.engine.set_settings(&w.slug, &idle(0))).unwrap();
    assert_eq!(
        w.plugins.idle_stops(),
        [
            (w.slug.clone(), Some(Duration::from_secs(180))),
            (w.slug.clone(), None),
        ],
        "0 is never"
    );
    let err = block_on(w.engine.set_settings(&w.slug, &idle(1_441))).unwrap_err();
    assert!(matches!(&err, EngineError::Invalid(m) if m.contains("pluginIdleMinutes")));
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(
        ws.settings.plugin_idle_minutes, 0,
        "a refused value changes nothing"
    );

    // A patch without it tells the host nothing; an old row reads the default.
    block_on(w.engine.set_settings(&w.slug, &folder(None))).unwrap();
    assert_eq!(w.plugins.idle_stops().len(), 2);
    let old: crate::conversation::WorkspaceSettings =
        serde_json::from_value(json!({ "maxStepsPerTurn": 1, "maxCostPerTurn": 1.0 })).unwrap();
    assert_eq!(old.plugin_idle_minutes, 10);
}
