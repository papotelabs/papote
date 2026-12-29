//! Whether a turn is in progress where a plugin is added, and the hook told when a
//! conversation is let go: what the auto-update policy waits on (row 203 D11).

use super::{both, world};
use crate::fakes::{Script, block_on};
use crate::plugin::added::PluginGrant;
use crate::plugin::manifest::BackendKind;
use crate::plugin::names::PluginId;
use crate::plugin::permissions::Permissions;
use crate::provider::ProviderEvent;
use crate::store::Store;
use crate::time::Timestamp;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn grant(id: &str) -> PluginGrant {
    PluginGrant {
        plugin: PluginId::parse(id).unwrap(),
        version: "1.0.0".into(),
        permissions: Permissions::default(),
        program_paths: BTreeMap::new(),
        program_checks: Vec::new(),
        backend: BackendKind::Wasm,
        component_sha256: Some("00".into()),
        pins_updates: true,
        added_at: Timestamp(0),
        allowed_tools: Default::default(),
        items: Default::default(),
        power: false,
        place: None,
    }
}

#[test]
fn a_turn_counts_only_where_the_plugin_is_added_and_until_it_ends() {
    let w = world();
    let released = Arc::new(AtomicUsize::new(0));
    let count = released.clone();
    let engine = w.engine.with_release_hook(Arc::new(move || {
        count.fetch_add(1, Ordering::SeqCst);
    }));
    block_on(w.store.set_added_plugins(&w.slug, vec![grant("files")])).unwrap();
    let files = PluginId::parse("files").unwrap();
    let other = PluginId::parse("other").unwrap();
    assert!(!block_on(engine.turn_in_progress_where_added(&files)).unwrap());

    w.provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "Hal".into(),
        ))]));
    let run = block_on(engine.send(&w.conv, "Go")).unwrap();
    // Sent and not ended: in progress in `dev`, where `files` is added and `other` is not.
    assert!(block_on(engine.turn_in_progress_where_added(&files)).unwrap());
    assert!(!block_on(engine.turn_in_progress_where_added(&other)).unwrap());

    let before = released.load(Ordering::SeqCst);
    let (driven, stopped) = both(engine.drive(&run), engine.stop(&w.conv));
    driven.unwrap();
    stopped.unwrap();
    assert!(
        released.load(Ordering::SeqCst) > before,
        "the hook was told"
    );
    assert!(!block_on(engine.turn_in_progress_where_added(&files)).unwrap());
}
