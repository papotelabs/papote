//! `conversation.meta.*`: who the item is for, who owns it, which commands it may name.

use super::*;
use crate::callers::{Callers, Entered};
use crate::requests_conversation::native;
use async_trait::async_trait;
use papote_core::conversation_meta::{ListedItem, changed_by, owns};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::names::PluginId;
use std::collections::HashMap;
use std::sync::Mutex;

const A: &str = "c_01JD3X9A2K0000000000000000";
const B: &str = "c_01JD3X9A2K0000000000000001";
const TOOL_CALL: u64 = 3;
const VIEW: u64 = 5;
const ENDING: u64 = 7;

fn conv(id: &str) -> ConversationId {
    ConversationId::parse(id).unwrap_or_else(|e| panic!("{e}"))
}

/// The core's answerer: keeps the items per conversation as the engine does, by the real rules.
#[derive(Default)]
struct Items {
    held: Mutex<HashMap<ConversationId, Vec<MetaItem>>>,
    asked: Mutex<Vec<(ConversationId, bool)>>,
}

#[async_trait]
impl PluginConversations for Items {
    async fn workspace_name(&self, _ws: &papote_core::ids::WorkspaceSlug) -> Option<String> {
        None
    }

    async fn change_tags(
        &self,
        _ws: &papote_core::ids::WorkspaceSlug,
        _conversation: &ConversationId,
        _plugin: &PluginId,
        _change: &papote_core::plugin::conversation_tags::TagChange,
    ) -> Result<Vec<String>, papote_core::plugin::conversation_tags::TagRefusal> {
        Ok(Vec::new())
    }

    async fn find_tagged(
        &self,
        _ws: &papote_core::ids::WorkspaceSlug,
        _plugin: &PluginId,
        _bare: &str,
    ) -> Result<
        Vec<papote_core::plugin::conversation_tags::FoundConversation>,
        papote_core::plugin::conversation_tags::TagRefusal,
    > {
        Ok(Vec::new())
    }

    async fn change_meta(
        &self,
        _ws: &papote_core::ids::WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
        change: &MetaChange,
        owned: bool,
    ) -> Result<Vec<MetaItem>, MetaRefusal> {
        self.asked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((conversation.clone(), owned));
        let mut held = self.held.lock().unwrap_or_else(|p| p.into_inner());
        let now = held.entry(conversation.clone()).or_default();
        if owned && !owns(now, plugin) {
            return Err(MetaRefusal::NotAttached);
        }
        *now = changed_by(now, plugin, change)?;
        Ok(now
            .iter()
            .filter(|i| &i.plugin == plugin)
            .cloned()
            .collect())
    }

    async fn list_meta(
        &self,
        _ws: &papote_core::ids::WorkspaceSlug,
        plugin: &PluginId,
        _query: &ListParams,
    ) -> Result<Vec<ListedItem>, MetaRefusal> {
        let held = self.held.lock().unwrap_or_else(|p| p.into_inner());
        let mut listed = Vec::new();
        for (conversation, items) in held.iter() {
            for item in items.iter().filter(|i| &i.plugin == plugin) {
                listed.push(ListedItem {
                    conversation: conversation.clone(),
                    item: item.clone(),
                });
            }
        }
        Ok(listed)
    }
}

struct Setup {
    access: ConversationAccess,
    core: Arc<Items>,
    logged: Arc<Mutex<Vec<Activity>>>,
    _entered: Vec<Entered<'static>>,
}

fn setup() -> Setup {
    setup_with(Arc::new(Items::default()))
}

fn setup_with(core: Arc<Items>) -> Setup {
    let logged: Arc<Mutex<Vec<Activity>>> = Arc::default();
    let callers: &'static Callers = Box::leak(Box::default());
    let entered = vec![
        callers.enter(TOOL_CALL, Caller::Tool(conv(A), None)),
        callers.enter(VIEW, Caller::View(None)),
    ];
    let (port, log) = (core.clone(), logged.clone());
    let access = ConversationAccess {
        events: Arc::default(),
        conversations: Arc::new(move || port.clone()),
        callers: callers.clone(),
        ws: WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}")),
        plugin: PluginId::parse("git").unwrap_or_else(|e| panic!("{e}")),
        log: Arc::new(move |a| log.lock().unwrap_or_else(|p| p.into_inner()).push(a)),
        list_granted: Arc::new(|| false),
        commands: Arc::new(|| vec!["show-pr".to_owned()]),
    };
    Setup {
        access,
        core,
        logged,
        _entered: entered,
    }
}

fn item(key: &str) -> Value {
    json!({
        "key": key, "kind": "pull-request", "label": "#1", "state": "open",
        "actions": [{ "id": "show", "label": "Show changes", "command": "show-pr" }],
    })
}

