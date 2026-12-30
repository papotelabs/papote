//! A plugin's items on conversations (`conversation.meta.*`), through the engine's side of
//! `PluginConversations`: saved apart from the loop's header, published with it.

use super::{World, world};
use crate::conversation::Conversation;
use crate::conversation_meta::{
    ListParams, MetaChange, MetaInput, MetaItem, MetaRefusal, changed_by,
};
use crate::engine::Engine;
use crate::fakes::block_on;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::plugin::conversation_tags::PluginConversations;
use crate::plugin::fake::DuringCall;
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::names::PluginId;
use crate::provider::ToolSpec;
use crate::store::Store;
use crate::view::{PatchOp, Topic};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, OnceLock, Weak};

pub(super) fn git() -> PluginId {
    PluginId::parse("git").unwrap_or_else(|e| panic!("{e}"))
}

pub(super) fn item(plugin: &PluginId, key: &str, state: &str) -> MetaItem {
    let input = json!({ "key": key, "kind": "pull-request", "label": "#7", "state": state });
    MetaInput::parse(&input)
        .and_then(|i| i.into_item(plugin))
        .unwrap_or_else(|e| panic!("{e}"))
}

pub(super) fn set(key: &str, state: &str) -> MetaChange {
    MetaChange::Set(item(&git(), key, state))
}

pub(super) fn saved(w: &World, id: &ConversationId) -> Conversation {
    block_on(w.store.conversation(id)).unwrap().unwrap()
}

/// The items published for `id` on the workspace's list, in order: those of each header, and
/// each patch of the items alone.
pub(super) fn listed(w: &World, id: &ConversationId) -> Vec<Vec<MetaItem>> {
    let key = id.to_string();
    let header = crate::path!["conversations", key.as_str()];
    let items = crate::path!["conversations", key.as_str(), "meta"];
    w.sink
        .ops()
        .into_iter()
        .filter(|(t, _)| *t == Topic::Workspace(w.slug.clone()))
        .filter_map(|(_, op)| match op {
            PatchOp::Set { path, value } if path == header => {
                serde_json::from_value::<Conversation>(value)
                    .ok()
                    .map(|c| c.meta)
            }
            PatchOp::Set { path, value } if path == items => serde_json::from_value(value).ok(),
            _ => None,
        })
        .collect()
}

#[test]
fn an_item_is_saved_published_and_replaced_by_its_key() {
    let w = world();
    let first =
        block_on(
            w.engine
                .change_meta(&w.slug, &w.conv, &git(), &set("pr:o/r#7", "open"), false),
        );
    assert_eq!(first.map(|i| i.len()), Ok(1));
    assert_eq!(saved(&w, &w.conv).meta, [item(&git(), "pr:o/r#7", "open")]);
    assert_eq!(listed(&w, &w.conv).last().map(Vec::len), Some(1));
    // The same key again replaces it, and the list shows the new state.
    block_on(
        w.engine
            .change_meta(&w.slug, &w.conv, &git(), &set("pr:o/r#7", "merged"), false),
    )
    .unwrap();
    let now = saved(&w, &w.conv).meta;
    assert_eq!(now.len(), 1);
    assert_eq!(now[0].state.as_deref(), Some("merged"));
    assert_eq!(listed(&w, &w.conv).last(), Some(&now));
    // The same items again save and publish nothing.
    let commits = w.store.commits();
    block_on(
        w.engine
            .change_meta(&w.slug, &w.conv, &git(), &set("pr:o/r#7", "merged"), false),
    )
    .unwrap();
    assert_eq!(w.store.commits(), commits);
    // Removing it.
    let gone = block_on(w.engine.change_meta(
        &w.slug,
        &w.conv,
        &git(),
        &MetaChange::Remove("pr:o/r#7".into()),
        true,
    ));
    assert_eq!(gone, Ok(Vec::new()));
    assert!(saved(&w, &w.conv).meta.is_empty());
}

#[test]
fn a_plugin_touches_only_its_own_items_and_only_conversations_it_attached_to() {
    let w = world();
    let other = PluginId::parse("other").unwrap();
    block_on(w.engine.change_meta(
        &w.slug,
        &w.conv,
        &other,
        &MetaChange::Set(item(&other, "pr:o/r#7", "open")),
        false,
    ))
    .unwrap();
    block_on(
        w.engine
            .change_meta(&w.slug, &w.conv, &git(), &set("pr:o/r#7", "open"), false),
    )
    .unwrap();
    // The same key, two plugins: git removes its own and the other's stays.
    block_on(w.engine.change_meta(
        &w.slug,
        &w.conv,
        &git(),
        &MetaChange::Remove("pr:o/r#7".into()),
        true,
    ))
    .unwrap();
    let left = saved(&w, &w.conv).meta;
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].plugin, other);
    // A conversation git named, with nothing of git's on it, is refused, and so is a gone one
    // and one of another workspace.
    let refused = block_on(
        w.engine
            .change_meta(&w.slug, &w.conv, &git(), &set("k", "open"), true),
    );
    assert_eq!(refused, Err(MetaRefusal::NotAttached));
    let missing = ConversationId::parse("c_01JD3X9A2K0000000000000009").unwrap();
    let gone = block_on(
        w.engine
            .change_meta(&w.slug, &missing, &git(), &set("k", "open"), true),
    );
    assert_eq!(gone, Err(MetaRefusal::NotAttached));
    let elsewhere = WorkspaceSlug::parse("elsewhere").unwrap();
    let wrong =
        block_on(
            w.engine
                .change_meta(&elsewhere, &w.conv, &other, &set("k", "open"), false),
        );
    assert_eq!(wrong, Err(MetaRefusal::NoCaller));
    assert_eq!(saved(&w, &w.conv).meta, left);
}

