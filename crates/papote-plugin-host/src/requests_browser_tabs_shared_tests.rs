//! What an agent may ask of a person's tab shared with it: an `open` keeps the person's size and
//! storage, and the agent's own tab list never ends its share.

use super::tabs_tests::*;
use super::tests::A;
use papote_core::plugin::browser::{AccessLevel, ShareDuration, TabId};
use serde_json::json;

fn shared_with_a(s: &Setup) -> Result<(), String> {
    s.tabs()
        .share(
            TabId(1),
            &conv(A),
            AccessLevel::Control,
            "a.test",
            ShareDuration::UntilStopped,
        )
        .map_err(|e| e.to_string())
}

#[tokio::test]
async fn an_open_on_a_shared_tab_keeps_the_persons_size_and_storage() -> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    shared_with_a(&s)?;
    for (field, value) in [
        ("width", json!(800)),
        ("height", json!(600)),
        ("localStorage", json!({ "k": "v" })),
    ] {
        let mut params = json!({ "tab": "t1", "url": "https://a.test/next" });
        params[field] = value;
        let refused = s.call(AGENT_A, "browser.open", params).await;
        let why = message(&refused);
        assert!(
            why.contains(field) && why.contains("the person's tab"),
            "{field}: {why}"
        );
    }
    assert!(s.fake.reached().is_empty(), "nothing reached the page");
    // The same open without them goes to the page.
    let open = json!({ "tab": "t1", "url": "https://a.test/next" });
    let opened = s.call(AGENT_A, "browser.open", open).await;
    assert!(
        message(&opened).contains("did not answer"),
        "{}",
        message(&opened)
    );
    Ok(())
}

#[tokio::test]
async fn an_agents_list_never_ends_its_share_on_the_address_it_shows() -> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    shared_with_a(&s)?;
    // The list gives a tab busy with a call at the address last read of it: another site.
    s.fake.go(1, "https://old.test/");
    let mine = s
        .call(AGENT_A, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    let ids: Vec<&str> = mine["tabs"].as_array().map_or(vec![], |t| {
        t.iter().filter_map(|i| i["id"].as_str()).collect()
    });
    assert_eq!(ids, [A], "not listed as the agent's while elsewhere");
    assert_eq!(
        s.tabs().level_of(&conv(A), TabId(1)),
        Some(AccessLevel::Control),
        "the share holds"
    );
    // Back on the shared site, the agent lists it again with its level.
    s.fake.go(1, "https://a.test/home");
    let mine = s
        .call(AGENT_A, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(mine["tabs"][0]["id"], "t1");
    assert_eq!(mine["tabs"][0]["access"], "control");
    // A call still ends it when the tab is really elsewhere: its check reads the tab now.
    s.fake.go(1, "https://old.test/");
    let moved = s
        .call(AGENT_A, "browser.read", json!({ "tab": "t1" }))
        .await;
    assert!(
        message(&moved).contains("no longer on a.test"),
        "{}",
        message(&moved)
    );
    assert_eq!(s.tabs().level_of(&conv(A), TabId(1)), None);
    Ok(())
}
