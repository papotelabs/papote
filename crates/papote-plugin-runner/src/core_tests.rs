//! The router, the runner's requests and its `grant.ask`.

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, DuplexStream};

use super::*;

/// A core routing what the test writes to the returned stream.
fn routed() -> (
    Arc<Core>,
    DuplexStream,
    mpsc::UnboundedReceiver<Incoming>,
    std::sync::mpsc::Receiver<LiveGrant>,
) {
    let core = Core::new(Lines::sink());
    let (to_runner, from_core) = tokio::io::duplex(1 << 16);
    let (grants, got) = std::sync::mpsc::channel();
    let rx = core.route(BufReader::new(from_core).lines(), move |live| {
        let _ = grants.send(live);
    });
    (core, to_runner, rx, got)
}

/// Waits until `n` requests of the runner's are registered, so an answer finds its request.
async fn until_waiting(core: &Core, n: usize) {
    for _ in 0..500 {
        if core.waiting() == n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn answers_to_the_runner_are_taken_and_the_rest_passed_on() -> Result<(), String> {
    let (core, mut to_runner, mut rx, got) = routed();
    let asking = core.clone();
    let secret = tokio::spawn(async move { asking.secret("token").await });
    until_waiting(&core, 1).await;
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":"runner-1","result":{"value":"s3cret"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"grant.update","params":{"network":[],"programs":[],"secrets":["token"]}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"grant.update","params":{"network":"x"}}"#,
        "\n",
    );
    to_runner
        .write_all(input.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    drop(to_runner);
    let mut passed = Vec::new();
    while let Some(incoming) = rx.recv().await {
        passed.push(incoming.line);
    }
    assert_eq!(passed.len(), 2, "{passed:?}");
    let live = got.try_recv().map_err(|e| e.to_string())?;
    assert_eq!(live.secrets, vec!["token".to_owned()]);
    assert!(got.try_recv().is_err(), "a malformed update is dropped");
    assert!(passed[0].contains("tools/list"));
    assert!(passed[1].contains("cancelled"));
    let value = secret.await.map_err(|e| e.to_string())?;
    assert_eq!(value, Ok("s3cret".to_owned()));
    Ok(())
}

/// The wait of a message behind others is counted from its stamp ([`Incoming::waited`]): it is
/// the router's read of the line, not the moment the loop takes it. The answer written after
/// the call settles the runner's request, so once that request ends the call has been read.
#[tokio::test]
async fn a_line_is_stamped_when_it_is_read_not_when_it_is_taken() -> Result<(), String> {
    let (core, mut to_runner, mut rx, _got) = routed();
    let asking = core.clone();
    let secret = tokio::spawn(async move { asking.secret("token").await });
    until_waiting(&core, 1).await;
    let before = Instant::now();
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"status","params":{}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":"runner-1","result":{"value":"s3cret"}}"#,
        "\n",
    );
    to_runner
        .write_all(input.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    secret.await.map_err(|e| e.to_string())??;
    let read_by = Instant::now();
    let call = rx.recv().await.ok_or("the call was not passed on")?;
    assert_eq!(call.method(), "status");
    assert!(before <= call.arrived, "stamped before it was written");
    assert!(call.arrived <= read_by, "stamped when taken, not when read");
    assert_eq!(call.waited(call.arrived + ANSWER_LIMIT), ANSWER_LIMIT);
    Ok(())
}

/// A component's start function runs before stdin is routed: its requests would wait for an
/// answer nobody reads, and hang the start until its deadline.
#[tokio::test]
async fn a_request_before_the_core_is_listened_to_is_refused_at_once() {
    let core = Core::new(Lines::sink());
    let asked = tokio::time::timeout(Duration::from_secs(2), core.settings()).await;
    let Ok(Err(why)) = asked else {
        panic!("not refused at once: {asked:?}");
    };
    assert!(why.contains("while the plugin starts"), "{why}");
    assert_eq!(core.waiting(), 0);
}

/// A call that times out drops the runner's request: its entry goes with it.
#[tokio::test]
async fn a_request_dropped_unanswered_is_forgotten() {
    let (core, _to_runner, _rx, _) = routed();
    let asking = core.clone();
    let question = tokio::spawn(async move { asking.grant_ask("program:docker", None).await });
    until_waiting(&core, 1).await;
    assert_eq!(core.waiting(), 1);
    question.abort();
    let _ = question.await;
    assert_eq!(core.waiting(), 0, "the entry outlived its call");
}

/// What the runner makes of the core's answer to a `grant.ask`.
async fn asked(result: &str) -> GrantAskAnswer {
    let (core, mut to_runner, _rx, _) = routed();
    let asking = core.clone();
    let question =
        tokio::spawn(async move { asking.grant_ask("network:https://quay.io", Some(3)).await });
    until_waiting(&core, 1).await;
    let line = format!("{{\"jsonrpc\":\"2.0\",\"id\":\"runner-1\",\"result\":{result}}}\n");
    to_runner
        .write_all(line.as_bytes())
        .await
        .unwrap_or_default();
    question.await.unwrap_or(GrantAskAnswer::Unavailable)
}

#[tokio::test]
async fn nothing_is_asked_before_the_core_is_listened_to() {
    let core = Core::new(Lines::sink());
    assert_eq!(
        core.grant_ask("program:docker", None).await,
        GrantAskAnswer::Unavailable
    );
}

#[tokio::test]
async fn the_cores_answer_is_read_and_anything_else_is_unavailable() {
    assert_eq!(
        asked(r#"{"answer":"granted"}"#).await,
        GrantAskAnswer::Granted
    );
    assert_eq!(
        asked(r#"{"answer":"refused","message":"blocked by the person"}"#).await,
        GrantAskAnswer::Refused {
            message: "blocked by the person".into()
        }
    );
    assert_eq!(
        asked(r#"{"answer":"unavailable"}"#).await,
        GrantAskAnswer::Unavailable
    );
    assert_eq!(asked(r#"{"nothing":1}"#).await, GrantAskAnswer::Unavailable);
    assert_eq!(asked("7").await, GrantAskAnswer::Unavailable);
}

/// A `browser.request_access` waits on the person's card, as a `confirm.ask` does: past the
/// tool call's limit it still waits, where any other browser request has given up.
#[tokio::test(start_paused = true)]
async fn a_request_for_access_waits_as_long_as_the_person_takes() {
    use papote_core::plugin::browser::BROWSER_REQUEST_ACCESS;
    let (core, _to_runner, _rx, _) = routed();
    let asking = core.clone();
    let access = tokio::spawn(async move {
        let params = r#"{"tab":"t1","level":"read","reason":"check"}"#;
        asking
            .browser(BROWSER_REQUEST_ACCESS, Some(4), params)
            .await
    });
    until_waiting(&core, 1).await;
    let waiting = core.clone();
    let wait =
        tokio::spawn(async move { waiting.browser("browser.wait_for", Some(5), "{}").await });
    until_waiting(&core, 2).await;
    tokio::time::advance(Duration::from_millis(TOOL_CALL_MS + 60_000)).await;
    let gave_up = wait.await.unwrap_or(Ok(Value::Null));
    assert_eq!(gave_up, Err("the core did not answer in time".to_owned()));
    assert_eq!(
        core.waiting(),
        1,
        "the request for access gave up with the card up"
    );
    assert!(!access.is_finished());
    access.abort();
}

#[tokio::test]
async fn a_closed_channel_is_unavailable() {
    let (core, to_runner, _rx, _) = routed();
    let asking = core.clone();
    let question = tokio::spawn(async move { asking.grant_ask("program:docker", None).await });
    until_waiting(&core, 1).await;
    drop(to_runner);
    assert_eq!(
        question.await.unwrap_or(GrantAskAnswer::Granted),
        GrantAskAnswer::Unavailable
    );
}
