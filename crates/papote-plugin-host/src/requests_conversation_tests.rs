use super::*;
use async_trait::async_trait;
use papote_core::plugin::conversation_tags::FoundConversation;
use std::sync::Mutex;

/// The core's answerer: records each change it is asked, answers the tags it was asked to add.
#[derive(Default)]
struct Recorded {
    changes: Mutex<Vec<(ConversationId, PluginId, TagChange)>>,
}

#[async_trait]
impl PluginConversations for Recorded {
    async fn workspace_name(&self, _ws: &WorkspaceSlug) -> Option<String> {
        None
    }

    async fn change_tags(
        &self,
        _ws: &WorkspaceSlug,
        conversation: &ConversationId,
        plugin: &PluginId,
        change: &TagChange,
    ) -> Result<Vec<String>, TagRefusal> {
        self.changes
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((conversation.clone(), plugin.clone(), change.clone()));
        if change.add.len() > 12 {
            return Err(TagRefusal::TooMany { now: 0 });
        }
        Ok(change.add.iter().map(|t| format!("{plugin}:{t}")).collect())
    }

    async fn find_tagged(
        &self,
        _ws: &WorkspaceSlug,
        _plugin: &PluginId,
        bare: &str,
    ) -> Result<Vec<FoundConversation>, TagRefusal> {
        Ok(vec![FoundConversation {
            id: conv(A),
            title: format!("about {bare}"),
        }])
    }
}

const A: &str = "c_01JD3X9A2K0000000000000000";
const TOOL_CALL: u64 = 3;
const PERSON: u64 = 4;
const VIEW: u64 = 5;

fn conv(id: &str) -> ConversationId {
    ConversationId::parse(id).unwrap_or_else(|e| panic!("{e}"))
}

struct Setup {
    access: ConversationAccess,
    core: Arc<Recorded>,
    logged: Arc<Mutex<Vec<Activity>>>,
    _entered: Vec<crate::callers::Entered<'static>>,
}

fn setup() -> Setup {
    let core = Arc::new(Recorded::default());
    let logged: Arc<Mutex<Vec<Activity>>> = Arc::default();
    let callers: &'static Callers = Box::leak(Box::default());
    let entered = vec![
        callers.enter(TOOL_CALL, Caller::Tool(conv(A), None)),
        callers.enter(PERSON, Caller::Person),
        callers.enter(VIEW, Caller::View(None)),
    ];
    let (port, log) = (core.clone(), logged.clone());
    let access = ConversationAccess {
        conversations: Arc::new(move || port.clone()),
        callers: callers.clone(),
        ws: WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}")),
        plugin: PluginId::parse("github-links").unwrap_or_else(|e| panic!("{e}")),
        log: Arc::new(move |a| log.lock().unwrap_or_else(|p| p.into_inner()).push(a)),
        list_granted: Arc::new(|| false),
        commands: Arc::new(Vec::new),
        events: Arc::default(),
    };
    Setup {
        access,
        core,
        logged,
        _entered: entered,
    }
}

#[tokio::test]
async fn tags_go_to_the_conversation_whose_tool_call_is_served() {
    let s = setup();
    let asked = json!({ "serving": TOOL_CALL, "add": ["issue-7"] });
    let answer = native(s.access.clone(), TAGS_SET.into(), asked).await;
    assert_eq!(answer, Ok(json!({ "tags": ["github-links:issue-7"] })));
    let changes = s
        .core
        .changes
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].0, conv(A));
    assert_eq!(changes[0].1.as_str(), "github-links");
    assert_eq!(changes[0].2.add, ["issue-7"]);
    // A runner's relayed form is answered the same way.
    let relayed = json!({ "serving": TOOL_CALL, "params": { "remove": ["issue-7"] } });
    assert!(
        super::relayed(s.access.clone(), TAGS_SET.into(), relayed)
            .await
            .is_ok()
    );
    let logged = s.logged.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert_eq!(logged.len(), 2);
    assert_eq!(logged[0].interface, ActivityInterface::Conversation);
    assert_eq!(logged[0].target, A);
    assert_eq!(logged[0].outcome, ActivityOutcome::Allowed);
    assert_eq!(logged[0].reason.as_deref(), Some("added issue-7"));
    assert_eq!(logged[1].reason.as_deref(), Some("removed issue-7"));
}