async fn ask(s: &Setup, method: &str, params: Value) -> Answer {
    native(s.access.clone(), method.into(), params).await
}

#[tokio::test]
async fn an_item_goes_to_the_conversation_whose_tool_call_is_served_owned_by_the_plugin() {
    let s = setup();
    let answer = ask(
        &s,
        SET,
        json!({ "serving": TOOL_CALL, "item": item("pr:o/r#1") }),
    )
    .await
    .unwrap();
    assert_eq!(answer["items"][0]["plugin"], "git");
    assert_eq!(answer["items"][0]["key"], "pr:o/r#1");
    assert_eq!(
        *s.core.asked.lock().unwrap_or_else(|p| p.into_inner()),
        [(conv(A), false)]
    );
    let logged = s.logged.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert_eq!(logged.len(), 1);
    assert_eq!(
        (logged[0].target.as_str(), logged[0].outcome),
        (A, ActivityOutcome::Allowed)
    );
    assert_eq!(
        logged[0].reason.as_deref(),
        Some("set pull-request pr:o/r#1")
    );
    // The same key again replaces it; remove takes it away.
    let again = ask(
        &s,
        SET,
        json!({ "serving": TOOL_CALL, "item": item("pr:o/r#1") }),
    )
    .await
    .unwrap();
    assert_eq!(again["items"].as_array().map(Vec::len), Some(1));
    let removed = ask(
        &s,
        REMOVE,
        json!({ "serving": TOOL_CALL, "key": "pr:o/r#1" }),
    )
    .await
    .unwrap();
    assert_eq!(removed, json!({ "items": [] }));
}

#[tokio::test]
async fn no_conversation_is_calling_from_a_view_or_a_timer() {
    let s = setup();
    for serving in [json!(VIEW), json!(99), Value::Null] {
        let asked = json!({ "serving": serving, "item": item("k") });
        let answer = ask(&s, SET, asked).await;
        assert!(
            matches!(&answer, Err((REFUSED, m)) if m.contains("no conversation is calling")),
            "{answer:?}"
        );
    }
    assert!(
        s.core
            .asked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
    );
}

#[tokio::test]
async fn a_named_conversation_must_already_carry_an_item_of_the_plugin() {
    let s = setup();
    // From a view's call, naming a conversation nothing was attached to: refused.
    let named = json!({ "serving": VIEW, "item": item("k"), "conversation": B });
    let answer = ask(&s, SET, named).await;
    assert!(
        matches!(&answer, Err((REFUSED, m)) if m.contains("attached nothing")),
        "{answer:?}"
    );
    // The tool call attaches to its own conversation, which a later view call may then refresh.
    ask(&s, SET, json!({ "serving": TOOL_CALL, "item": item("k") }))
        .await
        .unwrap();
    let refresh = json!({ "serving": VIEW, "item": item("k"), "conversation": A });
    assert!(ask(&s, SET, refresh).await.is_ok());
    let asked = s
        .core
        .asked
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    assert_eq!(asked.last(), Some(&(conv(A), true)));
    // Naming the conversation being served is the same as not naming it.
    let own = json!({ "serving": TOOL_CALL, "item": item("k"), "conversation": A });
    assert!(ask(&s, SET, own).await.is_ok());
    assert_eq!(
        s.core
            .asked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .last(),
        Some(&(conv(A), false))
    );
    // From a tool call of A, naming B (not attached) is refused too.
    let other = json!({ "serving": TOOL_CALL, "item": item("k"), "conversation": B });
    assert!(matches!(ask(&s, SET, other).await, Err((REFUSED, _))));
}

#[tokio::test]
async fn an_end_action_attaches_to_the_conversation_the_core_is_ending_and_to_no_other() {
    let core = Arc::new(Items::default());
    let mut s = setup_with(core);
    let callers = s.access.callers.clone();
    s._entered
        .push(Box::leak(Box::new(callers.clone())).enter(ENDING, Caller::Ending(conv(B))));
    // No `conversation` param: the one whose End was pressed, never a param.
    let answer = ask(&s, SET, json!({ "serving": ENDING, "item": item("k") }))
        .await
        .unwrap();
    assert_eq!(answer["items"][0]["key"], "k");
    assert_eq!(
        s.core
            .asked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .last(),
        Some(&(conv(B), false))
    );
    // Naming another conversation it attached nothing to is refused, as for a tool call.
    let other = json!({ "serving": ENDING, "item": item("k"), "conversation": A });
    let answer = ask(&s, SET, other).await;
    assert!(
        matches!(&answer, Err((REFUSED, m)) if m.contains("attached nothing")),
        "{answer:?}"
    );
    // It acts for no page, run or terminal.
    assert!(callers.of(ENDING).is_some_and(|c| c.page_owner().is_err()));
}

