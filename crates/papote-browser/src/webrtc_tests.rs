use super::*;
use crate::test_pipe::{Reads, Writes, client, sent, write};
use std::time::Duration;

/// Adds the script on `session` while the test plays the browser, answering `identifier`.
async fn added(
    off: &WebRtcOff,
    client: &CdpClient,
    reads: &mut Reads,
    writes: &mut Writes,
    session: &str,
    identifier: &str,
) {
    let task = {
        let (off, client, session) = (off.clone(), client.clone(), session.to_owned());
        tokio::spawn(async move { off.close_in(&client, &session).await })
    };
    let command = sent(reads).await;
    assert_eq!(command["method"], "Page.addScriptToEvaluateOnNewDocument");
    assert_eq!(command["sessionId"], session);
    assert_eq!(command["params"]["source"], SCRIPT);
    assert_eq!(command["params"]["runImmediately"], true);
    let reply = json!({ "id": command["id"], "result": { "identifier": identifier } });
    write(writes, reply).await;
    task.await.expect("joined").expect("added");
}

/// Each removal sent next, `count` of them, sorted by `(session, identifier)`.
async fn removed(reads: &mut Reads, count: usize) -> Vec<Value> {
    let mut all = Vec::new();
    for _ in 0..count {
        let command = sent(reads).await;
        assert_eq!(
            command["method"],
            "Page.removeScriptToEvaluateOnNewDocument"
        );
        all.push(command);
    }
    let key = |c: &Value| {
        (
            c["sessionId"].to_string(),
            c["params"]["identifier"].to_string(),
        )
    };
    all.sort_by_key(key);
    all
}

/// The `(session, identifier)` of each removal.
fn names(removals: &[Value]) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().expect("a string").to_owned();
    removals
        .iter()
        .map(|c| (text(&c["sessionId"]), text(&c["params"]["identifier"])))
        .collect()
}

#[tokio::test]
async fn a_lifted_page_loses_its_scripts_and_gets_no_more() {
    let (client, mut reads, mut writes, _pumps) = client();
    let off = WebRtcOff::default();
    added(&off, &client, &mut reads, &mut writes, "PAGE", "1").await;
    added(&off, &client, &mut reads, &mut writes, "FRAME", "7").await;
    added(&off, &client, &mut reads, &mut writes, "GONE", "9").await;
    // A frame detached: its script went with it.
    off.forget("GONE");
    let lifted = tokio::spawn(off.lift(&client));
    let removals = removed(&mut reads, 2).await;
    assert_eq!(
        names(&removals),
        [("FRAME".into(), "7".into()), ("PAGE".into(), "1".into())]
    );
    // The lift ends once the browser answered every removal, not before.
    write(
        &mut writes,
        json!({ "id": removals[0]["id"], "result": {} }),
    )
    .await;
    assert!(!lifted.is_finished(), "one removal is still unanswered");
    write(
        &mut writes,
        json!({ "id": removals[1]["id"], "result": {} }),
    )
    .await;
    lifted.await.expect("the lift ends");
    // A frame attached after the lift runs with WebRTC: nothing is added.
    off.close_in(&client, "LATER")
        .await
        .expect("nothing to add");
    let more = tokio::time::timeout(Duration::from_millis(200), sent(&mut reads)).await;
    assert!(more.is_err(), "nothing more is sent: {more:?}");
}

#[tokio::test(start_paused = true)]
async fn a_lift_the_browser_never_answers_ends_at_its_bound() {
    let (client, mut reads, mut writes, _pumps) = client();
    let off = WebRtcOff::default();
    added(&off, &client, &mut reads, &mut writes, "PAGE", "1").await;
    let started = tokio::time::Instant::now();
    let lifted = tokio::spawn(off.lift(&client));
    assert_eq!(
        names(&removed(&mut reads, 1).await),
        [("PAGE".into(), "1".into())]
    );
    lifted.await.expect("the lift ends unanswered");
    assert!(started.elapsed() >= LIFT_WAIT);
    // A refused removal ends it at once, and fails nothing.
    let off = WebRtcOff::default();
    added(&off, &client, &mut reads, &mut writes, "PAGE", "2").await;
    let started = tokio::time::Instant::now();
    let lifted = tokio::spawn(off.lift(&client));
    let removal = sent(&mut reads).await;
    let refused = json!({ "id": removal["id"], "error": { "code": -32000, "message": "gone" } });
    write(&mut writes, refused).await;
    lifted.await.expect("the lift ends");
    assert!(started.elapsed() < LIFT_WAIT);
}

#[tokio::test]
async fn a_script_the_browser_refuses_is_an_error() {
    // The caller then never lets the session run.
    let (client, mut reads, mut writes, _pumps) = client();
    let off = WebRtcOff::default();
    let task = {
        let (off, client) = (off.clone(), client.clone());
        tokio::spawn(async move { off.close_in(&client, "FRAME").await })
    };
    let command = sent(&mut reads).await;
    let reply = json!({ "id": command["id"], "error": { "code": -32601, "message": "no Page" } });
    write(&mut writes, reply).await;
    assert!(task.await.expect("joined").is_err());
    // An answer with no identifier cannot be removed later: an error too.
    let task = {
        let (off, client) = (off.clone(), client.clone());
        tokio::spawn(async move { off.close_in(&client, "FRAME").await })
    };
    let command = sent(&mut reads).await;
    write(&mut writes, json!({ "id": command["id"], "result": {} })).await;
    assert!(task.await.expect("joined").is_err());
}
