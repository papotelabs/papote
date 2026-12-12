use super::*;
use crate::fakes::block_on;
use crate::link::local::LocalKind;
use crate::link::test_world::{World, draft, id, world};

fn test(w: &World, draft: &LinkDraft) -> Result<DraftTest, LinkError> {
    block_on(w.admin.test(draft))
}

#[test]
fn a_test_lists_the_tools_and_creates_nothing() {
    let w = world();
    w.serve(&["search", "get page"]);
    let DraftTest::Connected {
        protocol,
        server_name,
        tools,
        faults,
        ..
    } = test(&w, &draft(LinkAuth::Bearer, Some("tok-123456"))).unwrap()
    else {
        panic!("connected");
    };
    assert_eq!(protocol.version, "2026-07-28");
    assert_eq!(server_name.as_deref(), Some("fake"));
    let names: Vec<_> = tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["search", "get_page"]);
    assert!(
        tools.iter().all(|t| !t.on && !t.approved),
        "nothing decided yet"
    );
    assert!(faults.is_empty());
    assert_eq!(w.store.saved(&id("acme")), None, "no link");
    assert_eq!(
        w.stored(LinkSecret::Token),
        None,
        "the secret is not stored"
    );
    assert_eq!(w.published(), 0);
    assert_eq!(w.draft_client.ended(), [id("acme")], "its session ends");
}

#[test]
fn the_secret_of_a_draft_reaches_its_own_client_only() {
    let w = world();
    w.serve(&["search"]);
    block_on(w.secrets.put(
        &id("acme"),
        LinkSecret::Token,
        Some(&SecretText::new("saved-token")),
    ))
    .unwrap();
    test(&w, &draft(LinkAuth::Bearer, Some("typed-token"))).unwrap();
    assert_eq!(w.handed(LinkSecret::Token).as_deref(), Some("typed-token"));
    assert_eq!(w.handed(LinkSecret::Header), None);
    assert_eq!(
        w.stored(LinkSecret::Token).as_deref(),
        Some("saved-token"),
        "the store is not touched"
    );

    // Without a typed one, a saved token is never sent to an address being tried.
    test(&w, &draft(LinkAuth::Bearer, None)).unwrap();
    assert_eq!(w.handed(LinkSecret::Token), None);
    let handed = w.handed.lock().unwrap().last().cloned().unwrap();
    let put = block_on(handed.put(&id("acme"), LinkSecret::Token, None));
    assert!(matches!(put, Err(LinkError::Invalid(_))), "writes nothing");
}

#[test]
fn a_local_address_asks_for_confirmation_before_any_request() {
    let w = world();
    w.serve(&["search"]);
    let mut lab = draft(LinkAuth::None, None);
    lab.url = "http://localhost:8080/mcp".into();
    let answer = test(&w, &lab).unwrap();
    let DraftTest::NeedsConfirmation { local } = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(local.address, "127.0.0.1".parse::<IpAddr>().unwrap());
    assert_eq!(local.kind, LocalKind::Loopback);
    assert!(w.draft_client.probed().is_empty(), "nothing was sent");

    lab.local_address = Some(local.address);
    assert!(matches!(test(&w, &lab), Ok(DraftTest::Connected { .. })));
}

#[test]
fn a_name_that_resolves_to_a_local_address_asks_for_it_too() {
    let w = world();
    let address: IpAddr = "10.0.0.5".parse().unwrap();
    w.draft_client.set_probe(
        &id("acme"),
        Err(LinkError::LocalAddress {
            address,
            words: "lab.example resolves to 10.0.0.5".into(),
        }),
    );
    let answer = test(&w, &draft(LinkAuth::None, None)).unwrap();
    let DraftTest::NeedsConfirmation { local } = answer else {
        panic!("{answer:?}");
    };
    assert_eq!((local.address, local.kind), (address, LocalKind::Private));
}

