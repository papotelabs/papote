//! The URL check panel's calls end to end (`url.check`, `url.thumbnail`), made as the panel
//! (`dashboard.panel:urlcheck`) makes them, through the real plugin host and runner, on the core's
//! real browser: a local page answers with its status and a thumbnail kept in the backend; a host
//! neither local nor allowed is refused with kind `host`; a local port nothing listens on fails.

// A failed unwrap here is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

// Makes the checkout a build input: see PAPOTE_CHECKOUT in the repository's .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod common;

use common::{error_data, host, runner, serve, view};
use papote_browser::{Browser, BrowserService, EngineConfig};
use serde_json::json;
use std::sync::Arc;

const PANEL: &str = "dashboard.panel:urlcheck";

/// A local address nothing listens on: a port the system gave, then freed.
async fn closed_port() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}/", listener.local_addr().unwrap());
    drop(listener);
    address
}

#[tokio::test(flavor = "multi_thread")]
async fn a_local_page_answers_with_its_status_and_a_thumbnail_and_others_say_why_not() {
    assert!(
        runner().exists(),
        "build the runner first: {}",
        runner().display()
    );
    let lab = tempfile::tempdir().unwrap();
    let browser = Arc::new(Browser::new(BrowserService::new(EngineConfig::new(
        &lab.path().join("app"),
    ))));
    let host = host(lab.path(), browser.clone());
    let site = format!("{}/", serve().await);

    let checked = view(&host, PANEL, "url.check", json!({ "url": site }))
        .await
        .unwrap();
    assert_eq!(checked["status"], 200, "{checked}");
    assert_eq!(checked["title"], "Shop test", "{checked}");
    let thumbnail = &checked["thumbnail"];
    assert!(
        thumbnail["width"].as_u64() > Some(0) && thumbnail["height"].as_u64() > Some(0),
        "{checked}"
    );
    assert!(thumbnail["rev"].as_u64() >= Some(1), "{checked}");
    assert!(
        thumbnail.get("data").is_none(),
        "the bytes stay in the backend: {checked}"
    );
    let image = view(&host, PANEL, "url.thumbnail", json!({ "url": site }))
        .await
        .unwrap();
    assert!(
        image["mime"].as_str().unwrap().starts_with("image/")
            && !image["data"].as_str().unwrap().is_empty(),
        "{image}"
    );

    // Judged by the host's text, before anything loads: no network is reached.
    let host_refused = error_data(
        view(
            &host,
            PANEL,
            "url.check",
            json!({ "url": "https://example.com/" }),
        )
        .await,
    );
    assert_eq!(host_refused["kind"], "host", "{host_refused}");
    assert!(
        host_refused["message"]
            .as_str()
            .unwrap()
            .contains("example.com is not checked"),
        "{host_refused}"
    );

    let closed = closed_port().await;
    let failed = error_data(view(&host, PANEL, "url.check", json!({ "url": closed })).await);
    assert_eq!(failed["kind"], "failed", "{failed}");

    browser.service().stop().await.unwrap();
}