#[tokio::test]
async fn outside_a_conversations_tool_call_no_conversation_is_calling() {
    let s = setup();
    for serving in [json!(PERSON), json!(VIEW), json!(99), Value::Null] {
        let asked = json!({ "serving": serving, "add": ["x"] });
        let answer = native(s.access.clone(), TAGS_SET.into(), asked).await;
        assert!(
            matches!(&answer, Err((REFUSED, m)) if m.starts_with("no conversation is calling")),
            "{serving}: {answer:?}"
        );
    }
    let unnamed = native(s.access.clone(), TAGS_SET.into(), json!({ "add": ["x"] })).await;
    assert!(matches!(unnamed, Err((REFUSED, _))), "{unnamed:?}");
    let relayed = json!({ "serving": null, "params": { "add": ["x"] } });
    let answer = super::relayed(s.access.clone(), TAGS_SET.into(), relayed).await;
    assert!(matches!(answer, Err((REFUSED, _))), "{answer:?}");
    assert!(
        s.core
            .changes
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
    );
    let logged = s.logged.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert!(
        logged
            .iter()
            .all(|a| a.outcome == ActivityOutcome::Refused && a.target == "no conversation")
    );
}

#[tokio::test]
async fn bad_params_a_refusal_and_find_from_any_message() {
    let s = setup();
    let bad = native(s.access.clone(), TAGS_SET.into(), json!({ "serving": "3" })).await;
    assert!(matches!(bad, Err((INVALID_PARAMS, _))), "{bad:?}");
    let bad = json!({ "serving": TOOL_CALL, "add": "x" });
    let bad = native(s.access.clone(), TAGS_SET.into(), bad).await;
    assert!(matches!(bad, Err((INVALID_PARAMS, _))), "{bad:?}");
    let many: Vec<String> = (0..13).map(|i| format!("t{i}")).collect();
    let past = json!({ "serving": TOOL_CALL, "add": many });
    let past = native(s.access.clone(), TAGS_SET.into(), past).await;
    assert!(
        matches!(&past, Err((REFUSED, m)) if m.contains("at most 12")),
        "{past:?}"
    );
    // `find` needs no caller: a view's handler call, a timer.
    for serving in [json!(VIEW), Value::Null] {
        let asked = json!({ "serving": serving, "tag": "issue-7" });
        let found = native(s.access.clone(), FIND.into(), asked).await;
        assert_eq!(
            found,
            Ok(json!({ "conversations": [{ "id": A, "title": "about issue-7" }] }))
        );
    }
    let other = native(s.access.clone(), "conversation.delete".into(), json!({})).await;
    assert!(matches!(other, Err((NO_METHOD, _))), "{other:?}");
}

#[tokio::test]
async fn a_backend_cannot_start_conversations_only_a_view_can_after_the_persons_go_ahead() {
    use papote_core::plugin::plugin_start::{START, START_CANCEL, START_PREPARE};
    let s = setup();
    let list = json!({ "conversations": [{ "agent": "merger", "task": "t" }], "token": "x" });
    for method in [START_PREPARE, START, START_CANCEL] {
        let native = native(s.access.clone(), method.into(), list.clone()).await;
        assert!(
            matches!(native, Err((NO_METHOD, _))),
            "{method}: {native:?}"
        );
        let relayed = json!({ "serving": null, "params": list });
        let relayed = relayed_of(&s, method, relayed).await;
        assert!(
            matches!(relayed, Err((NO_METHOD, _))),
            "{method}: {relayed:?}"
        );
    }
}