#[test]
fn what_the_server_answered_is_an_outcome_and_a_bad_draft_an_error() {
    let w = world();
    w.draft_client.set_probe(
        &id("acme"),
        Err(LinkError::NeedsSignIn(
            "no token is set for this link".into(),
        )),
    );
    let answer = test(&w, &draft(LinkAuth::Bearer, None)).unwrap();
    assert!(
        matches!(answer, DraftTest::NeedsSignIn { .. }),
        "{answer:?}"
    );
    w.draft_client.set_probe(
        &id("acme"),
        Err(LinkError::Failed("did not answer in 10 s".into())),
    );
    let answer = test(&w, &draft(LinkAuth::None, None)).unwrap();
    assert_eq!(
        answer,
        DraftTest::Failed {
            reason: "did not answer in 10 s".into()
        }
    );

    let mut bad = draft(LinkAuth::None, None);
    bad.url = "https://mcp.acme.example/mcp?key=1".into();
    let e = test(&w, &bad).unwrap_err();
    assert!(
        matches!(&e, LinkError::InvalidField { field: LinkField::Url, words } if words.contains("bearer token")),
        "{e:?}"
    );
    bad = draft(LinkAuth::None, None);
    bad.id = "Acme".into();
    assert!(
        matches!(test(&w, &bad), Err(LinkError::InvalidField { field: LinkField::Id, words }) if words.starts_with("invalid id"))
    );
    bad = draft(LinkAuth::Bearer, Some("two\nlines"));
    assert!(matches!(
        test(&w, &bad),
        Err(LinkError::InvalidField {
            field: LinkField::Secret,
            ..
        })
    ));
    bad = draft(LinkAuth::None, None);
    bad.url = "https://169.254.169.254/".into();
    bad.local_address = Some("169.254.169.254".parse().unwrap());
    assert!(
        matches!(
            test(&w, &bad),
            Err(LinkError::InvalidField {
                field: LinkField::Url,
                ..
            })
        ),
        "never"
    );
}

#[test]
fn a_draft_reads_from_the_wire_and_never_back() {
    let read: LinkDraft = serde_json::from_value(serde_json::json!({
        "id": "lab", "name": "Lab", "url": "https://10.0.0.5/mcp", "auth": "header",
        "headerName": "X-Key", "localAddress": "10.0.0.5", "secret": "value-123"
    }))
    .unwrap();
    assert_eq!(read.local_address, Some("10.0.0.5".parse().unwrap()));
    assert_eq!(
        read.typed_secret().map(SecretText::expose),
        Some("value-123")
    );
    assert!(!format!("{read:?}").contains("value-123"), "redacted");
    let link = draft_link(&read).unwrap();
    assert_eq!(link.header_name.as_deref(), Some("X-Key"));
    let unknown = serde_json::from_value::<LinkDraft>(serde_json::json!({
        "id": "lab", "name": "Lab", "url": "https://a.example/", "auth": "none", "tools": []
    }));
    assert!(unknown.is_err(), "unknown fields refused");
}

#[test]
fn a_typed_client_id_is_carried_over_for_oauth_only() {
    let mut oauth = draft(LinkAuth::OAuth, None);
    oauth.client_id = Some("papote-desktop".into());
    let link = draft_link(&oauth).unwrap();
    assert_eq!(link.client_id.as_deref(), Some("papote-desktop"));
    let mut bearer = draft(LinkAuth::Bearer, None);
    bearer.client_id = Some("papote-desktop".into());
    assert!(matches!(
        draft_link(&bearer),
        Err(LinkError::InvalidField {
            field: LinkField::ClientId,
            ..
        })
    ));
    let typed: LinkDraft = serde_json::from_value(serde_json::json!({
        "id": "acme", "name": "Acme", "url": "https://mcp.acme.example/mcp",
        "auth": "oauth", "clientId": "c-1"
    }))
    .unwrap();
    assert_eq!(typed.client_id.as_deref(), Some("c-1"));
}
