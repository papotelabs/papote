use super::*;
use crate::fakes::block_on;
use crate::link::draft::LinkDraft;
use crate::link::id::LinkSecret;
use crate::link::record::LinkAuth;
use crate::link::test_world::{World, draft, id, world};

fn create(w: &World, draft: &LinkDraft, tools: &[&str], on: bool) -> Result<Link, LinkError> {
    let tools: Vec<String> = tools.iter().map(|t| (*t).to_owned()).collect();
    let new = NewLink {
        draft,
        tools: &tools,
        workspace: on.then_some(&w.ws),
    };
    block_on(create_link(&w.ports, new))
}

#[test]
fn a_tested_draft_is_saved_with_its_secret_its_ticked_tools_and_turned_on() {
    let w = world();
    w.serve(&["search", "delete"]);
    let link = create(
        &w,
        &draft(LinkAuth::Bearer, Some("tok-123456")),
        &["search"],
        true,
    )
    .unwrap();
    assert_eq!(link.status, LinkStatus::Connected);
    assert!(link.checked_at.is_some());
    assert!(link.protocol.is_some());
    let decided: Vec<_> = link
        .tools
        .iter()
        .map(|t| (t.name.as_str(), t.on, t.approved))
        .collect();
    assert_eq!(decided, [("search", true, true), ("delete", false, true)]);
    assert_eq!(w.store.saved(&id("acme")), Some(link));
    assert_eq!(w.stored(LinkSecret::Token).as_deref(), Some("tok-123456"));
    assert_eq!(w.handed(LinkSecret::Token).as_deref(), Some("tok-123456"));
    let on = block_on(w.ports.store.on_in(&id("acme"))).unwrap();
    assert_eq!(on, std::slice::from_ref(&w.ws));
    assert!(w.published() >= 2, "saved, then turned on");
    assert_eq!(w.draft_client.ended(), [id("acme")]);
}

#[test]
fn nothing_is_left_when_the_server_cannot_be_read() {
    let w = world();
    w.draft_client.fail_list(
        &id("acme"),
        LinkError::Failed("did not answer in 10 s".into()),
    );
    let e = create(&w, &draft(LinkAuth::Bearer, Some("tok-123456")), &[], true).unwrap_err();
    assert_eq!(e, LinkError::Failed("did not answer in 10 s".into()));
    assert_eq!(w.store.saved(&id("acme")), None);
    assert_eq!(w.stored(LinkSecret::Token), None);
    assert_eq!(w.published(), 0);
}

#[test]
fn a_locked_store_saves_nothing() {
    let w = world();
    w.serve(&["search"]);
    w.secrets.set_locked(true);
    let e = create(&w, &draft(LinkAuth::Bearer, Some("tok-123456")), &[], false).unwrap_err();
    assert_eq!(e, LinkError::SecretStoreLocked);
    assert_eq!(w.store.saved(&id("acme")), None);
}

#[test]
fn the_ids_rules_hold_before_any_request() {
    let w = world();
    w.serve(&["search"]);
    w.plugins.find("acme");
    let e = create(&w, &draft(LinkAuth::None, None), &[], false).unwrap_err();
    assert_eq!(
        e,
        LinkError::field(LinkField::Id, "id taken by a plugin: acme")
    );

    let w = world();
    w.serve(&["search"]);
    w.plugins.add(&w.ws, "acme");
    // Found, so refused as a new id first.
    assert!(matches!(
        create(&w, &draft(LinkAuth::None, None), &[], true),
        Err(LinkError::InvalidField {
            field: LinkField::Id,
            ..
        })
    ));

    let w = world();
    w.serve(&["search"]);
    create(&w, &draft(LinkAuth::None, None), &[], false).unwrap();
    let again = create(&w, &draft(LinkAuth::None, None), &[], false).unwrap_err();
    assert!(
        matches!(&again, LinkError::InvalidField { field: LinkField::Id, words } if words.contains("already exists"))
    );
    assert_eq!(
        w.draft_client.probed().len(),
        1,
        "the second never connected"
    );
}

#[test]
fn a_kind_with_a_credential_needs_it_and_a_ticked_tool_must_be_listed() {
    let w = world();
    w.serve(&["search"]);
    let e = create(&w, &draft(LinkAuth::Bearer, None), &[], false).unwrap_err();
    assert_eq!(
        e,
        LinkError::field(LinkField::Secret, "enter the bearer token")
    );
    let mut header = draft(LinkAuth::Header, None);
    header.header_name = Some("X-Key".into());
    let e = create(&w, &header, &[], false).unwrap_err();
    assert_eq!(
        e,
        LinkError::field(LinkField::Secret, "enter the header's value")
    );
    assert!(w.draft_client.probed().is_empty());

    let e = create(&w, &draft(LinkAuth::None, None), &["export"], false).unwrap_err();
    assert_eq!(
        e,
        LinkError::field(LinkField::Tools, "the server does not list the tool export")
    );
    assert_eq!(w.store.saved(&id("acme")), None);
}

#[test]
fn an_unconfirmed_local_address_is_refused_with_the_address() {
    let w = world();
    let mut lab = draft(LinkAuth::None, None);
    lab.url = "https://10.0.0.5/mcp".into();
    let e = create(&w, &lab, &[], false).unwrap_err();
    assert!(
        matches!(e, LinkError::LocalAddress { address, .. } if address.to_string() == "10.0.0.5")
    );
}
