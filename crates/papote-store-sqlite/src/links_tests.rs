use super::*;
use papote_core::conversation::{Workspace, WorkspaceSettings};
use papote_core::link::record::{Era, LinkAuth, LinkProtocol, LinkStatus, ToolHints};
use papote_core::permission_items::Size;
use papote_core::store::{ChangeSet, Store};
use papote_core::time::Timestamp;
use serde_json::json;

fn id(text: &str) -> LinkId {
    LinkId::parse(text).unwrap()
}

fn ws(slug: &str) -> WorkspaceSlug {
    WorkspaceSlug::parse(slug).unwrap()
}

fn tool(name: &str) -> LinkTool {
    LinkTool {
        server_name: name.into(),
        name: name.replace(' ', "_"),
        title: None,
        description: format!("Does {name}."),
        input_schema: json!({ "type": "object" }),
        hints: ToolHints::default(),
        hash: "ab".repeat(32),
        approved: true,
        on: true,
        size: Size::Large,
    }
}

/// A link as one is inserted by hand: connected, its protocol known, two tools.
fn acme() -> Link {
    let mut link = Link::new(
        id("acme"),
        "Acme".into(),
        "https://mcp.acme.example/mcp".into(),
        LinkAuth::Bearer,
    );
    link.tools = vec![tool("search"), tool("get page")];
    link.status = LinkStatus::Connected;
    link.checked_at = Some(Timestamp(42));
    link.protocol = Some(LinkProtocol {
        era: Era::Legacy,
        version: "2025-06-18".into(),
    });
    link
}

#[tokio::test]
async fn a_link_and_its_tools_round_trip_in_the_servers_order() {
    let store = SqliteStore::open_in_memory().unwrap();
    assert_eq!(store.link(&id("acme")).await.unwrap(), None);
    store.put(acme()).await.unwrap();
    assert_eq!(store.link(&id("acme")).await.unwrap(), Some(acme()));

    let mut fewer = acme();
    fewer.tools = vec![tool("get page")];
    fewer.status = LinkStatus::Failing {
        reason: "did not answer in 10 s".into(),
    };
    store.put(fewer.clone()).await.unwrap();
    assert_eq!(store.links().await.unwrap(), [fewer], "replaced whole");
}

#[tokio::test]
async fn a_link_is_turned_on_per_workspace_with_its_allowed_tools() {
    let store = SqliteStore::open_in_memory().unwrap();
    let (dev, other) = (ws("dev"), ws("other"));
    assert_eq!(
        store.set_enabled(&dev, &id("acme"), true).await,
        Err(LinkError::NotFound(id("acme"))),
        "only a saved link"
    );
    store.put(acme()).await.unwrap();
    store.set_enabled(&dev, &id("acme"), true).await.unwrap();
    assert_eq!(
        store.allow_tool(&other, &id("acme"), "search").await,
        Err(LinkError::NotFound(id("acme"))),
        "not on there"
    );
    store.allow_tool(&dev, &id("acme"), "search").await.unwrap();
    // Turning it on again keeps what was allowed.
    store.set_enabled(&dev, &id("acme"), true).await.unwrap();
    let rows = store.enabled(&dev).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].link, id("acme"));
    assert_eq!(rows[0].allowed_tools, BTreeSet::from(["search".to_owned()]));
    assert!(store.enabled(&other).await.unwrap().is_empty());

    store.set_enabled(&dev, &id("acme"), false).await.unwrap();
    store.set_enabled(&dev, &id("acme"), true).await.unwrap();
    let rows = store.enabled(&dev).await.unwrap();
    assert!(rows[0].allowed_tools.is_empty(), "off forgets them");
}

#[tokio::test]
async fn disallowed_tools_leave_every_workspace_and_the_rest_stay() {
    let store = SqliteStore::open_in_memory().unwrap();
    store.put(acme()).await.unwrap();
    let (dev, other) = (ws("dev"), ws("other"));
    for w in [&dev, &other] {
        store.set_enabled(w, &id("acme"), true).await.unwrap();
        for t in ["search", "get_page"] {
            store.allow_tool(w, &id("acme"), t).await.unwrap();
        }
    }
    let lost = ["get_page".to_owned(), "gone".to_owned()];
    store.disallow_tools(&id("acme"), &lost).await.unwrap();
    for w in [&dev, &other] {
        let rows = store.enabled(w).await.unwrap();
        assert_eq!(rows[0].allowed_tools, BTreeSet::from(["search".to_owned()]));
    }
    // A link on nowhere, or nothing to take away, is no error.
    store.disallow_tools(&id("nowhere"), &lost).await.unwrap();
    store.disallow_tools(&id("acme"), &[]).await.unwrap();
}

#[tokio::test]
async fn removing_a_link_or_a_workspace_removes_its_rows() {
    let store = SqliteStore::open_in_memory().unwrap();
    let mut notes = acme();
    notes.id = id("notes");
    store.put(acme()).await.unwrap();
    store.put(notes).await.unwrap();
    for slug in ["dev", "other"] {
        let workspace = Workspace {
            slug: ws(slug),
            name: slug.into(),
            settings: WorkspaceSettings::default(),
            folder: None,
            avatar: None,
        };
        store
            .commit(ChangeSet {
                workspaces: vec![workspace],
                ..Default::default()
            })
            .await
            .unwrap();
        for link in ["acme", "notes"] {
            store.set_enabled(&ws(slug), &id(link), true).await.unwrap();
        }
    }
    assert_eq!(
        store.on_in(&id("acme")).await.unwrap(),
        [ws("dev"), ws("other")]
    );
    store.remove(&id("acme")).await.unwrap();
    store.remove(&id("acme")).await.unwrap();
    assert!(store.on_in(&id("acme")).await.unwrap().is_empty());
    assert_eq!(store.link(&id("acme")).await.unwrap(), None);
    let left = store.enabled(&ws("other")).await.unwrap();
    assert_eq!(
        left.iter().map(|r| r.link.clone()).collect::<Vec<_>>(),
        [id("notes")]
    );

    store
        .delete_workspace(&ws("dev"), Timestamp(7))
        .await
        .unwrap();
    assert!(store.enabled(&ws("dev")).await.unwrap().is_empty());
    assert_eq!(store.enabled(&ws("other")).await.unwrap().len(), 1);
    assert_eq!(store.on_in(&id("notes")).await.unwrap(), [ws("other")]);
    assert_eq!(store.links().await.unwrap().len(), 1, "the link stays");
}

#[tokio::test]
async fn links_survive_a_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("papote.db");
    let store = SqliteStore::open(&path).unwrap();
    store.put(acme()).await.unwrap();
    store
        .set_enabled(&ws("dev"), &id("acme"), true)
        .await
        .unwrap();
    drop(store);
    let again = SqliteStore::open(&path).unwrap();
    assert_eq!(again.link(&id("acme")).await.unwrap(), Some(acme()));
    assert_eq!(again.enabled(&ws("dev")).await.unwrap().len(), 1);
}
