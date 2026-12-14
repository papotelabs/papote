use super::*;
use crate::fakes::block_on;
use crate::link::fake::FakeMcpClient;
use crate::link::record::LinkAuth;
use crate::link::test_world::{World, draft, id, world};
use crate::secret_store::SecretText;

/// `acme` added with a bearer token, its tool `search` on, on in `dev`.
fn added() -> World {
    let w = world();
    w.serve(&["search", "delete"]);
    let tools = ["search".to_owned()];
    let d = draft(LinkAuth::Bearer, Some("tok-123456"));
    block_on(w.admin.add(&d, &tools, Some(&w.ws))).unwrap();
    w
}

#[test]
fn the_list_shows_where_each_link_is_on_and_which_secrets_are_set() {
    let w = added();
    let list = block_on(w.admin.list()).unwrap();
    assert_eq!(list.links.len(), 1);
    let view = &list.links[0];
    assert_eq!(view.on, std::slice::from_ref(&w.ws));
    let set = view.secrets.unwrap();
    assert!(set.token && !set.header && !set.oauth);
    let json = serde_json::to_value(view).unwrap();
    assert_eq!(json["id"], "acme", "the record is flattened");
    assert_eq!(json["secrets"]["token"], true);
    assert!(!json.to_string().contains("tok-123456"), "never a value");

    w.secrets.set_locked(true);
    let locked = block_on(w.admin.list()).unwrap();
    assert_eq!(locked.links[0].secrets, None, "unknown while locked");
}

#[test]
fn every_change_publishes_the_topic() {
    let w = added();
    let before = w.published();
    block_on(
        w.admin
            .set_tool(&id("acme"), "delete", ToolChange::default()),
    )
    .unwrap();
    assert_eq!(w.published(), before + 1);
    let (topic, op) = w.sink.ops().pop().unwrap();
    assert_eq!(topic, crate::view::Topic::McpLinks);
    let op = serde_json::to_value(op).unwrap();
    assert_eq!(op["path"], serde_json::json!(["links"]));
    assert_eq!(op["value"][0]["id"], "acme");
}

#[test]
fn a_tools_switch_size_and_approval_are_the_persons() {
    let w = added();
    let change = ToolChange {
        on: Some(true),
        size: Some(Size::Small),
        approve: Some(false),
    };
    let view = block_on(w.admin.set_tool(&id("acme"), "delete", change)).unwrap();
    let delete = view.link.tools.iter().find(|t| t.name == "delete").unwrap();
    assert_eq!(
        (delete.on, delete.size, delete.approved),
        (true, Size::Small, false)
    );
    assert!(!delete.offered());
    let e = block_on(w.admin.set_tool(&id("acme"), "export", change)).unwrap_err();
    assert!(matches!(e, LinkError::Invalid(_)));
    let e = block_on(w.admin.set_tool(&id("nope"), "x", change)).unwrap_err();
    assert_eq!(e, LinkError::NotFound(id("nope")));
}

#[test]
fn turning_a_link_off_in_its_last_workspace_ends_its_session() {
    let w = added();
    let other = WorkspaceSlug::parse("other").unwrap();
    let view = block_on(w.admin.enable(&other, &id("acme"), true)).unwrap();
    assert_eq!(view.on, [w.ws.clone(), other.clone()]);
    block_on(w.admin.enable(&w.ws, &id("acme"), false)).unwrap();
    assert!(w.client.ended().is_empty(), "still on elsewhere");
    let view = block_on(w.admin.enable(&other, &id("acme"), false)).unwrap();
    assert!(view.on.is_empty());
    assert_eq!(w.client.ended(), [id("acme")]);
}

#[test]
fn disconnecting_every_link_ends_its_session_and_keeps_all_that_is_saved() {
    let w = added();
    let saved = w.store.saved(&id("acme"));
    let (published, listed) = (w.published(), w.client.listed());
    let closed = w.admin.close();
    block_on(w.admin.disconnect_all(closed)).unwrap();
    assert_eq!(w.client.ended(), [id("acme")]);
    // The MCP servers feature turned off changes no record: turned on again, the link is as
    // it was, on where it was, with its secret.
    assert_eq!(w.store.saved(&id("acme")), saved);
    assert_eq!(
        block_on(w.ports.store.on_in(&id("acme"))).unwrap(),
        std::slice::from_ref(&w.ws)
    );
    assert_eq!(w.stored(LinkSecret::Token).as_deref(), Some("tok-123456"));
    assert_eq!(w.published(), published, "nothing changed on the topic");
    assert_eq!(w.client.listed(), listed, "no server was read again");

    // Closed until turned on again: no read reaches the server, nor makes a session.
    let e = block_on(w.admin.check(&id("acme"))).unwrap_err();
    assert_eq!(
        e,
        LinkError::Refused(crate::link_mcp::MCP_SERVERS_OFF.into())
    );
    assert_eq!(w.client.listed(), listed, "refused before the server");
    w.admin.reopen();
    block_on(w.admin.check(&id("acme"))).unwrap();
    assert!(w.client.listed().len() > listed.len(), "read again once on");
}

#[test]
fn a_sweep_that_runs_after_the_feature_is_on_again_leaves_the_links_working() {
    let w = added();
    let closed = w.admin.close();
    // Turned on again before the background sweep ran.
    w.admin.reopen();
    block_on(w.admin.disconnect_all(closed)).unwrap();
    assert!(
        w.client.ended().is_empty(),
        "no session ended once on again"
    );
    let listed = w.client.listed();
    block_on(w.admin.check(&id("acme"))).unwrap();
    assert!(
        w.client.listed().len() > listed.len(),
        "still open: read again"
    );
}

