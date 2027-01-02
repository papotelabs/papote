//! The items plugins attach to a conversation ([`papote_core::conversation_meta`]): kept in
//! the header's body, written only through `ChangeSet::conversation_meta`.

use super::SqliteStore;
use crate::tests::records;
use papote_core::conversation_meta::{MetaInput, MetaItem};
use papote_core::plugin::names::PluginId;
use papote_core::store::{ChangeSet, Store};
use serde_json::json;

fn item(key: &str, state: &str) -> MetaItem {
    let input = json!({
        "key": key, "kind": "pull-request", "label": "#1", "state": state,
        "url": "https://github.com/o/r/pull/1",
        "data": { "number": 1 },
        "actions": [{ "id": "show-changes", "label": "Show changes", "command": "show-pr" }],
    });
    MetaInput::parse(&input)
        .unwrap()
        .into_item(&PluginId::parse("git").unwrap())
        .unwrap()
}

async fn saved() -> (SqliteStore, papote_core::ids::ConversationId) {
    let store = SqliteStore::open_in_memory().unwrap();
    let changes = records();
    let id = changes.conversations[0].id.clone();
    store.commit(changes).await.unwrap();
    (store, id)
}

async fn set(store: &SqliteStore, id: &papote_core::ids::ConversationId, items: Vec<MetaItem>) {
    store
        .commit(ChangeSet {
            conversation_meta: vec![(id.clone(), items)],
            ..Default::default()
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn items_round_trip_with_the_conversation_in_every_reader() {
    let (store, id) = saved().await;
    let items = vec![item("pr:o/r#1", "open")];
    set(&store, &id, items.clone()).await;
    assert_eq!(store.conversation(&id).await.unwrap().unwrap().meta, items);
    let ws = papote_core::ids::WorkspaceSlug::parse("dev").unwrap();
    assert_eq!(store.conversations(&ws).await.unwrap()[0].meta, items);
    assert_eq!(store.all_conversations().await.unwrap()[0].meta, items);
}

#[tokio::test]
async fn a_saved_header_never_changes_the_items() {
    let (store, id) = saved().await;
    let items = vec![item("pr:o/r#1", "open")];
    set(&store, &id, items.clone()).await;
    // The loop saves a header it loaded before the items were set, and one claiming others.
    let mut stale = records().conversations.remove(0);
    stale.title = "Renamed".into();
    store
        .commit(ChangeSet {
            conversations: vec![stale.clone()],
            ..Default::default()
        })
        .await
        .unwrap();
    stale.meta = vec![item("other", "closed")];
    store
        .commit(ChangeSet {
            conversations: vec![stale],
            ..Default::default()
        })
        .await
        .unwrap();
    let now = store.conversation(&id).await.unwrap().unwrap();
    assert_eq!((now.title.as_str(), now.meta), ("Renamed", items));
}

#[tokio::test]
async fn a_list_replaces_the_one_before_and_empty_removes_it() {
    let (store, id) = saved().await;
    set(&store, &id, vec![item("a", "open")]).await;
    let replaced = vec![item("a", "merged"), item("b", "open")];
    set(&store, &id, replaced.clone()).await;
    assert_eq!(
        store.conversation(&id).await.unwrap().unwrap().meta,
        replaced
    );
    set(&store, &id, Vec::new()).await;
    assert!(
        store
            .conversation(&id)
            .await
            .unwrap()
            .unwrap()
            .meta
            .is_empty()
    );
    // And a header saved after still has none.
    store.commit(records()).await.unwrap();
    assert!(
        store
            .conversation(&id)
            .await
            .unwrap()
            .unwrap()
            .meta
            .is_empty()
    );
}

#[tokio::test]
async fn items_for_a_conversation_that_is_not_there_are_ignored() {
    let (store, _) = saved().await;
    let gone = papote_core::ids::ConversationId::parse(&format!("c_{:026}", 99)).unwrap();
    set(&store, &gone, vec![item("a", "open")]).await;
    assert!(store.conversation(&gone).await.unwrap().is_none());
}

#[tokio::test]
async fn items_survive_a_reopened_file() {
    let dir = std::env::temp_dir().join(format!("papote-meta-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("store.db");
    let changes = records();
    let id = changes.conversations[0].id.clone();
    let items = vec![item("a", "open")];
    {
        let store = SqliteStore::open(&path).unwrap();
        store.commit(changes).await.unwrap();
        set(&store, &id, items.clone()).await;
    }
    let reopened = SqliteStore::open(&path).unwrap();
    assert_eq!(
        reopened.conversation(&id).await.unwrap().unwrap().meta,
        items
    );
    drop(reopened);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The title of the prepared conversation a conversation started from is kept in the header's
/// body like its other optional fields: no migration, and an older row loads none.
#[tokio::test]
async fn the_preset_title_is_kept_and_an_older_row_has_none() {
    let store = SqliteStore::open_in_memory().unwrap();
    let mut changes = records();
    changes.conversations[0].preset_title = Some("Review ticket".into());
    let id = changes.conversations[0].id.clone();
    store.commit(changes).await.unwrap();
    let saved = store.conversation(&id).await.unwrap().unwrap();
    assert_eq!(saved.preset_title.as_deref(), Some("Review ticket"));
    store
        .conn
        .lock()
        .unwrap()
        .execute(
            "UPDATE conversations SET body = json_remove(body, '$.presetTitle') WHERE id = ?1",
            [id.as_str()],
        )
        .unwrap();
    let old = store.conversation(&id).await.unwrap().unwrap();
    assert_eq!(old.preset_title, None);
    assert_eq!(old.title, saved.title);
}
