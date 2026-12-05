//! The read page cap through `settings.set`: default, range, all-or-nothing, old workspaces.

use super::world;
use crate::conversation::{SettingsPatch, Workspace, WorkspaceSettings};
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::store::Store;
use serde_json::json;

fn cap(bytes: u32) -> SettingsPatch {
    SettingsPatch {
        read_page_max_bytes: Some(bytes),
        ..Default::default()
    }
}

#[test]
fn the_default_is_thirty_thousand_bytes_and_old_workspaces_load_it() {
    assert_eq!(WorkspaceSettings::default().read_page_max_bytes, 30_000);
    let old = json!({
        "slug": "dev",
        "name": "Dev",
        "settings": { "maxStepsPerTurn": 7, "maxCostPerTurn": 2.0 }
    });
    let ws: Workspace = serde_json::from_value(old).unwrap();
    assert_eq!(ws.settings.read_page_max_bytes, 30_000);
    let out = serde_json::to_value(&ws.settings).unwrap();
    assert_eq!(out["readPageMaxBytes"], 30_000);
}

#[test]
fn the_cap_is_saved_and_its_bounds_are_allowed() {
    let w = world();
    let s = block_on(w.engine.set_settings(&w.slug, &cap(12_345))).unwrap();
    assert_eq!(s.read_page_max_bytes, 12_345);
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings.read_page_max_bytes, 12_345);
    block_on(w.engine.set_settings(&w.slug, &cap(4_096))).unwrap();
    block_on(w.engine.set_settings(&w.slug, &cap(40_000))).unwrap();
}

#[test]
fn an_out_of_range_cap_is_refused_and_changes_nothing() {
    let w = world();
    for bad in [0, 4_095, 40_001, u32::MAX] {
        let err = block_on(w.engine.set_settings(&w.slug, &cap(bad))).unwrap_err();
        match err {
            EngineError::Invalid(m) => assert!(m.contains("readPageMaxBytes"), "{m}"),
            other => panic!("{other:?}"),
        }
    }
    let ws = block_on(w.store.workspace(&w.slug)).unwrap().unwrap();
    assert_eq!(ws.settings.read_page_max_bytes, 30_000);
}

#[test]
fn the_patch_reads_the_cap_key() {
    let p: SettingsPatch = serde_json::from_value(json!({ "readPageMaxBytes": 8000 })).unwrap();
    assert_eq!(p, cap(8_000));
    assert!(serde_json::from_value::<SettingsPatch>(json!({ "readPageMaxBytes": -1 })).is_err());
}
