//! `conversation.list` through the engine's side of `PluginConversations`: the conversations
//! of the plugin's workspace alone, filtered, with what a dashboard needs and no content.

use super::{World, ask_input, world};
use crate::conversation::{ConversationState, TurnStatus, Workspace, WorkspaceSettings};
use crate::fakes::block_on;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::plugin::conversation_list::{ConversationList, ConversationQuery, WaitingOn};
use crate::plugin::conversation_tags::{PluginConversations, TagRefusal};
use crate::store::{ChangeSet, Store};
use crate::time::Timestamp;
use serde_json::{Value, json};

fn list(w: &World, params: Value) -> ConversationList {
    let q = ConversationQuery::parse(&params).unwrap_or_else(|e| panic!("{e}"));
    block_on(w.engine.list_conversations(&w.slug, &q)).unwrap_or_else(|e| panic!("{e}"))
}

fn ids(l: &ConversationList) -> Vec<ConversationId> {
    l.conversations.iter().map(|c| c.id.clone()).collect()
}

fn tag(w: &World, id: &ConversationId, tags: &[&str]) {
    let mut conv = block_on(w.store.conversation(id)).unwrap().unwrap();
    conv.tags = tags.iter().map(|t| (*t).to_owned()).collect();
    w.clock.advance(10);
    conv.updated_at = Timestamp(conv.updated_at.0 + 10);
    block_on(w.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
}

/// `dev`'s conversation waits on a question; `dev` has a second, tagged; another workspace and
/// Home have one each, tagged the same.
fn seeded() -> (World, ConversationId, Timestamp) {
    let w = world();
    let start = block_on(w.store.conversation(&w.conv))
        .unwrap()
        .unwrap()
        .created_at;
    let other = WorkspaceSlug::parse("other").unwrap();
    let settings = WorkspaceSettings {
        max_steps_per_turn: 7,
        ..Default::default()
    };
    block_on(w.store.commit(ChangeSet {
        workspaces: vec![Workspace {
            slug: other.clone(),
            name: "Other".into(),
            settings,
            folder: None,
            avatar: None,
        }],
        ..Default::default()
    }))
    .unwrap();
    let create = |ws: Option<&WorkspaceSlug>| {
        block_on(w.engine.create_conversation(ws, &Default::default()))
            .unwrap()
            .id
    };
    let second = create(Some(&w.slug));
    let elsewhere = create(Some(&other));
    let home = create(None);
    for id in [&second, &elsewhere, &home] {
        tag(&w, id, &["pr-ready"]);
    }
    w.provider
        .push_tool_call("toolu_1", "papote__ask", ask_input());
    w.send("Pick a database for the secret project.");
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    (w, second, start)
}

#[test]
fn only_the_plugins_workspace_is_listed_last_active_first() {
    let (w, second, _) = seeded();
    let all = list(&w, json!({}));
    assert_eq!(ids(&all), vec![w.conv.clone(), second.clone()]);
    assert_eq!(all.total, 2);
    // The caps are `dev`'s, not the other workspace's.
    assert_eq!(all.caps.max_steps_per_turn, 0);
    let tagged = list(&w, json!({ "tag": "PR ready" }));
    assert_eq!(
        ids(&tagged),
        vec![second],
        "not the other workspace's nor Home's"
    );
}

#[test]
fn needs_you_says_it_waits_on_a_question_and_its_turn() {
    let (w, second, _) = seeded();
    let waiting = list(&w, json!({ "states": ["needs-you"] }));
    assert_eq!(ids(&waiting), vec![w.conv.clone()]);
    let row = &waiting.conversations[0];
    assert_eq!(row.state, ConversationState::NeedsYou);
    assert_eq!(row.waiting_on, Some(WaitingOn::Question));
    let turn = row
        .turn
        .as_ref()
        .unwrap_or_else(|| panic!("a turn in progress"));
    assert_eq!(turn.status, TurnStatus::Waiting);
    assert_eq!(turn.steps, 1);
    assert_eq!(row.spend, None, "no `since`, no spend");
    let idle = list(&w, json!({ "states": ["your-turn"] }));
    assert_eq!(ids(&idle), vec![second]);
    assert_eq!(idle.conversations[0].turn, None);
    assert_eq!(idle.conversations[0].waiting_on, None);
}

#[test]
fn since_keeps_the_active_ones_with_their_turns_spend() {
    let (w, _, start) = seeded();
    let since = list(&w, json!({ "since": start.0 }));
    let row = &since.conversations[0];
    assert_eq!(row.id, w.conv);
    let spend = row.spend.as_ref().unwrap_or_else(|| panic!("spend"));
    assert_eq!(spend.len(), 1, "the one turn started since: {spend:?}");
    let later = list(&w, json!({ "since": i64::MAX }));
    assert!(later.conversations.is_empty());
}

#[test]
fn no_message_prompt_or_card_content_is_answered() {
    let (w, _, start) = seeded();
    // The title is answered: one the person gave, not the first message's.
    let mut conv = w.conversation();
    conv.title = "Chat".into();
    block_on(w.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
    let answer = list(&w, json!({ "since": start.0 }));
    let text = serde_json::to_string(&answer).unwrap();
    assert!(text.contains("\"title\":\"Chat\""), "{text}");
    for withheld in [
        "secret project",
        "Which database",
        "SQLite",
        "Postgres",
        "Database",
    ] {
        assert!(!text.contains(withheld), "{withheld} leaked: {text}");
    }
}

#[test]
fn bad_params_are_invalid() {
    let refused = ConversationQuery::parse(&json!({ "workspace": "other" }));
    assert!(refused.is_err_and(|e| matches!(e, TagRefusal::Invalid(_))));
}
