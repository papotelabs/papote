use super::*;
use crate::test_pipe::{Writes, client, sent, write};

fn navigated(frame: Value) -> Event {
    Event {
        method: "Page.frameNavigated".into(),
        params: json!({ "frame": frame }),
    }
}

#[test]
fn only_a_main_frame_commit_to_another_site_leaves() {
    let sites = SiteWatch::default();
    let commit = |url: &str| navigated(json!({ "id": "MAIN", "url": url }));
    // Nothing is judged before a call watches.
    assert!(!sites.on_event(&commit("https://b.test/"), "MAIN"));
    sites.watch("a.test");
    assert!(!sites.left());
    sites.on_event(&commit("https://a.test/next"), "MAIN");
    let frame = json!({ "id": "F", "parentId": "MAIN", "url": "https://b.test/ad" });
    sites.on_event(&navigated(frame), "MAIN");
    assert!(!sites.left(), "the same site, and a frame of another, stay");
    sites.on_event(&commit("https://b.test/"), "MAIN");
    // Coming back does not undo it: the tab showed the other site meanwhile.
    sites.on_event(&commit("https://a.test/"), "MAIN");
    assert!(sites.left());
    sites.unwatch();
    assert!(!sites.left());
    sites.watch("a.test");
    sites.on_event(&commit("about:blank"), "MAIN");
    assert!(sites.left(), "a page of no site is not the shared one");
}

/// Answers the next command the client sends with `{}`, after the browser told `event`.
async fn answer_after(reads: &mut crate::test_pipe::Reads, writes: &mut Writes, event: Value) {
    let command = sent(reads).await;
    write(writes, event).await;
    write(writes, json!({ "id": command["id"], "result": {} })).await;
}

#[tokio::test]
async fn settle_waits_for_every_event_sent_before_an_answer() {
    let (client, mut reads, mut writes, _pumps) = client();
    let mut events = client.events("PAGE");
    let sites = SiteWatch::default();
    sites.watch("a.test");
    let commit = json!({ "sessionId": "PAGE", "method": "Page.frameNavigated",
        "params": { "frame": { "id": "MAIN", "url": "https://b.test/" } } });
    // A call's answer comes after the commit; the page's event task has not run yet.
    let call = client.call(
        Some("PAGE"),
        "Page.getNavigationHistory",
        json!({}),
        CALL_TIMEOUT,
    );
    let ((), answered) = tokio::join!(answer_after(&mut reads, &mut writes, commit), call);
    answered.expect("answered");
    assert!(!sites.left(), "not taken in yet");
    let task_sites = sites.clone();
    let task = tokio::spawn(async move {
        while let Some(event) = events.recv().await {
            task_sites.on_event(&event, "MAIN");
        }
    });
    sites.settle(&client, "PAGE").await.expect("settled");
    assert!(sites.left(), "the commit before the answer is taken in");
    task.abort();
}

#[tokio::test]
async fn settle_on_a_page_gone_fails() {
    let (client, _reads, _writes, _pumps) = client();
    let sites = SiteWatch::default();
    let failure = sites.settle(&client, "GONE").await.expect_err("no page");
    assert!(failure.to_string().contains("closed"), "{failure}");
}

#[test]
fn a_refusal_names_the_shared_site_only() {
    assert_eq!(on("a.test", "https://a.test/x"), Ok(()));
    let why = on("a.test", "https://bank.test/secret").expect_err("elsewhere");
    let text = why.to_string();
    assert!(text.contains("a.test") && !text.contains("bank"), "{text}");
    assert!(!left("a.test").to_string().contains("bank"));
}
