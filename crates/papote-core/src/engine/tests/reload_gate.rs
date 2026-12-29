//! `papote.reload_plugin_source` is judged as `tool:papote.reload_plugin_source` at the size the
//! Risk sizes table gives it (small as shipped), raised to large when the source holds a plugin
//! with a native backend, read from its `plugin.json` now: a sandboxed reload runs with no card
//! on *Ask for shells* and *Only most important*; a native one asks on every level that asks,
//! *Only most important* included, and runs with no card on *Never ask*.

use super::World;
use super::add_plugin_source_world::*;
use crate::choice::ApprovalMode;
use crate::plugin::folder_sources::FakeFolderSources;
use serde_json::json;
use std::sync::Arc;

/// The workspace's own `.papote/plugin`, the source `mine`, holding a native backend or not.
fn own_source(native: bool, approval_mode: ApprovalMode) -> (World, Arc<FakeFolderSources>) {
    let fake = Arc::new(FakeFolderSources::new());
    let mut w = site_world(&fake);
    // Papote's levels as shipped, not the tests' default that allows the core tools.
    w.engine = w
        .restarted()
        .with_folder_sources(fake.clone())
        .with_plugin_offers(fake.clone())
        .with_levels(Arc::new(crate::approval_levels::MemoryLevels::default()));
    let mut m = json!({ "id": "site-tools", "name": "Site tools", "description": "A test plugin.",
        "version": "0.1.0", "api": 1 });
    if native {
        m["power"] = json!(true);
        m["backend"] = json!({ "kind": "native", "run": ["./run"] });
    }
    fake.folder(own_plugin(), Some(&m.to_string()));
    fake.source(local("mine", &own_plugin()));
    mode(&w, approval_mode);
    (w, fake)
}

#[test]
fn a_sandboxed_reload_runs_with_no_card_where_small_tools_go_through() {
    for level in [
        ApprovalMode::AskLarge,
        ApprovalMode::ImportantOnly,
        ApprovalMode::Never,
    ] {
        let (w, fake) = own_source(false, level.clone());
        call(&w, "toolu_1", RELOAD, json!({}));
        assert_eq!(confirmations(&w), 0, "{level:?}: {:?}", w.cards());
        assert_eq!(fake.reloads(), vec!["mine".to_owned()], "{level:?}");
    }
}

#[test]
fn a_native_reload_asks_on_every_level_that_asks() {
    for level in [ApprovalMode::AskLarge, ApprovalMode::ImportantOnly] {
        let (w, fake) = own_source(true, level.clone());
        call(&w, "toolu_1", RELOAD, json!({}));
        assert_eq!(confirmations(&w), 1, "{level:?}");
        assert!(fake.reloads().is_empty(), "{level:?}: held on its card");
    }
    let (w, fake) = own_source(true, ApprovalMode::Never);
    call(&w, "toolu_1", RELOAD, json!({}));
    assert_eq!(confirmations(&w), 0, "{:?}", w.cards());
    assert_eq!(fake.reloads(), vec!["mine".to_owned()]);
}