#[tokio::test]
async fn the_owner_is_the_plugin_asking_and_never_what_it_sent() {
    let s = setup();
    let mut with_owner = item("k");
    with_owner["plugin"] = json!("someone-else");
    let answer = ask(&s, SET, json!({ "serving": TOOL_CALL, "item": with_owner })).await;
    assert!(matches!(answer, Err((INVALID_PARAMS, _))), "{answer:?}");
    // Another plugin's items are out of reach: listing and removing see only its own.
    let held = s.core.held.lock().unwrap_or_else(|p| p.into_inner()).len();
    assert_eq!(held, 0);
}

#[tokio::test]
async fn an_action_may_name_only_a_command_the_plugin_declares() {
    let s = setup();
    let mut bad = item("k");
    bad["actions"][0]["command"] = json!("format-disk");
    let answer = ask(&s, SET, json!({ "serving": TOOL_CALL, "item": bad })).await;
    assert!(
        matches!(&answer, Err((INVALID_PARAMS, m)) if m.contains("not a shell.command of plugin git")),
        "{answer:?}"
    );
    assert!(
        s.core
            .asked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
    );
}

#[tokio::test]
async fn a_set_or_remove_refused_before_the_core_is_logged_without_the_items_content() {
    let s = setup();
    let mut undeclared = item("k");
    undeclared["actions"][0]["command"] = json!("format-disk");
    let mut leaky = item("k");
    // A state the rules refuse, which the plugin's answer quotes back to it.
    leaky["state"] = json!("Secret-state");
    let refusals = [
        (SET, json!({ "item": item("k") }), "no conversation"),
        (REMOVE, json!({ "key": "k" }), "no conversation"),
        (
            SET,
            json!({ "serving": TOOL_CALL, "item": leaky }),
            "no conversation",
        ),
        (REMOVE, json!({ "serving": TOOL_CALL }), "no conversation"),
        (SET, json!({ "item": undeclared, "conversation": B }), B),
    ];
    for (method, params, target) in refusals {
        let answer = ask(&s, method, params.clone()).await;
        assert!(answer.is_err(), "{method} {params}: {answer:?}");
        let logged = s.logged.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let last = logged
            .last()
            .unwrap_or_else(|| panic!("{method} {params}: not logged"));
        assert_eq!(
            (last.target.as_str(), last.outcome),
            (target, ActivityOutcome::Refused),
            "{method} {params}"
        );
        assert!(!format!("{last:?}").contains("Secret"), "{last:?}");
    }
    assert_eq!(s.logged.lock().unwrap_or_else(|p| p.into_inner()).len(), 5);
    let logged = s.logged.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert!(
        logged[0]
            .reason
            .as_deref()
            .is_some_and(|r| r.contains("no conversation is calling"))
    );
    assert_eq!(logged[2].reason.as_deref(), Some("invalid params"));
    assert!(
        s.core
            .asked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
    );
}

#[tokio::test]
async fn caps_and_bad_params_are_refused_and_logged_and_list_answers_from_any_message() {
    let s = setup();
    for i in 0..10 {
        let item = item(&format!("k{i}"));
        ask(&s, SET, json!({ "serving": TOOL_CALL, "item": item }))
            .await
            .unwrap();
    }
    let over = ask(
        &s,
        SET,
        json!({ "serving": TOOL_CALL, "item": item("more") }),
    )
    .await;
    assert!(
        matches!(&over, Err((REFUSED, m)) if m.contains("at most 10")),
        "{over:?}"
    );
    let logged = s.logged.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert_eq!(
        logged.last().map(|a| a.outcome),
        Some(ActivityOutcome::Refused)
    );
    let bad = ask(
        &s,
        SET,
        json!({ "serving": TOOL_CALL, "item": { "key": "k" } }),
    )
    .await;
    assert!(matches!(bad, Err((INVALID_PARAMS, _))));
    let bad = ask(&s, REMOVE, json!({ "serving": TOOL_CALL })).await;
    assert!(matches!(bad, Err((INVALID_PARAMS, _))));
    for serving in [json!(VIEW), Value::Null] {
        let listed = ask(&s, LIST, json!({ "serving": serving })).await.unwrap();
        assert_eq!(listed["items"].as_array().map(Vec::len), Some(10));
        assert_eq!(listed["items"][0]["conversation"], A);
    }
    let other = ask(&s, "conversation.meta.nope", json!({})).await;
    assert!(matches!(other, Err((NO_METHOD, _))), "{other:?}");
}
