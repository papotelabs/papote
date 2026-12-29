//! The engine's own long work shows in the status bar's tray while it runs, and is gone after:
//! a compaction, which the person may have left the conversation of.

use super::world;
use crate::background::BackgroundRegistry;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::view::{PatchOp, Topic};
use serde_json::Value;

/// What was published on the topic `background` so far: each op's value.
fn published(w: &super::World) -> Vec<Value> {
    let ops = w.sink.ops().into_iter();
    ops.filter(|(topic, _)| *topic == Topic::Background)
        .map(|(_, op)| match op {
            PatchOp::Set { value, .. } => value,
            PatchOp::Append { .. } => panic!("the tray is only ever set"),
        })
        .collect()
}

#[test]
fn a_compaction_shows_while_it_runs_and_is_gone_once_it_ended() {
    let mut w = world();
    w.provider.push_text("One.");
    w.send("First question");
    let registry = BackgroundRegistry::new(w.clock.clone(), w.ids.clone(), w.sink.clone());
    w.engine = w.restarted().with_background(registry.clone());
    let title = w.conversation().title;

    w.provider.push_text("A summary.");
    block_on(w.engine.compact(&w.conv, None)).unwrap();
    let shown = published(&w);
    assert_eq!(shown.len(), 2, "begun, then ended: {shown:?}");
    assert_eq!(shown[0]["label"], "Compacting a conversation");
    assert_eq!(shown[0]["detail"], title.as_str());
    assert_eq!(shown[0]["workspace"], w.slug.as_str());
    assert_eq!(shown[0]["source"]["part"], "core");
    assert_eq!(shown[1], Value::Null);
    assert!(registry.snapshot().slots.iter().all(Option::is_none));

    // One refused before any work shows nothing.
    let refused = block_on(w.engine.compact(&w.conv, None));
    assert!(
        matches!(refused, Err(EngineError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(published(&w).len(), 2);
}

#[test]
fn a_compaction_that_fails_leaves_nothing_in_the_tray() {
    let mut w = world();
    w.provider.push_text("One.");
    w.send("First question");
    let registry = BackgroundRegistry::new(w.clock.clone(), w.ids.clone(), w.sink.clone());
    w.engine = w.restarted().with_background(registry.clone());
    // No summary is scripted: the model call fails.
    assert!(block_on(w.engine.compact(&w.conv, None)).is_err());
    let shown = published(&w);
    assert_eq!(shown.len(), 2, "{shown:?}");
    assert_eq!(shown[1], Value::Null);
    assert!(registry.snapshot().slots.iter().all(Option::is_none));
}
