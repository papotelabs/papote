//! The `pty.*` wire's order and interrupt, over the WebSocket (wiki: Terminal widget,
//! Attaching and Input): a stream's input sent without waiting for each answer reaches the
//! program in the order sent; an attach sent right behind its view's open is checked after
//! it; Ctrl C typed through `pty.input` interrupts the program in front.

use crate::common::Client;
use crate::pty_ws::{LIMIT, attach, client, server, session, start, until};
use base64::Engine as _;
use papote_terminal::session::Session;
use serde_json::{Value, json};

const VIEW: &str = "shell.tab:terminal";

/// Attaches `c` to `session` as the holder; gives the stream, after its start.
async fn hold(c: &mut Client, session: &Session) -> Value {
    let r = c
        .call(
            "pty.attach",
            attach("term", VIEW, &session.id().to_string(), None),
        )
        .await;
    let result = r["result"].clone();
    assert!(result.is_object(), "{r}");
    start(c, result["seq"].as_u64().unwrap()).await;
    result["stream"].clone()
}

fn typed(stream: &Value, bytes: &[u8]) -> Value {
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    json!({ "stream": stream, "data": data })
}

/// Waits for the stripped log to hold `needle`.
async fn log_holds(session: &Session, needle: &str) {
    until(&format!("{needle:?} in the log"), || {
        session.read_since(0).text.contains(needle)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn keystrokes_sent_without_waiting_reach_the_program_in_order() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut c = client(server.port, "term").await;
    let stream = hold(&mut c, &session).await;

    let word = "ORDER-0123456789abcdefghijklmnopqrstuvwxyz";
    let mut sent = Vec::new();
    for key in format!("echo {word}\r").bytes() {
        sent.push(c.send("pty.input", typed(&stream, &[key])).await);
    }
    // The echo's own output: a line that starts with the word, after the typed command line.
    log_holds(&session, &format!("\n{word}\n")).await;
    for id in sent {
        let answer = loop {
            if let Some(i) = c.notes.iter().position(|m| m["id"] == id) {
                break c.notes.remove(i).unwrap();
            }
            let m = c.recv_within(LIMIT).await;
            c.notes.push_back(m);
        };
        assert!(answer.get("error").is_none(), "{answer}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_attach_sent_right_behind_its_views_open_is_let_in() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    // Not waited for: the attach behind it must still find the view open.
    c.send(
        "plugin.viewOpened",
        json!({ "workspace": "default", "plugin": "term" }),
    )
    .await;
    let r = c
        .call(
            "pty.attach",
            attach("term", VIEW, &session.id().to_string(), None),
        )
        .await;
    assert!(r["result"]["stream"].is_string(), "{r}");
}

/// The Windows console turns 0x03 into `CTRL_C_EVENT`; the test binary may have been started
/// ignoring it (as the server may be), which the terminal's program must not inherit.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ctrl_c_through_the_wire_interrupts_the_program() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut c = client(server.port, "term").await;
    let stream = hold(&mut c, &session).await;

    let r = c
        .call("pty.input", typed(&stream, b"ping -n 60 127.0.0.1\r"))
        .await;
    assert!(r.get("error").is_none(), "{r}");
    // Not on "Pinging": ping prints it before its console handler is installed, and a Ctrl C
    // then meets the default handler, which ends ping silently (no "Control-C" ever comes, the
    // retries below reach only cmd at its prompt). A reply comes from ping's sending loop, its
    // handler in place. Ping says "Control-C" as it leaves, well before its 60 s; a Ctrl C typed
    // while cmd still holds the console's input is eaten by cmd: type it again until ping
    // reports it, within LIMIT.
    log_holds(&session, "Reply from 127.0.0.1").await;
    let interrupted = tokio::time::timeout(LIMIT, async {
        loop {
            let r = c.call("pty.input", typed(&stream, b"\x03")).await;
            assert!(r.get("error").is_none(), "{r}");
            for _ in 0..50 {
                if session.read_since(0).text.contains("Control-C") {
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }
    })
    .await;
    assert!(
        interrupted.is_ok(),
        "timed out waiting for Control-C in the log"
    );
}
