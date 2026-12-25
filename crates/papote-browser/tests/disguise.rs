//! What a site reads of the engine on the real browser: it does not look automated. A page
//! reports `navigator.webdriver`, its user agent and its client hints' brands, and none of it
//! says headless. Skips as the other tests do when no browser is installed.

use crate::common;

use common::{Route, browser};
use papote_core::plugin::browser::{BrowserAnswer, BrowserRequest, BrowserSource, PageOwner};
use serde_json::{Value, json};
use std::collections::HashMap;

/// The page: reports what it can read, once the high-entropy hints and a worker have answered.
const PAGE: &str = r#"<!doctype html><html><body><pre id="out">pending</pre>
<script>
const report = { webdriver: navigator.webdriver, ua: navigator.userAgent,
  appVersion: navigator.appVersion, brands: navigator.userAgentData.brands };
const worker = new Worker(URL.createObjectURL(
  new Blob(['postMessage(navigator.userAgent)'], { type: 'text/javascript' })));
Promise.all([
  navigator.userAgentData.getHighEntropyValues(['fullVersionList', 'platform']),
  new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); }),
]).then(([hints, workerUa]) => {
  report.full = hints.fullVersionList;
  report.workerUa = workerUa;
  document.getElementById('out').textContent = 'report ' + JSON.stringify(report);
});
</script></body></html>"#;

async fn ask(
    browser: &papote_browser::Browser,
    method: &str,
    params: Value,
) -> Result<BrowserAnswer, papote_core::plugin::browser::BrowserFailure> {
    let request = BrowserRequest::parse(method, &params)?;
    browser
        .call(
            PageOwner::Person,
            common::access_of(&PageOwner::Person),
            request,
        )
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_reads_no_sign_of_headless_in_its_agent_hints_or_webdriver() {
    let data = tempfile::tempdir().expect("a folder");
    let Some(browser) = browser(&data).await else {
        return;
    };
    let site = common::serve(HashMap::from([("/", Route::html(PAGE))])).await;
    ask(&browser, "browser.open", json!({ "url": site }))
        .await
        .expect("opened");
    ask(
        &browser,
        "browser.wait_for",
        json!({ "text": "report {", "timeoutMs": 15000 }),
    )
    .await
    .expect("the page reported");
    let BrowserAnswer::Read(read) = ask(&browser, "browser.read", json!({}))
        .await
        .expect("read")
    else {
        panic!("a read")
    };
    let text = read.text;
    let start = text.find("report {").expect("a report") + "report ".len();
    let end = text.rfind('}').expect("its end") + 1;
    let report: Value = serde_json::from_str(&text[start..end]).expect("the report's JSON");
    println!("{report}");

    assert_eq!(report["webdriver"], false);
    for key in ["ua", "appVersion", "workerUa"] {
        let text = report[key].as_str().unwrap_or_default();
        assert!(!text.contains("Headless"), "{key}: {text}");
        assert!(text.contains("Chrome/"), "{key}: {text}");
    }
    for key in ["brands", "full"] {
        let list = report[key].as_array().expect("a list");
        assert!(!list.is_empty(), "{key} is empty");
        assert!(
            !report[key].to_string().contains("Headless"),
            "{key}: {}",
            report[key]
        );
    }
    browser.service().stop().await.expect("stopped");
}
