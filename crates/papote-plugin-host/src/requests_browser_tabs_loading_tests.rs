//! A tab's `loadingUrl` as the host tells it: the person's view sees it on every tab; an agent
//! only on a tab shared with it, and only while it stays on the share's site, as `url` is.

use super::tabs_tests::{AGENT_A, AGENT_B, VIEW, conv, setup, show};
use super::tests::A;
use papote_core::plugin::browser::{AccessLevel, ShareDuration, TabId};
use serde_json::Value;
use serde_json::json;

/// The `loadingUrl` of tab `id` in `list`, `None` when absent or the tab is not listed.
fn loading_of<'a>(list: &'a Value, id: &str) -> Option<&'a str> {
    list["tabs"]
        .as_array()?
        .iter()
        .find(|t| t["id"] == id)?
        .get("loadingUrl")?
        .as_str()
}

#[tokio::test]
async fn an_agent_sees_where_a_shared_tab_loads_only_on_the_shares_site() -> Result<(), String> {
    let s = setup();
    let _callers = s.callers()?;
    s.tabs()
        .share(
            TabId(1),
            &conv(A),
            AccessLevel::Read,
            "a.test",
            ShareDuration::UntilStopped,
        )
        .map_err(|e| e.to_string())?;
    let load = |tab: u32, url: &str| {
        s.fake
            .loading
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(tab, url.to_owned())
    };
    load(1, "https://a.test/next");
    load(2, "https://b.test/other");

    let person = s
        .call(VIEW, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(loading_of(&person, "t1"), Some("https://a.test/next"));
    assert_eq!(loading_of(&person, "t2"), Some("https://b.test/other"));

    let mine = s
        .call(AGENT_A, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(loading_of(&mine, "t1"), Some("https://a.test/next"));
    let theirs = s
        .call(AGENT_B, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    assert_eq!(loading_of(&theirs, "t1"), None, "not shared with B");

    // Loading another site than the share's: the agent is not told where to.
    load(1, "https://private.test/inbox");
    let mine = s
        .call(AGENT_A, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    let t1 = mine["tabs"]
        .as_array()
        .and_then(|t| t.iter().find(|t| t["id"] == "t1"));
    assert!(t1.is_some(), "still listed: it shows a.test yet");
    assert_eq!(loading_of(&mine, "t1"), None, "{mine}");
    assert_eq!(
        s.tabs().level_of(&conv(A), TabId(1)),
        Some(AccessLevel::Read),
        "a load under way ends no share: its commit does"
    );
    Ok(())
}
