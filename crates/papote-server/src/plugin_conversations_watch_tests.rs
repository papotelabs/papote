use super::*;
use papote_core::fakes::RecordingSink;
use papote_core::ids::ConversationId;
use papote_core::path;
use serde_json::json;
use tokio::sync::mpsc;

fn ws(s: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(s).unwrap_or_else(|e| panic!("{e}"))
}

fn header() -> PatchOp {
    let id =
        ConversationId::parse("c_01JD3X9A2K0000000000000001").unwrap_or_else(|e| panic!("{e}"));
    PatchOp::set(
        path!["conversations", id.to_string()],
        &json!({ "title": "x" }),
    )
}

/// A sink over a recording one, its tells sent on the channel answered.
fn watched_with(
    window: Duration,
) -> (Watched, Arc<RecordingSink>, mpsc::UnboundedReceiver<String>) {
    let inner = Arc::new(RecordingSink::default());
    let (told, rx) = mpsc::unbounded_channel();
    let tell: Tell = Arc::new(move |ws| {
        let _ = told.send(ws.to_string());
    });
    (Watched::new(inner.clone(), tell, window), inner, rx)
}

#[tokio::test]
async fn a_burst_of_changes_is_told_once_at_the_end_of_its_window() {
    let (sink, inner, mut rx) = watched_with(Duration::from_millis(20));
    for _ in 0..3 {
        sink.publish(&Topic::Workspace(ws("dev")), vec![header()]);
    }
    // One window is open: told when it ends, not before.
    assert!(rx.try_recv().is_err(), "nothing is told at once");
    let told = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await;
    assert_eq!(told.ok().flatten().as_deref(), Some("dev"));
    // Every patch reached the hub as it came.
    assert_eq!(inner.ops().len(), 3);
    // The window closed: the next change opens another and is told too.
    sink.publish(&Topic::Workspace(ws("dev")), vec![header()]);
    let again = tokio::time::timeout(Duration::from_secs(10), rx.recv()).await;
    assert_eq!(again.ok().flatten().as_deref(), Some("dev"));
    assert!(rx.try_recv().is_err(), "the burst was told once");
}

#[tokio::test]
async fn only_a_workspaces_list_opens_a_window() {
    let (sink, inner, mut rx) = watched_with(Duration::from_secs(3600));
    let conv =
        ConversationId::parse("c_01JD3X9A2K0000000000000001").unwrap_or_else(|e| panic!("{e}"));
    // The conversation's own topic, the `conversations` topic, another key of the workspace's.
    sink.publish(&Topic::Conversation(conv), vec![header()]);
    sink.publish(&Topic::Conversations, vec![header()]);
    let other = PatchOp::set(path!["agentDefaults", "assistant"], &json!(null));
    sink.publish(&Topic::Workspace(ws("dev")), vec![other]);
    assert!(
        sink.pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
    );
    // Two workspaces' lists: a window each.
    sink.publish(&Topic::Workspace(ws("dev")), vec![header()]);
    sink.publish(&Topic::Workspace(ws("ops")), vec![header()]);
    sink.publish(&Topic::Workspace(ws("dev")), vec![header()]);
    assert_eq!(
        sink.pending.lock().unwrap_or_else(|p| p.into_inner()).len(),
        2
    );
    assert!(rx.try_recv().is_err());
    assert_eq!(inner.ops().len(), 6, "every patch is passed on");
}

#[test]
fn outside_a_runtime_the_host_is_told_at_once() {
    let (sink, _, mut rx) = watched_with(Duration::from_secs(3600));
    sink.publish(&Topic::Workspace(ws("dev")), vec![header()]);
    assert_eq!(rx.try_recv().ok().as_deref(), Some("dev"));
}

#[test]
fn the_other_calls_are_passed_on() {
    let (sink, inner, _) = watched_with(COALESCE);
    let event = PluginEvent {
        workspace: ws("dev"),
        plugin: papote_core::plugin::names::PluginId::parse("board")
            .unwrap_or_else(|e| panic!("{e}")),
        name: "x".into(),
        data: json!(null),
    };
    sink.plugin_event(event.clone());
    assert_eq!(inner.events(), [event]);
}
