//! `browser.check` on a real engine: a throwaway page of no owner loads the URL, answers its
//! status, timing, title and a thumbnail of at most 320 px a side, kept in memory, and goes;
//! the person's page and an agent's are left as they were; the whole call is bounded. On
//! Windows a browser must be found; elsewhere a machine with none skips, saying so.

use crate::common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{Route, access_of, browser};
use papote_core::ids::ConversationId;
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserRequest, BrowserSource, CheckParams, OriginRules, PageOwner,
    THUMBNAIL_MAX_SIDE,
};
use serde_json::json;
use std::collections::HashMap;
use tokio::net::TcpListener;

fn params(url: &str, thumbnail: bool, timeout_ms: Option<u32>) -> CheckParams {
    let mut params = json!({ "url": url, "thumbnail": thumbnail });
    if let Some(ms) = timeout_ms {
        params["timeoutMs"] = json!(ms);
    }
    CheckParams::parse(&params).expect("good params")
}

fn page(title: &str) -> Route {
    Route::html(format!(
        "<!doctype html><title>{title}</title><body style=\"background:#3a7\"><h1>{title}</h1>"
    ))
}

/// Where `owner`'s page is now, by `browser.status`.
async fn url_of(browser: &papote_browser::Browser, owner: PageOwner) -> String {
    let access = access_of(&owner);
    match browser.call(owner, access, BrowserRequest::Status).await {
        Ok(BrowserAnswer::Status(status)) => status.page.map(|p| p.url).unwrap_or_default(),
        other => panic!("not a status: {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_answers_and_leaves_every_owners_page_alone() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = common::serve(HashMap::from([
        ("/", Route::redirect("/up")),
        ("/up", page("Up and running")),
        ("/person", page("The person's")),
        ("/agent", page("The agent's")),
    ]))
    .await;
    let agent = PageOwner::Conversation(
        ConversationId::parse("c_01HZX3K9Q4M7T2B8C5D6E7F8G9").expect("an id"),
    );
    for (owner, path) in [(PageOwner::Person, "/person"), (agent.clone(), "/agent")] {
        let open =
            BrowserRequest::parse("browser.open", &json!({ "url": format!("{site}{path}") }))
                .expect("an open");
        let access = access_of(&owner);
        browser.call(owner, access, open).await.expect("opened");
    }
    // The person's open answers while its page may still load.
    let person_url = format!("{site}/person");
    common::wait_for_tabs(&browser, "the person's page loaded", |list| {
        list.tabs
            .first()
            .is_some_and(|t| t.url == person_url && !t.loading)
    })
    .await;

    let checked = browser
        .check(
            OriginRules::default(),
            params(&format!("{site}/"), true, None),
        )
        .await
        .expect("checked");
    assert_eq!(checked.url, format!("{site}/up"), "after the redirect");
    assert_eq!(checked.status, Some(200));
    assert_eq!(checked.title, "Up and running");
    assert!(checked.elapsed_ms < 15_000, "{}", checked.elapsed_ms);
    let thumbnail = checked.thumbnail.expect("a thumbnail");
    assert!(thumbnail.width <= THUMBNAIL_MAX_SIDE && thumbnail.height <= THUMBNAIL_MAX_SIDE);
    assert_eq!(
        (thumbnail.width, thumbnail.height),
        (320, 200),
        "the 1280x800 window"
    );
    let bytes = STANDARD.decode(&thumbnail.data).expect("base64");
    let png = thumbnail.mime_type == "image/png" && bytes.starts_with(b"\x89PNG");
    let jpeg = thumbnail.mime_type == "image/jpeg" && bytes.starts_with(&[0xFF, 0xD8]);
    assert!(png || jpeg, "{}", thumbnail.mime_type);
    assert!(
        !data.path().join("browser").join("screenshots").exists(),
        "nothing saved"
    );

    // A 404 is an answer, not a failure.
    let missing = browser
        .check(
            OriginRules::default(),
            params(&format!("{site}/gone"), false, None),
        )
        .await
        .expect("checked");
    assert_eq!((missing.status, missing.thumbnail), (Some(404), None));

    assert_eq!(
        url_of(&browser, PageOwner::Person).await,
        format!("{site}/person")
    );
    assert_eq!(
        url_of(&browser, agent.clone()).await,
        format!("{site}/agent")
    );
    let listed = browser
        .call(
            PageOwner::Person,
            access_of(&PageOwner::Person),
            BrowserRequest::Pages,
        )
        .await;
    let Ok(BrowserAnswer::Pages(listed)) = listed else {
        panic!("not a list: {listed:?}");
    };
    let owners: Vec<_> = listed.pages.iter().map(|p| p.url.clone()).collect();
    assert_eq!(
        owners,
        [format!("{site}/agent")],
        "the check's page is no one's"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_check_is_bounded_and_refuses_hosts_it_may_not_reach() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    // Takes connections and never answers.
    let silent = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let address = format!("http://{}/", silent.local_addr().expect("an address"));
    let held = tokio::spawn(async move {
        let mut open = Vec::new();
        while let Ok((socket, _)) = silent.accept().await {
            open.push(socket);
        }
    });
    let started = std::time::Instant::now();
    let late = browser
        .check(OriginRules::default(), params(&address, false, Some(1500)))
        .await;
    assert!(
        matches!(&late, Err(e) if e.to_string().contains("did not answer within 1500 ms")),
        "{late:?}"
    );
    assert!(
        started.elapsed().as_millis() < 5_000,
        "{:?}",
        started.elapsed()
    );
    held.abort();

    for (url, why) in [
        ("https://example.org/", "example.org is not checked"),
        ("file:///C:/Windows/win.ini", "not an http or https address"),
        ("http://10.1.2.3/", "private network address"),
    ] {
        let refused = browser
            .check(OriginRules::default(), params(url, false, None))
            .await;
        assert!(
            matches!(&refused, Err(e) if e.to_string().contains(why)),
            "{url}: {refused:?}"
        );
    }

    // The engine still checks after a timed-out one.
    let site = common::serve(HashMap::from([("/", page("Back"))])).await;
    let checked = browser
        .check(
            OriginRules::default(),
            params(&format!("{site}/"), false, None),
        )
        .await
        .expect("checked");
    assert_eq!(checked.title, "Back");
}
