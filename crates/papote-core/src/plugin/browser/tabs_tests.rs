use super::*;
use serde_json::json;

const CONV: &str = "c_01ARZ3NDEKTSV4RRFFQ69G5FAV";

#[test]
fn a_tab_is_named_t_number_or_by_its_conversation() {
    assert_eq!(TabRef::parse("t3"), Ok(TabRef::Person(TabId(3))));
    assert_eq!(TabId(3).to_string(), "t3");
    let agent = TabRef::parse(CONV).expect("a conversation id");
    assert_eq!(agent.to_string(), CONV);
    assert_eq!(
        agent.owner(),
        PageOwner::Conversation(ConversationId::parse(CONV).expect("an id"))
    );
    assert_eq!(TabRef::Person(TabId(7)).owner(), PageOwner::Tab(TabId(7)));
    for bad in ["", "t", "t-1", "t+1", "tab3", "3", "t1.5"] {
        assert!(TabRef::parse(bad).is_err(), "{bad:?}");
    }
    assert_eq!(
        TabRef::of(&PageOwner::Person),
        None,
        "the alias names no tab"
    );
    assert_eq!(
        TabRef::of(&PageOwner::Tab(TabId(2))),
        Some(TabRef::Person(TabId(2)))
    );
}

#[test]
fn a_page_owner_is_the_person_a_tab_or_a_conversation_on_the_wire() {
    assert_eq!(
        serde_json::to_value(PageOwner::Person).unwrap(),
        json!("person")
    );
    assert_eq!(
        serde_json::to_value(PageOwner::Tab(TabId(3))).unwrap(),
        json!({ "tab": 3 })
    );
    let read: PageOwner = serde_json::from_value(json!({ "tab": 12 })).unwrap();
    assert_eq!(read, PageOwner::Tab(TabId(12)));
}

#[test]
fn a_tab_says_its_load_error_only_when_it_has_one() {
    let mut tab = TabInfo::new("t3", PageOwner::Tab(TabId(3)));
    assert_eq!(tab.owner, PageOwner::Person);
    let wire = serde_json::to_value(&tab).unwrap();
    assert_eq!(wire.get("loadError"), None, "absent, not null: {wire}");
    assert_eq!(serde_json::from_value::<TabInfo>(wire).unwrap(), tab);
    tab.load_error = Some("net::ERR_CONNECTION_REFUSED".into());
    let wire = serde_json::to_value(&tab).unwrap();
    assert_eq!(wire["loadError"], "net::ERR_CONNECTION_REFUSED");
    let agent = PageOwner::Conversation(ConversationId::parse(CONV).expect("an id"));
    assert_eq!(TabInfo::new(CONV, agent.clone()).owner, agent);
}

#[test]
fn a_tab_says_where_it_loads_only_while_it_does() {
    let mut tab = TabInfo::new("t3", PageOwner::Tab(TabId(3)));
    let wire = serde_json::to_value(&tab).unwrap();
    assert_eq!(wire.get("loadingUrl"), None, "absent, not null: {wire}");
    tab.loading = true;
    tab.loading_url = Some("https://docs.rs/".into());
    let wire = serde_json::to_value(&tab).unwrap();
    assert_eq!(wire["loadingUrl"], "https://docs.rs/");
    assert_eq!(serde_json::from_value::<TabInfo>(wire).unwrap(), tab);
}

#[test]
fn a_site_is_the_lower_case_host_of_a_web_address() {
    assert_eq!(
        site_of("https://Docs.RS/tokio?x=1").as_deref(),
        Some("docs.rs")
    );
    assert_eq!(
        site_of("http://localhost:5173/a").as_deref(),
        Some("localhost")
    );
    assert_eq!(site_of("about:blank"), None);
    assert_eq!(site_of("file:///etc/passwd"), None);
    assert_eq!(site_of("not a url"), None);
}

#[test]
fn the_tab_params_refuse_what_they_do_not_name() {
    let share: ShareParams =
        serde_json::from_value(json!({ "tab": "t1", "conversation": CONV, "level": "control" }))
            .expect("a share");
    assert_eq!(share.duration, ShareDuration::UntilStopped);
    assert!(
        serde_json::from_value::<ShareParams>(
            json!({ "tab": "t1", "conversation": CONV, "level": "own" })
        )
        .is_err()
    );
    assert!(serde_json::from_value::<TabParams>(json!({ "tab": "t1", "x": 1 })).is_err());
    assert!(serde_json::from_value::<TabNewParams>(json!({})).is_ok());
    let level: AccessLevel = serde_json::from_value(json!("read")).unwrap();
    assert!(level < AccessLevel::Control);
}
