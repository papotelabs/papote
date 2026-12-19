//! `papote.rename` naming a conversation the caller started: saved and published, or handed
//! to the loop that runs a turn there; refused for another workspace's, an unknown id, outside
//! any workspace, a bad title and a conversation the caller did not start; its own id renames
//! the calling conversation as before.

use super::tag_other::{
    child, new_conversation, other_workspace, prepared_by, result_in, saved, seed,
};
use super::world;
use crate::fakes::block_on;
use crate::ids::RunId;
use crate::view::{PatchOp, Topic};
use serde_json::json;

#[test]
fn rename_names_a_conversation_the_caller_started_and_publishes_it() {
    let w = world();
    let other = child(&w, "Old title", &["bug"]);
    w.provider.push_tool_call(
        "t1",
        "papote__rename",
        json!({ "conversation": other.to_string(), "title": "Fix the runner" }),
    );
    // Its own id is the calling conversation, as with no `conversation`.
    w.provider.push_tool_call(
        "t2",
        "papote__rename",
        json!({ "conversation": w.conv.to_string(), "title": "Mine" }),
    );
    w.provider
        .push_tool_call("t3", "papote__rename", json!({ "title": "Mine again" }));
    w.provider.push_text("Renamed.");
    w.send("Rename the other one.");

    assert_eq!(
        result_in(&w, &w.conv, "t1"),
        (format!("{other}: Title is now: Fix the runner."), false)
    );
    let conv = saved(&w, &other);
    assert_eq!(
        (conv.title.as_str(), conv.tags.as_slice()),
        ("Fix the runner", ["bug".to_owned()].as_slice())
    );
    let key = other.to_string();
    let published = w.sink.ops().into_iter().any(|(t, op)| {
        t == Topic::Workspace(w.slug.clone())
            && matches!(op, PatchOp::Set { path, .. }
                if path == crate::path!["conversations", key.as_str()])
    });
    assert!(published, "published on the workspace's list");
    assert_eq!(
        result_in(&w, &w.conv, "t2"),
        ("Title is now: Mine.".into(), false)
    );
    assert_eq!(w.conversation().title, "Mine again");
}

#[test]
fn rename_refuses_other_workspaces_unknown_ids_and_bad_titles() {
    let w = world();
    let elsewhere = new_conversation(&w, Some(&other_workspace(&w)));
    let outside = new_conversation(&w, None);
    seed(&w, &elsewhere, "Kept", &[]);
    seed(&w, &outside, "Kept", &[]);
    let unknown = "c_01JD3X9A2KZZZZZZZZZZZZZZZZ";
    let calls = [
        ("t1", elsewhere.to_string(), "New"),
        ("t2", outside.to_string(), "New"),
        ("t3", unknown.to_owned(), "New"),
    ];
    for (call, id, title) in &calls {
        w.provider.push_tool_call(
            call,
            "papote__rename",
            json!({ "conversation": id, "title": title }),
        );
    }
    w.provider.push_tool_call(
        "t4",
        "papote__rename",
        json!({ "conversation": "not-an-id", "title": "New" }),
    );
    let me = w.conv.to_string();
    w.provider.push_tool_call(
        "t5",
        "papote__rename",
        json!({ "conversation": me, "title": "\"Quoted\"" }),
    );
    w.provider.push_text("Refused.");
    w.send("Rename them.");

    for (call, id, _) in &calls {
        let (text, is_error) = result_in(&w, &w.conv, call);
        assert!(is_error, "{call}: {text}");
        assert!(
            text.starts_with(&format!(
                "unknown conversation {id}: this workspace has none"
            )),
            "{call}: {text}"
        );
    }
    let (text, is_error) = result_in(&w, &w.conv, "t4");
    assert!(
        is_error && text.contains("conversation id (c_...)"),
        "{text}"
    );
    let (text, is_error) = result_in(&w, &w.conv, "t5");
    assert!(is_error && text.contains("not be quoted"), "{text}");
    assert_eq!(saved(&w, &elsewhere).title, "Kept");
    assert_eq!(saved(&w, &outside).title, "Kept");
}

#[test]
fn rename_refuses_a_conversation_the_caller_did_not_start_and_points_to_edit_conversation() {
    let w = world();
    let unrelated = new_conversation(&w, Some(&w.slug));
    let theirs = new_conversation(&w, Some(&w.slug));
    seed(&w, &unrelated, "Kept", &[]);
    seed(&w, &theirs, "Kept", &[]);
    prepared_by(&w, &theirs, &unrelated);
    for (call, id) in [("t1", &unrelated), ("t2", &theirs)] {
        w.provider.push_tool_call(
            call,
            "papote__rename",
            json!({ "conversation": id.to_string(), "title": "New" }),
        );
    }
    w.provider.push_text("Refused.");
    w.send("Rename them.");

    for call in ["t1", "t2"] {
        let (text, is_error) = result_in(&w, &w.conv, call);
        assert!(is_error, "{call}: {text}");
        assert!(
            text.contains("papote.edit_conversation") && text.contains("papote.request_tool"),
            "{call}: {text}"
        );
    }
    assert_eq!(saved(&w, &unrelated).title, "Kept");
    assert_eq!(saved(&w, &theirs).title, "Kept");
}

#[test]
fn outside_any_workspace_only_itself_is_renamed() {
    let w = world();
    let home = new_conversation(&w, None);
    w.provider.push_tool_call(
        "t1",
        "papote__rename",
        json!({ "conversation": w.conv.to_string(), "title": "Elsewhere" }),
    );
    w.provider
        .push_tool_call("t2", "papote__rename", json!({ "title": "Home" }));
    w.provider.push_text("Done.");
    let run = block_on(w.engine.send(&home, "Rename.")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    let (text, is_error) = result_in(&w, &home, "t1");
    assert!(is_error && text.contains("outside any workspace"), "{text}");
    assert_eq!(
        result_in(&w, &home, "t2"),
        ("Title is now: Home.".into(), false)
    );
    assert_ne!(w.conversation().title, "Elsewhere");
}

#[test]
fn a_conversation_running_a_turn_gets_the_title_from_its_loop() {
    let w = world();
    let busy = child(&w, "Old title", &[]);
    let run = RunId::parse("r_01JD3X9A2K0000000000000000").unwrap();
    let hold = block_on(w.engine.hold_for_run(&busy, &run)).unwrap();
    let signals = w.engine.driving(&busy).unwrap().unwrap();
    w.provider.push_tool_call(
        "t1",
        "papote__rename",
        json!({ "conversation": busy.to_string(), "title": "New title" }),
    );
    w.provider.push_text("Renamed.");
    w.send("Rename the busy one.");

    assert_eq!(
        result_in(&w, &w.conv, "t1"),
        (format!("{busy}: Title is now: New title."), false)
    );
    assert_eq!(saved(&w, &busy).title, "Old title", "the loop's to save");
    block_on(w.engine.settle_title(&signals, &busy)).unwrap();
    assert_eq!(saved(&w, &busy).title, "New title");
    drop(hold);
}
