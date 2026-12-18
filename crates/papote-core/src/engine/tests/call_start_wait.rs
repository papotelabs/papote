//! `papote.wait_conversation` on a started conversation no loop drives: it naps between its
//! looks at the store when it has a timer, and refuses when it has none.

use super::call_start::{Starter, start_call, started, world, world_with};
use super::confirm_notify::result_of;
use crate::approval_levels::MemoryLevels;
use serde_json::json;
use std::sync::Arc;

#[test]
fn a_wait_on_a_conversation_nothing_drives_naps_between_looks() {
    let levels = Arc::new(MemoryLevels::default());
    let (w, starter) = world_with("assistant", "never", levels, Starter::napping());
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    w.send("Get the docs built in the background.");
    let child = started(&w).pop().unwrap().id;

    w.provider.push_tool_call(
        "w1",
        "papote__wait_conversation",
        json!({ "conversation": child.to_string(), "timeoutSeconds": 1 }),
    );
    w.provider.push_text("Waited.");
    w.send("Wait for it.");

    let (text, is_error) = result_of(&w, "w1");
    assert!(!is_error && text.starts_with("Timed out"), "{text}");
    assert!(
        starter.naps() >= 3,
        "it looked again only after a nap: {}",
        starter.naps()
    );
}

#[test]
fn a_wait_with_no_timer_on_a_conversation_nothing_drives_is_refused() {
    let (w, _) = world("assistant", "never");
    start_call(&w, "t1", "Build the docs.");
    w.provider.push_text("Started it.");
    w.send("Get the docs built in the background.");
    let child = started(&w).pop().unwrap().id;

    w.provider.push_tool_call(
        "w1",
        "papote__wait_conversation",
        json!({ "conversation": child.to_string() }),
    );
    w.provider.push_text("Waited.");
    w.send("Wait for it.");

    let (text, is_error) = result_of(&w, "w1");
    assert!(is_error && text.contains("nothing drives it"), "{text}");
}