#[test]
fn a_link_cannot_be_on_beside_a_plugin_of_its_id() {
    let w = added();
    let other = WorkspaceSlug::parse("other").unwrap();
    w.plugins.add(&other, "acme");
    let e = block_on(w.admin.enable(&other, &id("acme"), true)).unwrap_err();
    assert!(matches!(&e, LinkError::Refused(why) if why.contains("plugin acme")));
    // Off is never refused.
    block_on(w.admin.enable(&other, &id("acme"), false)).unwrap();
    let e = block_on(w.admin.enable(&other, &id("nope"), true)).unwrap_err();
    assert_eq!(e, LinkError::NotFound(id("nope")));
}

#[test]
fn removing_a_link_removes_its_secrets_session_and_rows() {
    let w = added();
    w.secrets.set_locked(true);
    let e = block_on(w.admin.remove(&id("acme"))).unwrap_err();
    assert_eq!(e, LinkError::SecretStoreLocked);
    assert!(w.store.saved(&id("acme")).is_some(), "nothing removed");
    w.secrets.set_locked(false);

    block_on(w.admin.remove(&id("acme"))).unwrap();
    assert_eq!(w.store.saved(&id("acme")), None);
    assert_eq!(w.stored(LinkSecret::Token), None);
    assert!(
        block_on(w.ports.store.on_in(&id("acme")))
            .unwrap()
            .is_empty()
    );
    assert_eq!(w.client.ended(), [id("acme")]);
    assert!(block_on(w.admin.list()).unwrap().links.is_empty());
    let e = block_on(w.admin.remove(&id("acme"))).unwrap_err();
    assert_eq!(e, LinkError::NotFound(id("acme")));
}

#[test]
fn an_edit_that_changes_the_connection_reads_the_link_again() {
    let w = added();
    let mut edit = draft(LinkAuth::Bearer, None);
    edit.name = "Acme search".into();
    edit.call_timeout_seconds = Some(120);
    let view = block_on(w.admin.update(&edit)).unwrap();
    assert_eq!(view.link.name, "Acme search");
    assert_eq!(view.link.call_timeout_seconds, 120);
    assert!(w.client.probed().is_empty(), "a name alone reads nothing");
    assert_eq!(w.stored(LinkSecret::Token).as_deref(), Some("tok-123456"));

    edit.url = "https://mcp.acme.example/v2/mcp".into();
    let view = block_on(w.admin.update(&edit)).unwrap();
    assert_eq!(view.link.status, LinkStatus::Connected, "read again");
    assert_eq!(w.client.ended(), [id("acme")]);
    let search = view.link.tools.iter().find(|t| t.name == "search").unwrap();
    assert!(search.offered(), "the person's decisions stay");
}

#[test]
fn a_token_is_not_carried_to_another_server_or_kind() {
    let w = added();
    let mut moved = draft(LinkAuth::Bearer, None);
    moved.url = "https://elsewhere.example/mcp".into();
    let e = block_on(w.admin.update(&moved)).unwrap_err();
    assert_eq!(
        e,
        LinkError::field(LinkField::Secret, "enter the bearer token")
    );

    moved.secret = Some(SecretText::new("new-token-1"));
    block_on(w.admin.update(&moved)).unwrap();
    assert_eq!(w.stored(LinkSecret::Token).as_deref(), Some("new-token-1"));

    let mut header = draft(LinkAuth::Header, Some("header-value"));
    header.header_name = Some("X-Key".into());
    block_on(w.admin.update(&header)).unwrap();
    assert_eq!(
        w.stored(LinkSecret::Header).as_deref(),
        Some("header-value")
    );
    assert_eq!(
        w.stored(LinkSecret::Token),
        None,
        "the old kind's is cleared"
    );

    let none = draft(LinkAuth::None, None);
    let view = block_on(w.admin.update(&none)).unwrap();
    assert_eq!(w.stored(LinkSecret::Header), None);
    assert_eq!(view.secrets, Some(Default::default()));

    let e = block_on(w.admin.update(&LinkDraft {
        id: "nope".into(),
        ..none
    }))
    .unwrap_err();
    assert_eq!(e, LinkError::NotFound(id("nope")));
}

#[test]
fn the_rows_test_saves_what_the_server_answered() {
    let w = added();
    w.client.fail_list(
        &id("acme"),
        LinkError::Failed("did not answer in 10 s".into()),
    );
    let view = block_on(w.admin.check(&id("acme"))).unwrap();
    assert_eq!(
        view.link.status,
        LinkStatus::Failing {
            reason: "did not answer in 10 s".into()
        }
    );
    let e = block_on(w.admin.check(&id("nope"))).unwrap_err();
    assert_eq!(e, LinkError::NotFound(id("nope")));
}

#[test]
fn a_locked_store_is_an_error_of_the_check() {
    let w = added();
    let client = std::sync::Arc::new(FakeMcpClient::default());
    client.set_probe(&id("acme"), Err(LinkError::SecretStoreLocked));
    let registry = std::sync::Arc::new(LinkRegistry::new(
        w.ports.store.clone(),
        client.clone(),
        w.ports.clock.clone(),
    ));
    let admin = LinkAdmin::new(w.ports.clone(), client, registry);
    // A new address forgets the protocol, so the reading probes first.
    let mut edit = draft(LinkAuth::Bearer, None);
    edit.url = "https://mcp.acme.example/v2".into();
    let e = block_on(admin.update(&edit)).unwrap_err();
    assert_eq!(e, LinkError::SecretStoreLocked);
    let e = block_on(admin.check(&id("acme"))).unwrap_err();
    assert_eq!(e, LinkError::SecretStoreLocked);
}
