//! A plugin's tags on the conversation it serves (`conversation.tags.set`) and the conversations
//! carrying one (`conversation.find`), through the engine's side of `PluginConversations`.

use super::{World, world};
use crate::conversation::Conversation;
use crate::engine::Engine;
use crate::fakes::block_on;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::plugin::conversation_tags::{PluginConversations, TagChange, TagRefusal};
use crate::plugin::fake::DuringCall;
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::names::PluginId;
use crate::provider::ToolSpec;
use crate::store::{ChangeSet, Store};
use crate::view::{PatchOp, Topic};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// What a `conversation.tags.set` was answered.
type Answered = Result<Vec<String>, TagRefusal>;

fn gh() -> PluginId {
    PluginId::parse("github-links").unwrap_or_else(|e| panic!("{e}"))
}

fn change(params: Value) -> TagChange {
    TagChange::parse(&params).unwrap_or_else(|e| panic!("{e}"))
}

/// Gives conversation `id` the tags `tags`, as saved.
fn set_tags(w: &World, id: &ConversationId, tags: &[&str]) {
    let mut conv = block_on(w.store.conversation(id)).unwrap().unwrap();
    conv.tags = tags.iter().map(|t| (*t).to_owned()).collect();
    block_on(w.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
}

fn saved(w: &World, id: &ConversationId) -> Conversation {
    block_on(w.store.conversation(id)).unwrap().unwrap()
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

#[test]
fn tags_given_during_a_plugins_call_are_saved_with_its_result_and_published() {
    let mut w = world();
    set_tags(&w, &w.conv, &["bug", "github:issue-1"]);
    let fresh = w.restarted();
    let engine = Arc::new(std::mem::replace(&mut w.engine, fresh));
    let me: Arc<OnceLock<Weak<Engine>>> = Arc::default();
    let _ = me.set(Arc::downgrade(&engine));
    let answers: Arc<Mutex<Vec<Answered>>> = Arc::default();
    let (ws, store) = (w.slug.clone(), w.store.clone());
    let (hook_answers, hook_me) = (answers.clone(), me.clone());
    // What the host does when the plugin sends `conversation.tags.set` during its call.
    w.plugins
        .set_during_call(DuringCall(Arc::new(move |conversation, _plugin, _tool| {
            let Some(engine) = hook_me.get().and_then(Weak::upgrade) else {
                return;
            };
            let asked = change(json!({ "add": ["Issue 7"], "remove": ["bug", "issue-1"] }));
            let answer = block_on(engine.change_tags(&ws, conversation, &gh(), &asked));
            // Handed to the loop: not saved while the call runs.
            let now = block_on(store.conversation(conversation)).unwrap().unwrap();
            assert_eq!(now.tags, ["bug", "github:issue-1"]);
            hook_answers.lock().unwrap().push(answer);
        })));
    w.plugins.set_tools(vec![ToolSpec {
        name: "github-links__link".into(),
        description: "Links an issue.".into(),
        input_schema: json!({ "type": "object" }),
    }]);
    w.plugins.push(Ok(ToolOutcome {
        content: "Linked.".into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }));
    w.provider
        .push_tool_call("toolu_1", "github-links__link", json!({ "issue": 7 }));
    w.provider.push_text("Linked.");
    let run = block_on(engine.send(&w.conv, "Link issue 7.")).unwrap();
    block_on(engine.drive(&run)).unwrap();

    // Only the plugin's own namespace: the person's `bug` and the `github` plugin's stay.
    let want = ["bug", "github:issue-1", "github-links:issue-7"];
    assert_eq!(
        answers.lock().unwrap().clone(),
        vec![Ok(want.map(String::from).to_vec())]
    );
    assert_eq!(saved(&w, &w.conv).tags, want);
    assert!(
        listed_tags(&w, &w.conv).iter().any(|t| t == &want),
        "published on the workspace's list"
    );
}

#[test]
fn outside_a_turn_the_change_is_saved_at_once_and_only_in_its_workspace() {
    let w = world();
    set_tags(&w, &w.conv, &["github-links:old"]);
    let asked = change(json!({ "add": ["new"], "remove": ["old"] }));
    let after = block_on(w.engine.change_tags(&w.slug, &w.conv, &gh(), &asked));
    assert_eq!(after, Ok(vec!["github-links:new".to_owned()]));
    assert_eq!(saved(&w, &w.conv).tags, ["github-links:new"]);
    assert_eq!(
        listed_tags(&w, &w.conv).last().cloned(),
        Some(vec!["github-links:new".to_owned()])
    );
    // Named in another workspace: no conversation of that workspace is calling.
    let other = WorkspaceSlug::parse("other").unwrap();
    let refused = block_on(w.engine.change_tags(&other, &w.conv, &gh(), &asked));
    assert_eq!(refused, Err(TagRefusal::NoCaller));
}

#[test]
fn an_add_past_the_cap_changes_nothing() {
    let w = world();
    let eleven: Vec<String> = (0..11).map(|i| format!("t{i}")).collect();
    let refs: Vec<&str> = eleven.iter().map(String::as_str).collect();
    set_tags(&w, &w.conv, &refs);
    let asked = change(json!({ "add": ["a", "b"] }));
    let refused = block_on(w.engine.change_tags(&w.slug, &w.conv, &gh(), &asked));
    assert_eq!(refused, Err(TagRefusal::TooMany { now: 11 }));
    assert_eq!(saved(&w, &w.conv).tags, eleven);
}

#[test]
fn a_loop_judges_against_what_is_pending_and_settles_what_its_saves_did_not_carry() {
    let w = world();
    let run = crate::ids::RunId::parse("r_01JD3X9A2K0000000000000000").unwrap();
    let hold = block_on(w.engine.hold_for_run(&w.conv, &run)).unwrap();
    let signals = w.engine.driving(&w.conv).unwrap().unwrap();
    let ten: Vec<String> = (0..10).map(|i| format!("t{i}")).collect();
    let refs: Vec<&str> = ten.iter().map(String::as_str).collect();
    set_tags(&w, &w.conv, &refs);
    let ask = |params: Value| {
        block_on(
            w.engine
                .change_tags(&w.slug, &w.conv, &gh(), &change(params)),
        )
    };
    assert_eq!(ask(json!({ "add": ["a"] })).map(|t| t.len()), Ok(11));
    assert_eq!(ask(json!({ "add": ["b"] })).map(|t| t.len()), Ok(12));
    // The two pending adds count: a third is past the cap.
    assert_eq!(
        ask(json!({ "add": ["c"] })),
        Err(TagRefusal::TooMany { now: 12 })
    );
    assert_eq!(saved(&w, &w.conv).tags, ten, "the loop's to save");
    block_on(w.engine.settle_tags(&signals, &w.conv)).unwrap();
    assert_eq!(saved(&w, &w.conv).tags.len(), 12);
    drop(hold);
}

#[test]
fn find_answers_this_workspaces_conversations_with_the_plugins_tag_newest_first() {
    let w = world();
    let second = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    let untagged = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &Default::default()),
    )
    .unwrap()
    .id;
    let elsewhere = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    set_tags(&w, &w.conv, &["github-links:issue-7"]);
    set_tags(&w, &second, &["bug", "github-links:issue-7"]);
    set_tags(&w, &untagged, &["github:issue-7", "issue-7"]);
    set_tags(&w, &elsewhere, &["github-links:issue-7"]);
    let found = block_on(w.engine.find_tagged(&w.slug, &gh(), "Issue 7")).unwrap();
    let ids: Vec<ConversationId> = found.into_iter().map(|c| c.id).collect();
    assert_eq!(ids, vec![second, w.conv.clone()]);
    let bad = block_on(w.engine.find_tagged(&w.slug, &gh(), " "));
    assert!(bad.is_err_and(|e| e.is_invalid()));
    assert_eq!(
        block_on(w.engine.workspace_name(&w.slug)),
        Some("Dev".to_owned())
    );
}

