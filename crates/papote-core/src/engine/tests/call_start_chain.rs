//! `papote.call_agent` mode `start`: a conversation only prepared is not the caller's to control,
//! and a chain of starts stops at the depth limit.

use super::call_agent::call;
use super::call_start::{conv_of, start_call, started, world};
use super::confirm_notify::result_of;
use crate::conversation::PreparedBy;
use crate::fakes::block_on;
use crate::ids::ConversationId;
use crate::store::{ChangeSet, Store};
use serde_json::json;

#[test]
fn a_conversation_only_prepared_is_not_the_callers_to_control() {
    let (w, _) = world("assistant", "never");
    w.provider.push_tool_call(
        "n1",
        "papote__call_agent",
        call("helper", "Draft the docs.", "new"),
    );
    w.provider.push_text("Prepared it.");
    w.send("Prepare the docs.");
    let prepared = block_on(w.store.conversations(&w.slug))
        .unwrap()
        .into_iter()
        .find(|c| c.prepared_by.is_some())
        .expect("a prepared conversation");
    assert!(prepared.prepared_by.as_ref().is_some_and(|by| !by.started));

    w.provider.push_tool_call(
        "w1",
        "papote__wait_conversation",
        json!({ "conversation": prepared.id.to_string() }),
    );
    w.provider.push_text("Waited.");
    w.send("Wait for it.");
    let (text, is_error) = result_of(&w, "w1");
    assert!(is_error && text.contains("you did not start"), "{text}");
}

#[test]
fn a_chain_of_starts_stops_at_the_depth_limit() {
    let (w, starter) = world("assistant", "never");
    // The conversation is the third started down a chain: parent, grandparent, great-grandparent.
    let mut up: Option<ConversationId> = None;
    let mut chain = Vec::new();
    for _ in 0..3 {
        let mut c = block_on(
            w.engine
                .create_conversation(Some(&w.slug), &Default::default()),
        )
        .unwrap();
        c.prepared_by = up.take().map(|conversation| PreparedBy {
            conversation,
            agent: "assistant".into(),
            shared_folder: false,
            started: true,
        });
        up = Some(c.id.clone());
        chain.push(c);
    }
    let mut me = conv_of(&w, &w.conv);
    me.prepared_by = Some(PreparedBy {
        conversation: up.unwrap(),
        agent: "assistant".into(),
        shared_folder: false,
        started: true,
    });
    chain.push(me);
    block_on(w.store.commit(ChangeSet {
        conversations: chain,
        ..Default::default()
    }))
    .unwrap();

    start_call(&w, "t1", "One more.");
    w.provider.push_text("Refused.");
    w.send("Start one more.");
    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error && text.starts_with("too deep"), "{text}");
    assert_eq!(started(&w).len(), 3, "nothing more was started");
    assert!(
        starter
            .turns()
            .iter()
            .all(|t| w.turn(t).conversation_id != w.conv)
    );
}
