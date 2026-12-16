//! The person's whole tag list on a conversation (`conversation.setTags`), through
//! [`crate::engine::Engine::set_conversation_tags`]: saved and published at once, or handed to
//! the loop driving a turn there.

use super::world;
use crate::conversation::Conversation;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::ids::{ConversationId, RunId};
use crate::plugin::conversation_tags::{PluginConversations, TagChange};
use crate::plugin::names::PluginId;
use crate::store::Store;
use crate::view::{PatchOp, Topic};
use serde_json::json;

fn tags(list: &[&str]) -> Vec<String> {
    list.iter().map(|t| (*t).to_owned()).collect()
}

fn saved(w: &super::World, id: &ConversationId) -> Vec<String> {
    block_on(w.store.conversation(id)).unwrap().unwrap().tags
}

/// The tags published for `id` on `topic`'s list, in order.
fn listed(w: &super::World, topic: &Topic, id: &ConversationId) -> Vec<Vec<String>> {
    let key = id.to_string();
    w.sink
        .ops()
        .into_iter()
        .filter(|(t, _)| t == topic)
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value } if path == crate::path!["conversations", key.as_str()] => {
                serde_json::from_value::<Conversation>(value)
                    .ok()
                    .map(|c| c.tags)
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_whole_list_is_normalised_saved_and_published_on_every_list() {
    let w = world();
    let ws = Topic::Workspace(w.slug.clone());
    // What the world's setup published already.
    let before = listed(&w, &Topic::Conversations, &w.conv).len();
    let before_ws = listed(&w, &ws, &w.conv).len();
    let after = block_on(
        w.engine
            .set_conversation_tags(&w.conv, &tags(&[" Needs  Review", "BUG", "bug"])),
    );
    let want = tags(&["needs-review", "bug"]);
    assert_eq!(after, Ok(want.clone()));
    assert_eq!(saved(&w, &w.conv), want);
    assert_eq!(
        listed(&w, &Topic::Conversations, &w.conv)[before..],
        *std::slice::from_ref(&want)
    );
    assert_eq!(
        listed(&w, &ws, &w.conv)[before_ws..],
        *std::slice::from_ref(&want)
    );

    // The same list again: nothing saved, nothing published.
    let again = block_on(
        w.engine
            .set_conversation_tags(&w.conv, &tags(&["needs review", "bug"])),
    );
    assert_eq!(again, Ok(want));
    assert_eq!(listed(&w, &Topic::Conversations, &w.conv).len(), before + 1);

    // Replaced whole, `[]` included.
    let cleared = block_on(w.engine.set_conversation_tags(&w.conv, &[]));
    assert_eq!(cleared, Ok(Vec::new()));
    assert!(saved(&w, &w.conv).is_empty());
}

#[test]
fn a_bad_list_is_refused_whole_and_an_unknown_conversation_is_not_found() {
    let w = world();
    block_on(w.engine.set_conversation_tags(&w.conv, &tags(&["keep"]))).unwrap();
    let thirteen: Vec<String> = (0..13).map(|i| format!("t{i}")).collect();
    for bad in [tags(&["ok", "  "]), tags(&[&"x".repeat(33)]), thirteen] {
        let refused = block_on(w.engine.set_conversation_tags(&w.conv, &bad));
        assert!(
            matches!(refused, Err(EngineError::Invalid(_))),
            "{bad:?}: {refused:?}"
        );
    }
    assert_eq!(saved(&w, &w.conv), ["keep"]);
    let unknown = ConversationId::parse("c_00000000000000000000000099").unwrap();
    let missing = block_on(w.engine.set_conversation_tags(&unknown, &tags(&["a"])));
    assert!(
        matches!(missing, Err(EngineError::NotFound { .. })),
        "{missing:?}"
    );
}

#[test]
fn while_a_loop_drives_a_turn_the_list_is_handed_to_it_and_settled() {
    let w = world();
    block_on(
        w.engine
            .set_conversation_tags(&w.conv, &tags(&["old", "gh:keep"])),
    )
    .unwrap();
    let run = RunId::parse("r_01JD3X9A2K0000000000000000").unwrap();
    let hold = block_on(w.engine.hold_for_run(&w.conv, &run)).unwrap();
    let signals = w.engine.driving(&w.conv).unwrap().unwrap();

    let answered = block_on(
        w.engine
            .set_conversation_tags(&w.conv, &tags(&["New", "old"])),
    );
    assert_eq!(answered, Ok(tags(&["new", "old"])));
    assert_eq!(saved(&w, &w.conv), ["old", "gh:keep"], "the loop's to save");

    // A plugin's add after it is judged against the list handed over, and kept.
    let gh = PluginId::parse("gh").unwrap();
    let add: TagChange = serde_json::from_value(json!({ "add": ["x"] })).unwrap();
    let plugin = block_on(w.engine.change_tags(&w.slug, &w.conv, &gh, &add));
    assert_eq!(plugin, Ok(tags(&["new", "old", "gh:x"])));

    block_on(w.engine.settle_tags(&signals, &w.conv)).unwrap();
    let want = tags(&["new", "old", "gh:x"]);
    assert_eq!(saved(&w, &w.conv), want);
    assert_eq!(
        listed(&w, &Topic::Conversations, &w.conv).last(),
        Some(&want)
    );
    drop(hold);
}
