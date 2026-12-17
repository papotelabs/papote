//! `conversation.workingFolder` against a real plugin process (Node on the PATH): the host sets
//! `_meta["papote/workingFolder"]` on every `tools/call`, the slot is shown in the plugin's
//! view, and a handler that is slow by nature (`create`) may take longer than the host's
//! handler timeout when the core gives it a timeout of its own.

use papote_core::fakes::RecordingSink;
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::{ConversationRef, PluginError, PluginHost};
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Timeouts};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// `placer`, which fills the slot, added to `dev`, with a 1 s handler timeout.
fn host() -> Host {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/folders");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let timeouts = Timeouts {
        handler: Duration::from_secs(1),
        ..Timeouts::default()
    };
    let host = Host::with_timeouts(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        timeouts,
    );
    let grant = PluginGrant::of(host.found().get("placer").unwrap(), Timestamp(0));
    host.set_added(&ws(), vec![grant]);
    host
}

/// The `_meta` the plugin's tool saw in a call made for `conversation`.
async fn meta_seen(host: &Host, folder: Option<&Path>) -> Value {
    let placer = PluginId::parse("placer").unwrap();
    let conversation = ConversationId::parse("c_01JD3X9A2K0000000000000000").unwrap();
    let out = host
        .call_tool_for(&conversation, folder, &ws(), &placer, "where", &json!({}))
        .await
        .unwrap();
    assert!(!out.is_error, "{}", out.content);
    serde_json::from_str(&out.content).unwrap()
}

#[tokio::test]
async fn every_tool_call_carries_the_working_folder_in_meta() {
    let host = host();
    host.tools(&ws()).await;
    let own = std::env::temp_dir().join("ws").join("work").join("a");
    let seen = meta_seen(&host, Some(&own)).await;
    assert_eq!(seen["papote/workingFolder"], own.display().to_string());
    // The host knows no folder of the workspace yet: none is told.
    assert_eq!(seen.get("papote/workspaceFolder"), None);

    // A call no conversation made gets the workspace's folder, as the host knows it.
    let root = std::env::temp_dir().join("ws");
    host.set_workspace_folder(&ws(), Some(root.clone()));
    let placer = PluginId::parse("placer").unwrap();
    let out = host
        .call_tool(&ws(), &placer, "where", &json!({}))
        .await
        .unwrap();
    let seen: Value = serde_json::from_str(&out.content).unwrap();
    assert_eq!(seen["papote/workingFolder"], root.display().to_string());
    assert_eq!(seen["papote/workspaceFolder"], root.display().to_string());

    // A conversation's own folder, and beside it the workspace's, both set by the host.
    let seen = meta_seen(&host, Some(&own)).await;
    assert_eq!(seen["papote/workingFolder"], own.display().to_string());
    assert_eq!(seen["papote/workspaceFolder"], root.display().to_string());
}

#[tokio::test]
async fn a_tool_call_carries_the_conversation_in_meta() {
    let host = host();
    host.tools(&ws()).await;
    let placer = PluginId::parse("placer").unwrap();
    let id = ConversationId::parse("c_01JD3X9A2K0000000000000000").unwrap();
    let conversation = ConversationRef {
        id: &id,
        title: "Fix the runner",
    };
    let out = host
        .call_tool_titled(conversation, None, &ws(), &placer, "where", &json!({}))
        .await
        .unwrap();
    let seen: Value = serde_json::from_str(&out.content).unwrap();
    assert_eq!(
        seen["papote/conversation"],
        json!({ "id": id.as_str(), "title": "Fix the runner" })
    );
}

#[tokio::test]
async fn without_a_folder_no_meta_is_set() {
    let host = host();
    host.tools(&ws()).await;
    let seen = meta_seen(&host, None).await;
    assert_eq!(seen.get("papote/workingFolder"), None);
    // A call no conversation made has neither folder nor conversation: only its workspace,
    // named by its slug in a host that knows no names.
    let placer = PluginId::parse("placer").unwrap();
    let out = host
        .call_tool(&ws(), &placer, "where", &json!({}))
        .await
        .unwrap();
    let slug = ws().to_string();
    assert_eq!(
        serde_json::from_str::<Value>(&out.content).unwrap(),
        json!({ "papote/workspace": { "slug": slug, "name": slug } })
    );
}

#[tokio::test]
async fn the_slot_is_in_the_plugins_view() {
    let host = host();
    let snap = host.snapshot(&ws());
    let placer = snap.get("placer").unwrap();
    assert_eq!(placer.working_folder.len(), 1);
    assert_eq!(placer.working_folder[0].handler, "wf");
}

#[tokio::test]
async fn create_may_take_longer_than_the_handler_timeout_when_given_its_own() {
    let host = host();
    let args = || json!({ "ms": 1500 });
    // The host's own handler timeout (1 s) cuts a slow call...
    let cut = host
        .call_handler(&ws(), "placer", "wf.create", args())
        .await;
    assert!(matches!(cut, Err(PluginError::Timeout(_))), "{cut:?}");
    // ...which the core's `create` timeout lets through.
    let slow = host
        .call_handler_within(
            &ws(),
            "placer",
            "wf.create",
            args(),
            Duration::from_secs(10),
        )
        .await
        .unwrap();
    assert_eq!(slow["path"], "work/a");
    assert_eq!(slow["got"]["ms"], 1500);
}
