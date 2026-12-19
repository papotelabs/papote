//! `papote.list_conversations`, and `papote.tag` naming a conversation the caller started:
//! tagged by id, saved and published on the workspace's list; refused for another workspace's,
//! an unknown id, outside any workspace, and a conversation the caller did not start (with a
//! pointer to `papote.edit_conversation`).

use super::{World, world};
use crate::conversation::{Conversation, PreparedBy, Workspace, WorkspaceSettings};
use crate::fakes::block_on;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::message::{Block, Role};
use crate::store::{ChangeSet, Store};
use crate::view::{PatchOp, Topic};
use serde_json::{Value, json};

pub(super) fn new_conversation(w: &World, ws: Option<&WorkspaceSlug>) -> ConversationId {
    block_on(w.engine.create_conversation(ws, &Default::default()))
        .unwrap()
        .id
}

pub(super) fn saved(w: &World, id: &ConversationId) -> Conversation {
    block_on(w.store.conversation(id)).unwrap().unwrap()
}

/// Gives conversation `id` the title `title` and the tags `tags`, as saved.
pub(super) fn seed(w: &World, id: &ConversationId, title: &str, tags: &[&str]) {
    let mut conv = saved(w, id);
    conv.title = title.to_owned();
    conv.tags = tags.iter().map(|t| (*t).to_owned()).collect();
    block_on(w.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
}

/// Marks conversation `id` as prepared by conversation `by` (`papote.call_agent`, mode `new`),
/// as saved: `by` started it.
pub(super) fn prepared_by(w: &World, id: &ConversationId, by: &ConversationId) {
    let mut conv = saved(w, id);
    conv.prepared_by = Some(PreparedBy {
        conversation: by.clone(),
        agent: "assistant".to_owned(),
        shared_folder: false,
        started: false,
    });
    block_on(w.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
}

/// A conversation of the world's workspace that the world's conversation started.
pub(super) fn child(w: &World, title: &str, tags: &[&str]) -> ConversationId {
    let id = new_conversation(w, Some(&w.slug));
    seed(w, &id, title, tags);
    prepared_by(w, &id, &w.conv);
    id
}

/// The result conversation `conv` got for its call `call`.
pub(super) fn result_in(w: &World, conv: &ConversationId, call: &str) -> (String, bool) {
    block_on(w.store.messages(conv))
        .unwrap()
        .iter()
        .filter(|m| m.role == Role::Tool)
        .flat_map(|m| m.blocks.clone())
        .find_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                content,
                is_error,
                ..
            } if tool_call_id.0 == call => Some((content, is_error)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no result for {call}"))
}

/// The tags published for `id` on the workspace's list, in order.
fn listed_tags(w: &World, id: &ConversationId) -> Vec<Vec<String>> {
    let key = id.to_string();
    w.sink
        .ops()
        .into_iter()
        .filter(|(t, _)| *t == Topic::Workspace(w.slug.clone()))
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

pub(super) fn other_workspace(w: &World) -> WorkspaceSlug {
    let slug = WorkspaceSlug::parse("other").unwrap();
    let other = Workspace {
        slug: slug.clone(),
        name: "Other".into(),
        settings: WorkspaceSettings::default(),
        folder: None,
        avatar: None,
    };
    block_on(w.store.commit(ChangeSet {
        workspaces: vec![other],
        ..Default::default()
    }))
    .unwrap();
    slug
}

fn ids(list: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(list).unwrap_or_else(|e| panic!("{e}: {list}"));
    v["conversations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["id"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn list_answers_this_workspaces_conversations_filtered_and_paged() {
    let w = world();
    let merged = new_conversation(&w, Some(&w.slug));
    w.clock.advance(10);
    let ready = new_conversation(&w, Some(&w.slug));
    w.clock.advance(10);
    let elsewhere = new_conversation(&w, Some(&other_workspace(&w)));
    let outside = new_conversation(&w, None);
    seed(&w, &merged, "Fix the runner", &["pr-merged"]);
    seed(&w, &ready, "Runner restart", &["pr-ready"]);
    seed(&w, &elsewhere, "Runner elsewhere", &["pr-ready"]);
    seed(&w, &outside, "Runner at home", &["pr-ready"]);
    let call = |id: &str, input: Value| {
        w.provider
            .push_tool_call(id, "papote__list_conversations", input);
    };
    call("t1", json!({}));
    call("t2", json!({ "tag": "PR ready" }));
    call("t3", json!({ "query": "RUNNER", "limit": 1 }));
    call("t4", json!({ "query": "runner", "limit": 1, "offset": 1 }));
    call("t5", json!({ "limit": 0 }));
    w.provider.push_text("Listed.");
    w.send("List the conversations.");

    let all = result_in(&w, &w.conv, "t1");
    assert!(!all.1, "{}", all.0);
    // This workspace's only, the caller's own marked.
    let mut listed = ids(&all.0);
    listed.sort();
    let mut want = [w.conv.to_string(), ready.to_string(), merged.to_string()];
    want.sort();
    assert_eq!(listed, want);
    assert!(all.0.contains("\"this\": true"), "{}", all.0);
    // Newest activity first.
    let runner = ids(&result_in(&w, &w.conv, "t3").0)
        .into_iter()
        .chain(ids(&result_in(&w, &w.conv, "t4").0))
        .collect::<Vec<_>>();
    assert_eq!(runner, [ready.to_string(), merged.to_string()]);
    assert_eq!(ids(&result_in(&w, &w.conv, "t2").0), [ready.to_string()]);
    let first = result_in(&w, &w.conv, "t3").0;
    assert_eq!(ids(&first), [ready.to_string()]);
    assert!(first.contains("\"next\": 1"), "{first}");
    assert_eq!(ids(&result_in(&w, &w.conv, "t4").0), [merged.to_string()]);
    assert!(result_in(&w, &w.conv, "t5").1);
}

#[test]
fn tag_names_a_conversation_the_caller_started_and_publishes_it() {
    let w = world();
    let other = child(&w, "Merge the fix", &["bug"]);
    w.provider.push_tool_call(
        "t1",
        "papote__tag",
        json!({ "conversation": other.to_string(), "add": ["PR merged"] }),
    );
    w.provider.push_tool_call(
        "t2",
        "papote__tag",
        json!({ "conversation": other.to_string(), "add": ["pr-merged"] }),
    );
    // Its own id is the calling conversation, as with no `conversation`.
    w.provider.push_tool_call(
        "t3",
        "papote__tag",
        json!({ "conversation": w.conv.to_string(), "add": ["triage"] }),
    );
    w.provider.push_text("Tagged.");
    w.send("Tag the merged one.");

    assert_eq!(
        result_in(&w, &w.conv, "t1"),
        (format!("{other}: bug, pr-merged"), false)
    );
    // Unchanged tags save nothing and still answer.
    assert_eq!(
        result_in(&w, &w.conv, "t2"),
        (format!("{other}: bug, pr-merged"), false)
    );
    assert_eq!(saved(&w, &other).tags, ["bug", "pr-merged"]);
    let want = vec!["bug".to_owned(), "pr-merged".to_owned()];
    let published = listed_tags(&w, &other);
    assert_eq!(published.last(), Some(&want), "{published:?}");
    assert_eq!(
        published.iter().filter(|t| **t == want).count(),
        1,
        "published once on the workspace's list"
    );
    assert_eq!(result_in(&w, &w.conv, "t3"), ("triage".into(), false));
    assert_eq!(w.conversation().tags, ["triage"]);
}

#[test]
fn tag_refuses_another_workspaces_conversation_and_unknown_ids() {
    let w = world();
    let elsewhere = new_conversation(&w, Some(&other_workspace(&w)));
    let outside = new_conversation(&w, None);
    let unknown = "c_01JD3X9A2KZZZZZZZZZZZZZZZZ";
    for (call, id) in [
        ("t1", elsewhere.to_string()),
        ("t2", outside.to_string()),
        ("t3", unknown.to_owned()),
        ("t4", "not-an-id".to_owned()),
    ] {
        w.provider.push_tool_call(
            call,
            "papote__tag",
            json!({ "conversation": id, "add": ["pr-ready"] }),
        );
    }
    w.provider.push_text("Refused.");
    w.send("Tag them.");

    for (call, id) in [
        ("t1", elsewhere.to_string()),
        ("t2", outside.to_string()),
        ("t3", unknown.to_owned()),
    ] {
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
    assert!(saved(&w, &elsewhere).tags.is_empty());
    assert!(saved(&w, &outside).tags.is_empty());
    assert!(w.conversation().tags.is_empty());
}

#[test]
fn tag_refuses_a_conversation_the_caller_did_not_start_and_points_to_edit_conversation() {
    let w = world();
    let unrelated = new_conversation(&w, Some(&w.slug));
    let theirs = new_conversation(&w, Some(&w.slug));
    let third = new_conversation(&w, Some(&w.slug));
    seed(&w, &unrelated, "Kept", &["a"]);
    prepared_by(&w, &theirs, &third);
    // The caller was itself started by `unrelated`: a parent is no child.
    prepared_by(&w, &w.conv, &unrelated);
    for (call, id) in [("t1", &unrelated), ("t2", &theirs), ("t3", &unrelated)] {
        w.provider.push_tool_call(
            call,
            "papote__tag",
            json!({ "conversation": id.to_string(), "add": ["pr-ready"] }),
        );
    }
    w.provider.push_text("Refused.");
    w.send("Tag them.");

    for call in ["t1", "t2", "t3"] {
        let (text, is_error) = result_in(&w, &w.conv, call);
        assert!(is_error, "{call}: {text}");
        assert!(
            text.contains("papote.edit_conversation") && text.contains("papote.request_tool"),
            "{call}: {text}"
        );
    }
    assert_eq!(saved(&w, &unrelated).tags, ["a"]);
    assert!(saved(&w, &theirs).tags.is_empty());
}

#[test]
fn outside_any_workspace_only_itself_is_tagged_and_nothing_is_listed() {
    let w = world();
    let home = new_conversation(&w, None);
    w.provider.push_tool_call(
        "t1",
        "papote__tag",
        json!({ "conversation": w.conv.to_string(), "add": ["pr-ready"] }),
    );
    w.provider
        .push_tool_call("t2", "papote__tag", json!({ "add": ["home"] }));
    w.provider
        .push_tool_call("t3", "papote__list_conversations", json!({}));
    w.provider.push_text("Done.");
    let run = block_on(w.engine.send(&home, "Tag.")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();

    let (text, is_error) = result_in(&w, &home, "t1");
    assert!(is_error && text.contains("outside any workspace"), "{text}");
    assert_eq!(result_in(&w, &home, "t2"), ("home".into(), false));
    assert!(
        result_in(&w, &home, "t3").1,
        "not offered outside a workspace"
    );
    assert!(w.conversation().tags.is_empty());
}

#[test]
fn a_conversation_running_a_turn_gets_the_tags_from_its_loop() {
    let w = world();
    let busy = child(&w, "", &[]);
    let run = crate::ids::RunId::parse("r_01JD3X9A2K0000000000000000").unwrap();
    let hold = block_on(w.engine.hold_for_run(&busy, &run)).unwrap();
    let signals = w.engine.driving(&busy).unwrap().unwrap();
    w.provider.push_tool_call(
        "t1",
        "papote__tag",
        json!({ "conversation": busy.to_string(), "add": ["pr-ready"] }),
    );
    w.provider.push_text("Tagged.");
    w.send("Tag the busy one.");

    assert_eq!(
        result_in(&w, &w.conv, "t1"),
        (format!("{busy}: pr-ready"), false)
    );
    assert!(saved(&w, &busy).tags.is_empty(), "the loop's to save");
    block_on(w.engine.settle_tags(&signals, &busy)).unwrap();
    assert_eq!(saved(&w, &busy).tags, ["pr-ready"]);
    assert_eq!(
        listed_tags(&w, &busy).last(),
        Some(&vec!["pr-ready".to_owned()])
    );
    drop(hold);
}
