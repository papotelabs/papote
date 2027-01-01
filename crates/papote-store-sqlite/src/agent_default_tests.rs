//! The agent defaults kept per workspace.

use super::SqliteStore;
use papote_core::agent_default::AgentDefault;
use papote_core::ids::WorkspaceSlug;
use papote_core::store::Store;

#[tokio::test]
async fn the_general_agent_default_is_kept_per_workspace_replaced_and_cleared() {
    let store = SqliteStore::open_in_memory().unwrap();
    let dev = WorkspaceSlug::parse("dev").unwrap();
    let other = WorkspaceSlug::parse("other").unwrap();
    let parse = |v| serde_json::from_value::<AgentDefault>(v).unwrap();
    assert_eq!(store.general_agent_default(&dev).await.unwrap(), None);
    let first = parse(serde_json::json!({ "provider": "anthropic" }));
    let second = parse(serde_json::json!({ "effort": "low", "approvalMode": "never" }));
    store
        .set_general_agent_default(&dev, Some(first))
        .await
        .unwrap();
    store
        .set_general_agent_default(&dev, Some(second.clone()))
        .await
        .unwrap();
    assert_eq!(
        store.general_agent_default(&dev).await.unwrap(),
        Some(second)
    );
    assert_eq!(store.general_agent_default(&other).await.unwrap(), None);
    store.set_general_agent_default(&dev, None).await.unwrap();
    assert_eq!(store.general_agent_default(&dev).await.unwrap(), None);
}

#[tokio::test]
async fn agent_defaults_are_kept_per_workspace_replaced_and_cleared() {
    let store = SqliteStore::open_in_memory().unwrap();
    let dev = WorkspaceSlug::parse("dev").unwrap();
    let other = WorkspaceSlug::parse("other").unwrap();
    let parse = |v| serde_json::from_value::<AgentDefault>(v).unwrap();
    let first = parse(serde_json::json!({ "provider": "anthropic", "model": "m" }));
    let second = parse(serde_json::json!({ "provider": "anthropic", "effort": "low" }));
    store
        .set_agent_default(&dev, "assistant", Some(first))
        .await
        .unwrap();
    store
        .set_agent_default(&dev, "assistant", Some(second.clone()))
        .await
        .unwrap();
    store
        .set_agent_default(&dev, "git.engineer", Some(second.clone()))
        .await
        .unwrap();
    let saved = store.agent_defaults(&dev).await.unwrap();
    assert_eq!(saved.len(), 2);
    assert_eq!(saved["assistant"], second, "replaced, not added");
    assert!(store.agent_defaults(&other).await.unwrap().is_empty());
    store
        .set_agent_default(&dev, "assistant", None)
        .await
        .unwrap();
    let saved = store.agent_defaults(&dev).await.unwrap();
    assert_eq!(saved.keys().collect::<Vec<_>>(), ["git.engineer"]);
    // Clearing what is not there is not an error.
    store
        .set_agent_default(&other, "assistant", None)
        .await
        .unwrap();
}