async fn relayed_of(s: &Setup, method: &str, params: Value) -> Answer {
    relayed(s.access.clone(), method.into(), params).await
}

fn logged_of(s: &Setup) -> Vec<Activity> {
    s.logged.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

#[tokio::test]
async fn an_event_is_the_plugins_own_under_its_id_and_belongs_to_the_call_it_serves() {
    let s = setup();
    let asked = json!({
        "serving": TOOL_CALL, "kind": "pull-request.merged", "summary": "PR 12 merged",
        "target": "https://example.org/pr/12", "data": { "number": 12 }
    });
    let answer = native(s.access.clone(), EVENT.into(), asked).await;
    assert_eq!(answer, Ok(json!({ "recorded": true })));
    // A runner relays the same, from a message that serves no call: no conversation.
    let relayed = json!({ "serving": null, "params": { "kind": "github-links.build.failed",
        "summary": "build failed" } });
    assert!(relayed_of(&s, EVENT, relayed).await.is_ok());
    let logged = logged_of(&s);
    assert_eq!(logged.len(), 2);
    let first = &logged[0];
    assert_eq!(first.interface, ActivityInterface::Event);
    assert_eq!(first.plugin.as_str(), "github-links");
    assert_eq!(first.workspace.as_str(), "dev");
    assert_eq!(
        first.kind.as_deref(),
        Some("github-links.pull-request.merged")
    );
    assert_eq!(first.conversation.as_deref(), Some(A));
    assert_eq!(first.data, Some(json!({ "number": 12 })));
    assert_eq!(first.outcome, ActivityOutcome::Allowed);
    assert_eq!(logged[1].kind.as_deref(), Some("github-links.build.failed"));
    assert_eq!(logged[1].conversation, None);
}

#[tokio::test]
async fn an_event_cannot_name_another_owner_or_carry_too_much() {
    let s = setup();
    let ask = |params: Value| native(s.access.clone(), EVENT.into(), params);
    // The owner is the process's: a field naming one is refused, never read.
    let forged = ask(json!({ "kind": "x", "summary": "s", "plugin": "papote" })).await;
    assert!(matches!(forged, Err((INVALID_PARAMS, _))), "{forged:?}");
    let forged = ask(json!({ "kind": "x", "summary": "s", "interface": "tool" })).await;
    assert!(matches!(forged, Err((INVALID_PARAMS, _))), "{forged:?}");
    // Another plugin's or the core's kind is only a name under this plugin's id.
    assert!(
        ask(json!({ "kind": "papote.user.answer", "summary": "s" }))
            .await
            .is_ok()
    );
    let big = json!({ "kind": "x", "summary": "s", "data": { "t": "y".repeat(5_000) } });
    assert!(matches!(ask(big).await, Err((INVALID_PARAMS, _))));
    let blank = ask(json!({ "kind": "x", "summary": " " })).await;
    assert!(matches!(blank, Err((INVALID_PARAMS, _))), "{blank:?}");
    let logged = logged_of(&s);
    assert_eq!(logged.len(), 1);
    assert_eq!(
        logged[0].kind.as_deref(),
        Some("github-links.papote.user.answer")
    );
}

#[tokio::test]
async fn a_plugin_may_report_sixty_events_a_minute() {
    use papote_core::plugin::activity_event::EVENTS_PER_MINUTE;
    let s = setup();
    let ask = || {
        native(
            s.access.clone(),
            EVENT.into(),
            json!({ "kind": "tick", "summary": "s" }),
        )
    };
    for _ in 0..EVENTS_PER_MINUTE {
        assert!(ask().await.is_ok());
    }
    let over = ask().await;
    assert!(
        matches!(&over, Err((REFUSED, m)) if m.contains("already reported")),
        "{over:?}"
    );
    assert_eq!(logged_of(&s).len(), EVENTS_PER_MINUTE);
}
