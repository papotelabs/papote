//! The runner's requests to the core against answers that are wrong, late, made up or never
//! come, and a plugin's params that are not a JSON object: each is an error for the plugin,
//! never a hang or a line the component sees.

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, DuplexStream};

use super::*;
use crate::state::Captured;

/// A core over captured lines, routing what the test writes to `input`.
struct Lab {
    core: Arc<Core>,
    captured: Captured,
    input: DuplexStream,
    passed: mpsc::UnboundedReceiver<Incoming>,
}

fn lab() -> Lab {
    let (lines, captured) = Lines::captured();
    let core = Core::new(lines);
    let (input, read) = tokio::io::duplex(1 << 16);
    let passed = core.route(BufReader::new(read).lines(), |_| {});
    Lab {
        core,
        captured,
        input,
        passed,
    }
}

impl Lab {
    /// The id of the `n`th line the runner wrote (from 1), once it is written.
    async fn asked(&self, n: usize) -> String {
        for _ in 0..200 {
            if let Some(line) = self.captured.lines().get(n - 1) {
                let value: Value = serde_json::from_str(line).unwrap_or_default();
                return value["id"].as_str().unwrap_or_default().to_owned();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        String::new()
    }

    async fn say(&mut self, message: Value) {
        let line = format!("{message}\n");
        let _ = self.input.write_all(line.as_bytes()).await;
    }
}

#[tokio::test]
async fn wrong_answers_are_errors_for_the_plugin() {
    let mut l = lab();
    let core = l.core.clone();
    let settings = tokio::spawn(async move { core.settings().await });
    let id = l.asked(1).await;
    l.say(json!({ "jsonrpc": "2.0", "id": id, "result": [1, 2] }))
        .await;
    assert_eq!(
        settings.await.ok(),
        Some(Err("the core's answer is not an object".to_owned()))
    );

    let core = l.core.clone();
    let secret = tokio::spawn(async move { core.secret("token").await });
    let id = l.asked(2).await;
    l.say(json!({ "jsonrpc": "2.0", "id": id, "result": { "value": 7 } }))
        .await;
    assert_eq!(
        secret.await.ok(),
        Some(Err("the core's answer has no value".to_owned()))
    );

    let core = l.core.clone();
    let slot = tokio::spawn(async move { core.slot_call("{}").await });
    let id = l.asked(3).await;
    l.say(json!({ "jsonrpc": "2.0", "id": id })).await;
    assert_eq!(
        slot.await.ok(),
        Some(Err(
            "the core's answer has neither result nor error".to_owned()
        ))
    );

    let core = l.core.clone();
    let list = tokio::spawn(async move { core.slot_list(r#"{"__proto__":{"a":1}}"#).await });
    let id = l.asked(4).await;
    l.say(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": 1 } }))
        .await;
    assert_eq!(list.await.ok(), Some(Err("the core refused".to_owned())));
    let sent: Value = serde_json::from_str(&l.captured.lines()[3]).unwrap_or_default();
    assert_eq!(
        sent["params"],
        json!({ "__proto__": { "a": 1 } }),
        "kept as data"
    );
}

#[tokio::test]
async fn made_up_answers_are_dropped_and_lines_that_only_look_like_answers_passed_on() {
    let mut l = lab();
    l.say(json!({ "jsonrpc": "2.0", "id": "runner-999", "result": {} }))
        .await;
    l.say(json!({ "jsonrpc": "2.0", "id": "runner-1", "method": "tools/list" }))
        .await;
    l.say(json!({ "jsonrpc": "2.0", "id": 5, "result": {} }))
        .await;
    let _ = l.input.write_all(b"not json\n\n").await;
    l.say(json!({ "jsonrpc": "2.0", "method": GRANT_UPDATE, "id": 1, "params": {} }))
        .await;
    drop(l.input);
    let mut passed = Vec::new();
    while let Some(incoming) = l.passed.recv().await {
        passed.push((
            incoming.id().cloned(),
            incoming.method().to_owned(),
            incoming.line,
        ));
    }
    assert_eq!(passed.len(), 5, "{passed:?}");
    assert_eq!(passed[0].1, "tools/list");
    assert_eq!(passed[1].0, Some(json!(5)));
    assert_eq!((passed[2].0.clone(), passed[2].1.as_str()), (None, ""));
    assert_eq!(passed[3].2, "");
    assert_eq!(
        passed[4].1, GRANT_UPDATE,
        "a grant update with an id is a request"
    );
}

#[tokio::test]
async fn params_that_are_not_an_object_are_refused_before_the_core_is_asked() {
    let l = lab();
    for params in ["", "nope", "[1]", "null", "3", "\"{}\""] {
        assert!(l.core.slot_call(params).await.is_err(), "{params}");
        assert!(l.core.slot_list(params).await.is_err(), "{params}");
        assert!(l.core.claude_status(params).await.is_err(), "{params}");
        assert!(l.core.providers_status(params).await.is_err(), "{params}");
        assert!(
            l.core
                .browser("browser.open", Some(1), params)
                .await
                .is_err(),
            "{params}"
        );
        assert!(
            l.core
                .terminal("terminal.list_profiles", Some(1), params)
                .await
                .is_err(),
            "{params}"
        );
        assert!(
            l.core.run("run.list", Some(1), params).await.is_err(),
            "{params}"
        );
        assert!(
            l.core
                .confirm("confirm.ask", Some(1), params)
                .await
                .is_err(),
            "{params}"
        );
    }
    // The automation import carries `automation.*` only.
    let not_automation = l.core.automation("conversation.propose", None, "{}").await;
    assert_eq!(
        not_automation,
        Err("\"conversation.propose\" is not an automation request".to_owned())
    );
    assert!(
        l.core
            .automation("automation.sync", None, "[]")
            .await
            .is_err()
    );
    // The confirm import carries `confirm.*` only.
    let not_confirm = l.core.confirm("conversation.tags.set", Some(1), "{}").await;
    assert_eq!(
        not_confirm,
        Err("\"conversation.tags.set\" is not a confirm request".to_owned())
    );
    let not_browser = l.core.browser("secret.read", None, "{}").await;
    assert_eq!(
        not_browser,
        Err("\"secret.read\" is not a browser request".to_owned())
    );
    // One family's import never carries the other's requests.
    let not_terminal = l.core.terminal("browser.open", Some(1), "{}").await;
    assert_eq!(
        not_terminal,
        Err("\"browser.open\" is not a terminal request".to_owned())
    );
    let not_run = l.core.run("terminal.create", Some(1), "{}").await;
    assert_eq!(
        not_run,
        Err("\"terminal.create\" is not a run request".to_owned())
    );
    assert!(l.captured.lines().is_empty(), "nothing reached the core");
}

#[tokio::test]
async fn a_core_that_never_answers_times_out_and_one_that_leaves_ends_every_wait() {
    let l = lab();
    let late = l
        .core
        .request_within("settings.get", json!({}), Duration::from_millis(50))
        .await;
    assert_eq!(late, Err("the core did not answer in time".to_owned()));
    assert!(
        lock(&l.core.pending).is_empty(),
        "the late request is forgotten"
    );

    let core = l.core.clone();
    let waiting = tokio::spawn(async move { core.settings().await });
    let _ = l.asked(2).await;
    drop(l.input);
    assert_eq!(
        waiting.await.ok(),
        Some(Err("the core closed the channel".to_owned()))
    );
}

/// A writer that is always broken, as stdout is once the core is gone.
struct Broken;

impl std::io::Write for Broken {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn a_core_out_of_reach_is_an_error_and_no_request_is_left_waiting() {
    let core = Core::new(Lines::from_writer(Box::new(Broken)));
    let (_input, read) = tokio::io::duplex(64);
    let _passed = core.route(BufReader::new(read).lines(), |_| {});
    let answer = core.settings().await;
    assert!(
        answer
            .as_ref()
            .is_err_and(|e| e.starts_with("cannot reach the core")),
        "{answer:?}"
    );
    assert!(lock(&core.pending).is_empty());
}
