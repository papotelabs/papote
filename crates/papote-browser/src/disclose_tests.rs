use super::*;
use crate::test_pipe::{client, sent, write};
use papote_core::plugin::browser::OriginRules;

fn paused(id: &str, frame: &str, kind: &str) -> Value {
    json!({ "requestId": id, "frameId": frame, "resourceType": kind,
            "request": { "url": "https://site.example/", "method": "GET",
                         "headers": { "Accept": "*/*" } } })
}

#[test]
fn the_header_is_not_an_x_header_and_goes_on_main_documents_only() {
    assert!(!HEADER.to_ascii_lowercase().starts_with("x-"));
    assert_eq!(
        continue_params(&paused("1", "MAIN", "Document"), "MAIN", true)["headers"],
        json!([{ "name": "Accept", "value": "*/*" }, { "name": HEADER, "value": VALUE }])
    );
    for (frame, kind) in [("MAIN", "Image"), ("MAIN", "XHR"), ("SUB", "Document")] {
        let params = continue_params(&paused("1", frame, kind), "MAIN", true);
        assert_eq!(params, json!({ "requestId": "1" }), "{frame} {kind}");
    }
    let off = continue_params(&paused("1", "MAIN", "Document"), "MAIN", false);
    assert_eq!(off, json!({ "requestId": "1" }));
}

#[test]
fn only_an_agents_page_or_a_lent_tab_in_a_window_tells() {
    let window = AgentWindow::with_grace(Duration::ZERO);
    let rules = OriginRules::default();
    assert!(
        !telling(&PageAccess::Limited(rules.clone()), &window),
        "off unless asked"
    );
    assert!(telling(
        &PageAccess::Limited(rules.with_tell_sites(true)),
        &window
    ));
    assert!(!telling(&PageAccess::Unrestricted, &window));
    assert!(
        !telling(&PageAccess::lent("a.test", true), &window),
        "no action under way"
    );
}

#[tokio::test]
async fn a_shared_tab_pauses_documents_only_during_an_agents_action() {
    let (client, mut reads, mut writes, _pumps) = client();
    let window = AgentWindow::with_grace(Duration::ZERO);
    let browser = async {
        let enable = sent(&mut reads).await;
        write(&mut writes, json!({ "id": enable["id"], "result": {} })).await;
        enable
    };
    let (acting, enable) = tokio::join!(window.begin_call(&client, "TAB", false), browser);
    assert_eq!(enable["method"], "Fetch.enable");
    assert_eq!(enable["sessionId"], "TAB");
    assert_eq!(
        enable["params"]["patterns"],
        json!([{ "urlPattern": "*", "resourceType": "Document", "requestStage": "Request" }])
    );
    assert!(window.is_open());
    drop(acting);
    // Nothing is paused once the action is over.
    let disable = sent(&mut reads).await;
    assert_eq!(disable["method"], "Fetch.disable");
    assert_eq!(disable["sessionId"], "TAB");
    assert!(!window.is_open());
}

#[tokio::test]
async fn a_page_with_a_guard_keeps_its_own_fetch() {
    let (client, mut reads, _writes, _pumps) = client();
    let window = AgentWindow::with_grace(Duration::ZERO);
    let acting = window.begin_call(&client, "PAGE", true).await;
    assert!(window.is_open());
    drop(acting);
    assert!(!window.is_open());
    // Nothing was sent before a probe: not its `Fetch.enable`, not a `Fetch.disable` that would
    // end the guard's.
    let probe = client.clone();
    tokio::spawn(async move {
        let _ = probe.call(None, "Probe", json!({}), CALL_TIMEOUT).await;
    });
    assert_eq!(sent(&mut reads).await["method"], "Probe");
}

#[tokio::test]
async fn a_later_action_keeps_the_fetch_on_after_an_earlier_one_ends() {
    let (client, mut reads, mut writes, _pumps) = client();
    let window = AgentWindow::with_grace(Duration::ZERO);
    let both = async {
        let first = window.begin_call(&client, "TAB", false);
        let second = window.begin_call(&client, "TAB", false);
        tokio::join!(first, second)
    };
    let browser = async {
        for _ in 0..2 {
            let enable = sent(&mut reads).await;
            assert_eq!(enable["method"], "Fetch.enable");
            write(&mut writes, json!({ "id": enable["id"], "result": {} })).await;
        }
    };
    let ((first, second), ()) = tokio::join!(both, browser);
    drop(first);
    assert!(window.is_open(), "the second action still runs");
    drop(second);
    assert!(!window.is_open());
    // Only the last action to end turns it off.
    let disable = sent(&mut reads).await;
    assert_eq!(disable["method"], "Fetch.disable");
}

#[tokio::test]
async fn a_paused_document_of_a_shared_tab_is_let_go_with_or_without_the_header() {
    let (client, mut reads, _writes, _pumps) = client();
    release(
        &client,
        "TAB",
        &paused("1", "MAIN", "Document"),
        "MAIN",
        false,
    );
    let person = sent(&mut reads).await;
    assert_eq!(person["method"], "Fetch.continueRequest");
    assert_eq!(person["sessionId"], "TAB");
    assert!(person["params"].get("headers").is_none());
    release(
        &client,
        "TAB",
        &paused("2", "MAIN", "Document"),
        "MAIN",
        true,
    );
    let agent = sent(&mut reads).await;
    assert_eq!(agent["params"]["requestId"], "2");
    assert!(agent["params"]["headers"].is_array());
}
