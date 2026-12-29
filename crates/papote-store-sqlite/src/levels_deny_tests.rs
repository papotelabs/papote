//! An Always deny item that no longer parses still denies, and a save never drops its text.

#![allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test

use super::super::SqliteStore;
use super::*;
use papote_core::approval_levels::{LevelScope, LevelStore};
use papote_core::ids::WorkspaceSlug;

fn dev() -> LevelScope {
    LevelScope::Workspace(WorkspaceSlug::parse("dev").unwrap())
}

fn item(text: &str) -> Item {
    Item::parse(text).unwrap()
}

/// A store whose `dev` list is the rows `texts`, as an older Papote may have saved them.
async fn with_rows(texts: &[&str]) -> SqliteStore {
    let store = SqliteStore::open_in_memory().unwrap();
    let texts: Vec<String> = texts.iter().map(|t| (*t).to_owned()).collect();
    store
        .run(move |conn| write_texts(conn, Some("dev"), &texts))
        .await
        .unwrap();
    store
}

async fn rows(store: &SqliteStore) -> Vec<String> {
    store
        .run(|conn| denied_texts(conn, Some("dev")))
        .await
        .unwrap()
}

#[tokio::test]
async fn an_item_that_no_longer_parses_denies_its_whole_kind_and_the_rest_is_kept() {
    // `network:` has a kind but no target: it no longer reads as an item.
    assert!(Item::parse("network:").is_err());
    let store = with_rows(&["program:docker", "network:", "program:git"]).await;
    assert_eq!(
        store.always_deny(&dev()).await.unwrap(),
        [
            item("program:docker"),
            item("network:*"),
            item("program:git")
        ]
    );
}

#[tokio::test]
async fn a_save_keeps_its_text_and_removing_what_stands_in_for_it_removes_it() {
    let store = with_rows(&["program:docker", "network:"]).await;
    // A **Never** adds an item to the list as read: the text that does not parse stays.
    let mut items = store.always_deny(&dev()).await.unwrap();
    items.push(item("program:curl"));
    store.save_always_deny(&dev(), &items).await.unwrap();
    assert_eq!(
        rows(&store).await,
        ["program:docker", "network:", "program:curl"]
    );
    assert_eq!(store.always_deny(&dev()).await.unwrap(), items);

    // The person removes `network:*` from the list: what it stood in for goes with it.
    store
        .save_always_deny(&dev(), &[item("program:docker")])
        .await
        .unwrap();
    assert_eq!(rows(&store).await, ["program:docker"]);
}

#[tokio::test]
async fn an_item_of_the_kind_written_too_stays_beside_the_text_it_reads_as() {
    let store = with_rows(&["network:", "network:*"]).await;
    let read = store.always_deny(&dev()).await.unwrap();
    assert_eq!(read, [item("network:*"), item("network:*")]);
    store.save_always_deny(&dev(), &read).await.unwrap();
    assert_eq!(rows(&store).await, ["network:", "network:*"]);
}

#[tokio::test]
async fn an_item_whose_kind_does_not_read_fails_the_list_closed_and_is_never_dropped() {
    let store = with_rows(&["program:docker", "not an item"]).await;
    let err = store.always_deny(&dev()).await.unwrap_err();
    assert!(
        matches!(&err, StoreError::Corrupt(m) if m.contains("not an item")),
        "{err:?}"
    );
    // A save (from a stale read, or a tool) keeps it: the list stays failed closed.
    store
        .save_always_deny(&dev(), &[item("program:git")])
        .await
        .unwrap();
    assert_eq!(rows(&store).await, ["program:git", "not an item"]);
    assert!(store.always_deny(&dev()).await.is_err());
}

#[tokio::test]
async fn a_new_workspace_copies_the_templates_texts_as_written() {
    use papote_core::store::Store;
    let store = SqliteStore::open_in_memory().unwrap();
    store
        .run(|conn| write_texts(conn, None, &["network:".to_owned()]))
        .await
        .unwrap();
    let ws = crate::tests::records().workspaces[0].clone();
    assert!(store.insert_workspace(&ws).await.unwrap());
    let scope = LevelScope::Workspace(ws.slug.clone());
    assert_eq!(
        store.always_deny(&scope).await.unwrap(),
        [item("network:*")]
    );
    let slug = ws.slug.to_string();
    let copied = store
        .run(move |conn| denied_texts(conn, Some(&slug)))
        .await
        .unwrap();
    assert_eq!(copied, ["network:"]);
}
