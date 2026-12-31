//! [`super::refuse_link_clash`]: a plugin is not added where an MCP link of its id is on.

use super::*;
use papote_core::fakes::block_on;
use papote_core::link::fake::FakeLinkStore;
use papote_core::link::record::{Link, LinkAuth};

fn store_with_lab_on(workspace: &WorkspaceSlug) -> FakeLinkStore {
    let lab = LinkId::parse("lab").unwrap();
    let link = Link::new(
        lab.clone(),
        "Lab server".into(),
        "https://lab.example/mcp".into(),
        LinkAuth::None,
    );
    let store = FakeLinkStore::with([link]);
    block_on(store.set_enabled(workspace, &lab, true)).unwrap();
    store
}

#[test]
fn a_plugin_named_like_a_link_on_here_is_refused_as_a_conflict() {
    let ws = WorkspaceSlug::parse("dev").unwrap();
    let store = store_with_lab_on(&ws);
    let e = block_on(refuse_link_clash(&store, &ws, "lab")).unwrap_err();
    assert_eq!(e.code, codes::CONFLICT);
    assert!(e.message.contains("MCP link lab"), "{}", e.message);
    let data = e.data.unwrap();
    assert_eq!(data["reason"], "conflict");
    assert_eq!(data["with"], json!({ "id": "lab", "name": "Lab server" }));
    assert_eq!(data["plugin"]["id"], "lab");
}

#[test]
fn another_id_or_another_workspace_is_not_refused() {
    let ws = WorkspaceSlug::parse("dev").unwrap();
    let other = WorkspaceSlug::parse("other").unwrap();
    let store = store_with_lab_on(&ws);
    assert!(block_on(refuse_link_clash(&store, &ws, "git")).is_ok());
    assert!(block_on(refuse_link_clash(&store, &other, "lab")).is_ok());
    assert!(block_on(refuse_link_clash(&store, &ws, "Not An Id")).is_ok());
}
