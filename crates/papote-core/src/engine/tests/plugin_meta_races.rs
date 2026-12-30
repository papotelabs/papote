//! A plugin's change of its items on a conversation against what happens meanwhile: a header
//! published while it saves, a deletion while it saves, and its save landing after its request
//! was dropped.

use super::plugin_meta::{git, item, listed, saved, set};
use super::read_gate::gated_world;
use super::send_message_wait_reads::dropped_during_the_save;
use super::{World, both};
use crate::conversation_meta::{MetaItem, MetaRefusal};
use crate::fakes::block_on;
use crate::view::{PatchOp, Topic};
use futures_util::FutureExt;
use serde_json::Value;
use std::pin::pin;

async fn change(w: &World, state: &str) -> Result<Vec<MetaItem>, MetaRefusal> {
    w.engine
        .plugin_change_meta(&w.slug, &w.conv, &git(), &set("pr:o/r#7", state), false)
        .await
}

/// The world's conversation as the workspace's list shows it once every patch published there
/// is applied to `start`: a header replaces it, its items alone replace its `meta`, and `null`
/// is the conversation gone.
fn shown_in_list(w: &World, start: Value) -> Value {
    let key = w.conv.to_string();
    let header = crate::path!["conversations", key.as_str()];
    let items = crate::path!["conversations", key.as_str(), "meta"];
    let mut entry = start;
    for (topic, op) in w.sink.ops() {
        let PatchOp::Set { path, value } = op else {
            continue;
        };
        if topic != Topic::Workspace(w.slug.clone()) {
            continue;
        }
        if path == header {
            entry = value;
        } else if path == items {
            let Value::Object(fields) = &mut entry else {
                panic!("items patched into an entry that is gone: {entry}");
            };
            fields.insert("meta".into(), value);
        }
    }
    entry
}

fn start(w: &World) -> Value {
    serde_json::to_value(saved(w, &w.conv)).unwrap()
}

#[test]
fn a_change_publishes_its_items_alone_never_the_header_it_read_before_a_newer_one() {
    let (w, gate) = gated_world();
    let start = start(&w);
    let mut newer = saved(&w, &w.conv);
    newer.title = "Renamed meanwhile".into();
    gate.watch_meta(false);
    // While the change saves, the loop publishes a newer header (its turn's end).
    let meanwhile = async {
        gate.before.reached.wait().await;
        w.engine.publish_conversation(&newer);
        gate.before.release.raise();
        gate.after.reached.wait().await;
        gate.after.release.raise();
    };
    let (answer, ()) = both(change(&w, "open"), meanwhile);
    assert_eq!(answer.map(|i| i.len()), Ok(1));
    let shown = shown_in_list(&w, start);
    assert_eq!(shown["title"], "Renamed meanwhile");
    let items: Vec<MetaItem> = serde_json::from_value(shown["meta"].clone()).unwrap();
    assert_eq!(items, [item(&git(), "pr:o/r#7", "open")]);
}

#[test]
fn a_deletion_during_a_change_stays_the_lists_last_word() {
    let (w, gate) = gated_world();
    let start = start(&w);
    gate.watch_meta(false);
    let delete = async {
        gate.before.reached.wait().await;
        let mut deleting = pin!(w.engine.delete(&w.conv));
        // Polled once while the change saves: it waits for the change rather than publishing
        // its `null` before the change publishes.
        let early = deleting.as_mut().now_or_never();
        gate.before.release.raise();
        gate.after.reached.wait().await;
        gate.after.release.raise();
        match early {
            Some(done) => done,
            None => deleting.await,
        }
    };
    let (answer, deleted) = both(change(&w, "open"), delete);
    assert_eq!(answer.map(|i| i.len()), Ok(1));
    deleted.unwrap();
    assert_eq!(shown_in_list(&w, start), Value::Null);
}

#[test]
fn a_retry_after_a_dropped_save_that_landed_shows_what_was_saved() {
    let (w, gate) = gated_world();
    block_on(change(&w, "open")).unwrap();
    // The plugin stops while its replacement saves; the save lands all the same.
    gate.watch_meta(true);
    dropped_during_the_save(change(&w, "merged"), &gate);
    block_on(gate.land());
    let merged = vec![item(&git(), "pr:o/r#7", "merged")];
    assert_eq!(saved(&w, &w.conv).meta, merged);
    // Its retry has nothing to save, but what is shown catches up with the store.
    let commits = w.store.commits();
    block_on(change(&w, "merged")).unwrap();
    assert_eq!(w.store.commits(), commits);
    assert_eq!(listed(&w, &w.conv).last(), Some(&merged));
    assert!(
        w.engine.overlay_meta(&saved(&w, &w.conv)).is_none(),
        "the loop's headers carry what was saved"
    );
    // Once both agree, the same change again saves and publishes nothing.
    let published = w.sink.ops().len();
    block_on(change(&w, "merged")).unwrap();
    assert_eq!(w.sink.ops().len(), published);
    assert_eq!(w.store.commits(), commits);
}
