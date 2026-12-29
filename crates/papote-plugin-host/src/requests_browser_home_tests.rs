//! A store that cannot say whose a conversation is: the view's lists (the tab list,
//! `browser.pages`) leave that agent's page out and keep the rest, the person's own tabs and
//! another agent's page of the workspace included; a request naming that page (a close, a copy, a share with its conversation) is
//! refused, and the engine is never asked.

use super::tabs_tests::{B, Fake, VIEW, conv, plugin, setup, show};
use super::tests::{A, Recorder, link, relayed};
use crate::callers::{Caller, Callers};
use crate::requests::Answer;
use crate::requests_browser::{BrowserAccess, answer};
use crate::requests_browser_home::Home;
use crate::sandbox::BrowserLink;
use async_trait::async_trait;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserFailure, BrowserRequest, BrowserSource, PageAccess, PageOwner, TabId,
};
use serde_json::{Value, json};
use std::sync::Arc;

/// The fake browser, whose tab list also holds B's agent page: another conversation of the
/// same workspace, next to A's.
struct AlsoB(Arc<Fake>);

#[async_trait]
impl BrowserSource for AlsoB {
    async fn call(
        &self,
        owner: PageOwner,
        access: PageAccess,
        request: BrowserRequest,
    ) -> Result<BrowserAnswer, BrowserFailure> {
        match self.0.call(owner, access, request).await? {
            BrowserAnswer::Tabs(mut list) => {
                let page = json!({ "id": B, "page": { "conversation": B },
                    "owner": { "conversation": B }, "url": "http://localhost/b", "title": "",
                    "favicon": null, "loading": false, "active": false, "closed": false,
                    "shares": [], "access": null });
                let page = serde_json::from_value(page)
                    .map_err(|e| BrowserFailure::Failed(e.to_string()))?;
                list.tabs.push(page);
                Ok(BrowserAnswer::Tabs(list))
            }
            other => Ok(other),
        }
    }
}

/// A workspace whose stored conversations are `mine`, and whose store fails to read `unread`.
fn unreadable(unread: &str, mine: &[&str]) -> Home {
    let unread = unread.to_owned();
    let mine: Vec<String> = mine.iter().map(|s| (*s).to_owned()).collect();
    Arc::new(move |conversation| {
        let id = conversation.to_string();
        let said = if id == unread {
            Err("the database is locked".to_owned())
        } else {
            Ok(mine.contains(&id))
        };
        Box::pin(async move { said })
    })
}

async fn call(access: &BrowserAccess, method: &str, params: Value) -> Answer {
    answer(
        access.clone(),
        plugin(),
        method.into(),
        relayed(Some(VIEW), params),
    )
    .await
}

fn refused_unread(answer: &Answer) -> bool {
    matches!(answer, Err((_, why)) if why.contains(&format!("cannot read whose conversation {A} is")))
}

#[tokio::test]
async fn the_tab_list_leaves_out_the_page_it_cannot_place_and_refuses_acting_on_it()
-> Result<(), String> {
    let mut s = setup();
    s.access.home = unreadable(A, &[A, B]);
    s.access.link = BrowserLink::new(Arc::new(AlsoB(s.fake.clone())));
    let _callers = s.callers()?;

    let listed = call(&s.access, "browser.tabs", json!({}))
        .await
        .map_err(show)?;
    let ids: Vec<&str> = listed["tabs"]
        .as_array()
        .map(|t| t.iter().filter_map(|i| i["id"].as_str()).collect())
        .unwrap_or_default();
    // A's page alone is left out: the person's tabs and B's page, of the same workspace, stay.
    assert_eq!(ids, ["t1", "t2", B], "{listed}");

    for (method, params) in [
        ("browser.tab_close", json!({ "tab": A })),
        ("browser.tab_duplicate", json!({ "tab": A })),
        (
            "browser.share",
            json!({ "tab": "t1", "conversation": A, "level": "read" }),
        ),
    ] {
        let refused = call(&s.access, method, params).await;
        assert!(refused_unread(&refused), "{method}: {refused:?}");
    }
    let asked = s.fake.asked.lock().unwrap_or_else(|p| p.into_inner());
    let about_a = asked.iter().filter(|(_, _, r)| {
        matches!(r, BrowserRequest::TabClose(p) | BrowserRequest::TabDuplicate(p) if p.tab == A)
    });
    assert_eq!(about_a.count(), 0, "the engine never acted on A's page");
    drop(asked);
    assert_eq!(s.tabs().level_of(&conv(A), TabId(1)), None, "nothing lent");
    Ok(())
}

#[tokio::test]
async fn the_pages_list_leaves_out_the_page_it_cannot_place() -> Result<(), String> {
    let recorder = Arc::new(Recorder::default());
    let callers = Callers::default();
    let _view = callers.enter(VIEW, Caller::Person);
    let access = BrowserAccess {
        link: link(&recorder),
        granted: Arc::new(|| true),
        person_granted: Arc::new(|| true),
        callers: callers.clone(),
        home: unreadable(A, &[A, B]),
        ..Default::default()
    };
    let listed = call(&access, "browser.pages", json!({}))
        .await
        .map_err(show)?;
    let pages: Vec<Value> = listed["pages"]
        .as_array()
        .map(|p| p.iter().map(|x| x["conversation"].clone()).collect())
        .unwrap_or_default();
    // A's could not be placed, C's is another workspace's: B's alone.
    assert_eq!(pages, [json!(B)], "{listed}");
    assert_eq!(
        recorder.asked(),
        [(PageOwner::Person, BrowserRequest::Pages)]
    );
    Ok(())
}