#[test]
fn the_caps_hold_through_the_engine() {
    let w = world();
    for i in 0..10 {
        block_on(w.engine.change_meta(
            &w.slug,
            &w.conv,
            &git(),
            &set(&format!("k{i}"), "open"),
            false,
        ))
        .unwrap();
    }
    let over =
        block_on(
            w.engine
                .change_meta(&w.slug, &w.conv, &git(), &set("more", "open"), false),
        );
    assert!(
        matches!(over, Err(MetaRefusal::Full { max: 10, .. })),
        "{over:?}"
    );
    assert_eq!(saved(&w, &w.conv).meta.len(), 10);
    let again = changed_by(&saved(&w, &w.conv).meta, &git(), &set("k3", "closed")).unwrap();
    assert_eq!(again.len(), 10);
}

#[test]
fn the_plugins_items_are_listed_across_the_workspace_with_filters() {
    let w = world();
    block_on(
        w.engine
            .change_meta(&w.slug, &w.conv, &git(), &set("a", "open"), false),
    )
    .unwrap();
    block_on(
        w.engine
            .change_meta(&w.slug, &w.conv, &git(), &set("b", "merged"), false),
    )
    .unwrap();
    let all = block_on(w.engine.list_meta(&w.slug, &git(), &ListParams::default())).unwrap();
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|l| l.conversation == w.conv));
    let open = ListParams {
        state: Some("open".into()),
        ..Default::default()
    };
    let open = block_on(w.engine.list_meta(&w.slug, &git(), &open)).unwrap();
    assert_eq!(
        open.iter().map(|l| l.item.key.as_str()).collect::<Vec<_>>(),
        ["a"]
    );
    let none = block_on(w.engine.list_meta(
        &w.slug,
        &PluginId::parse("other").unwrap(),
        &ListParams::default(),
    ))
    .unwrap();
    assert!(none.is_empty());
}

#[test]
fn an_item_set_during_a_turn_survives_the_loops_saves_and_is_in_its_published_headers() {
    let mut w = world();
    let fresh = w.restarted();
    let engine = Arc::new(std::mem::replace(&mut w.engine, fresh));
    let me: Arc<OnceLock<Weak<Engine>>> = Arc::default();
    let _ = me.set(Arc::downgrade(&engine));
    let answers: Arc<Mutex<Vec<Result<usize, MetaRefusal>>>> = Arc::default();
    let (ws, hook_answers, hook_me) = (w.slug.clone(), answers.clone(), me.clone());
    // What the host does when the plugin sends `conversation.meta.set` during its call.
    w.plugins
        .set_during_call(DuringCall(Arc::new(move |conversation, _plugin, _tool| {
            let Some(engine) = hook_me.get().and_then(Weak::upgrade) else {
                return;
            };
            let answer = block_on(engine.change_meta(
                &ws,
                conversation,
                &git(),
                &set("pr:o/r#7", "open"),
                false,
            ));
            hook_answers
                .lock()
                .unwrap()
                .push(answer.map(|items| items.len()));
        })));
    w.plugins.set_tools(vec![ToolSpec {
        name: "git__create_pull_request".into(),
        description: "Opens a pull request.".into(),
        input_schema: json!({ "type": "object" }),
    }]);
    w.plugins.push(Ok(ToolOutcome {
        content: "Opened.".into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }));
    w.provider.push_tool_call(
        "toolu_1",
        "git__create_pull_request",
        Value::Object(Default::default()),
    );
    w.provider.push_text("Opened.");
    let run = block_on(engine.send(&w.conv, "Open a pull request.")).unwrap();
    block_on(engine.drive(&run)).unwrap();

    assert_eq!(answers.lock().unwrap().clone(), vec![Ok(1)]);
    // The loop saved its header after the call (and before): the item is still there.
    assert_eq!(saved(&w, &w.conv).meta.len(), 1);
    // And no header published after the change, the loop's own from a copy it loaded before
    // included, says there is none.
    let published = listed(&w, &w.conv);
    let first = published
        .iter()
        .position(|m| !m.is_empty())
        .expect("published with the item");
    assert!(
        published[first..].iter().all(|m| m.len() == 1),
        "{published:?}"
    );
}
