//! `terminal.list_sessions` names an agent's session by its conversation's title, read from
//! the store at each listing (wiki: Terminal plugin, The person's control).

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::tests::{A, AGENT_A, AGENT_B, B, PERSON, rig};
use crate::terminal_titles::StoreTitles;
use papote_core::conversation::Conversation;
use papote_core::fakes::MemoryStore;
use papote_core::store::{ChangeSet, Store};
use serde_json::json;
use std::sync::Arc;

/// Saves conversation `id` titled `title` in `store`, as the first message or a rename does.
async fn save(store: &MemoryStore, id: &str, title: &str) {
    let conversation: Conversation = serde_json::from_value(json!({
        "id": id, "workspace": "main", "title": title, "state": "your-turn",
        "provider": "anthropic", "model": "m", "costMicros": 0, "createdAt": 1, "updatedAt": 1,
    }))
    .unwrap();
    let changes = ChangeSet {
        conversations: vec![conversation],
        ..ChangeSet::default()
    };
    store.commit(changes).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agents_session_carries_its_conversations_title_renamed_or_absent() {
    let store = Arc::new(MemoryStore::default());
    let mut rig = rig(true);
    rig.access.link.titles = Arc::new(StoreTitles(store.clone()));
    save(&store, A, "Fix the\u{1b} build\n").await;
    save(&store, B, "").await;
    let a = rig.agent_create(AGENT_A, A, json!({})).await.unwrap();
    let b = rig.agent_create(AGENT_B, B, json!({})).await.unwrap();

    let listed = rig.sessions(PERSON, false).await;
    assert_eq!(
        listed[0]["owner"],
        json!({ "kind": "agent", "conversation": A, "title": "Fix the build" }),
        "titled, control characters dropped"
    );
    assert_eq!(
        listed[1]["owner"],
        json!({ "kind": "agent", "conversation": B }),
        "no title: none given"
    );
    // Another agent sees it the same way, without access to it.
    let seen_by_b = rig.sessions(AGENT_B, true).await;
    assert_eq!(seen_by_b[0]["owner"]["title"], "Fix the build");

    save(&store, A, &format!("Renamed {}", "x".repeat(80))).await;
    let renamed = &rig.sessions(PERSON, false).await[0]["owner"]["title"];
    let renamed = renamed.as_str().unwrap();
    assert!(renamed.starts_with("Renamed x"), "{renamed}");
    assert_eq!(renamed.chars().count(), 60, "capped");

    rig.close(AGENT_A, &a["session"]).await.unwrap();
    rig.close(AGENT_B, &b["session"]).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn without_a_readable_title_the_owner_has_none() {
    // The default link reads no titles; a conversation the store lacks has none either.
    let rig = rig(true);
    let made = rig.agent_create(AGENT_A, A, json!({})).await.unwrap();
    assert_eq!(
        rig.sessions(PERSON, false).await[0]["owner"],
        json!({ "kind": "agent", "conversation": A })
    );
    rig.close(AGENT_A, &made["session"]).await.unwrap();

    let rig = rig_with_empty_store();
    let made = rig.agent_create(AGENT_A, A, json!({})).await.unwrap();
    assert!(
        rig.sessions(PERSON, false).await[0]["owner"]
            .get("title")
            .is_none()
    );
    rig.close(AGENT_A, &made["session"]).await.unwrap();
}

fn rig_with_empty_store() -> super::tests::Rig {
    let mut rig = rig(true);
    rig.access.link.titles = Arc::new(StoreTitles(Arc::new(MemoryStore::default())));
    rig
}