#[test]
fn a_conversations_workspace_is_read_as_stored() {
    let w = world();
    let elsewhere = block_on(w.engine.create_conversation(None, &Default::default()))
        .unwrap()
        .id;
    let unknown = ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8GZ").unwrap();
    let of = |id: &ConversationId| block_on(w.engine.conversation_workspace(id)).unwrap();
    assert_eq!(of(&w.conv), Some(Some(w.slug.clone())));
    assert_eq!(of(&elsewhere), Some(None), "outside any workspace");
    assert_eq!(of(&unknown), None, "no such conversation");
}

/// The conversations whose pages a workspace's view keeps (`of_workspace`, Browser plugin
/// decision 16): an unattended run's hidden conversation is stored in its workspace, and a
/// nested (called) agent runs as a turn of its caller's conversation, so its tool calls, and
/// the page they drive, are that conversation's.
#[test]
fn an_unattended_runs_and_a_nested_agents_pages_are_their_workspaces() {
    use super::call_agent::{call, nested, world_with_helper};
    use crate::plugin::browser::of_workspace;
    let mut u = world();
    let opened = super::unattended::open(&mut u);
    let stored = block_on(u.engine.conversation_workspace(&opened.conversation)).unwrap();
    assert!(of_workspace(&u.slug, stored.as_ref()), "{stored:?}");

    let w = world_with_helper(false);
    w.plugins.set_tools(vec![ToolSpec {
        name: "demo__roll_dice".into(),
        description: "Rolls dice.".into(),
        input_schema: json!({ "type": "object" }),
    }]);
    w.plugins.push(Ok(ToolOutcome {
        content: "Rolled 8.".into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }));
    let task = call("helper", "Roll two dice.", "nested");
    w.provider.push_tool_call("t1", "papote__call_agent", task);
    w.provider
        .push_tool_call("t2", "demo__roll_dice", json!({}));
    w.provider.push_text("Rolled 8.");
    w.provider.push_text("The helper rolled 8.");
    w.send("Get two dice rolled.");
    assert_eq!(nested(&w).len(), 1, "the helper ran nested");
    assert_eq!(
        w.plugins.tool_conversations(),
        std::slice::from_ref(&w.conv)
    );
    let stored = block_on(w.engine.conversation_workspace(&w.conv)).unwrap();
    assert!(of_workspace(&w.slug, stored.as_ref()), "{stored:?}");
}
