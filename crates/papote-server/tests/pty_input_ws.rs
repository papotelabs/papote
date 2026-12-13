//! The `pty.*` wire, input half, over the WebSocket (wiki: Terminal widget, Attaching and
//! Input; Terminal plugin, step 10): the holder's input and size, a viewer refused, "Hold here"
//! told to every stream, the size given to the viewers, the answerer following the hold, a
//! holder's disconnect, `mode: "view"`, a stream that falls behind, and a session closed under
//! its streams. On real shells, through the helpers of `pty_ws`.

use crate::pty_ws::{
    LIMIT, attach, client, code, live_until, next_pty, server, session, start, until,
};
use base64::Engine as _;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::names::PluginId;
use papote_terminal::emulator::TermSize;
use papote_terminal::session::{Answerer, Caller, Close, Session};
use serde_json::{Value, json};
use std::sync::Arc;

use crate::common::Client;

const VIEW: &str = "shell.tab:terminal";

/// Attaches `c` to `session` in `mode`; gives the answer's result, after the stream's start.
async fn open(c: &mut Client, session: &Session, mode: &str) -> Value {
    let mut p = attach("term", VIEW, &session.id().to_string(), None);
    p["mode"] = json!(mode);
    let r = c.call("pty.attach", p).await;
    let result = r["result"].clone();
    assert!(result.is_object(), "{r}");
    start(c, result["seq"].as_u64().unwrap()).await;
    result
}

fn typed(stream: &Value, text: &str) -> Value {
    let data = base64::engine::general_purpose::STANDARD.encode(text);
    json!({ "stream": stream, "data": data })
}

/// The next `pty.state` of `c`. Output before it is kept, in order, for a `live_until` to
/// read: a shell slow to start (a CI runner's) prints its banner while a test waits for a state.
async fn next_state(c: &mut Client) -> Value {
    loop {
        if let Some(i) = c.notes.iter().position(|m| m["method"] == "pty.state") {
            return c.notes.remove(i).unwrap()["params"].clone();
        }
        let m = c.recv_within(LIMIT).await;
        c.notes.push_back(m);
    }
}

/// The next `pty.state` of `c` that says who holds.
async fn next_hold(c: &mut Client) -> (bool, bool) {
    loop {
        let s = next_state(c).await;
        if let (Some(mine), Some(elsewhere)) = (s["holder"].as_bool(), s["heldElsewhere"].as_bool())
        {
            return (mine, elsewhere);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_holders_input_reaches_the_program_and_a_viewer_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut a = client(server.port, "term").await;
    let held = open(&mut a, &session, "hold").await;
    assert_eq!(
        (&held["holder"], &held["heldElsewhere"]),
        (&json!(true), &json!(false))
    );
    let mut b = client(server.port, "term").await;
    let viewed = open(&mut b, &session, "hold").await;
    assert_eq!(
        (&viewed["holder"], &viewed["heldElsewhere"]),
        (&json!(false), &json!(true)),
        "a second `hold` is seated as a viewer"
    );

    let r = a
        .call("pty.input", typed(&held["stream"], "echo papote-typed\r"))
        .await;
    assert!(r.get("error").is_none(), "{r}");
    live_until(&mut a, held["seq"].as_u64().unwrap(), "papote-typed").await;
    assert_eq!(session.typing(), Some(Caller::Person), "the person typed");

    let r = b
        .call("pty.input", typed(&viewed["stream"], "exit\r"))
        .await;
    assert_eq!(code(&r), -32002, "a viewer types nothing: {r}");
    assert!(
        r["error"]["message"]
            .as_str()
            .unwrap()
            .contains("Hold here")
    );
    let r = b
        .call(
            "pty.resize",
            json!({ "stream": viewed["stream"], "cols": 100, "rows": 30 }),
        )
        .await;
    assert_eq!(code(&r), -32002, "a viewer sets no size: {r}");
    assert_eq!(session.size(), TermSize::new(80, 25));

    let r = a
        .call(
            "pty.resize",
            json!({ "stream": held["stream"], "cols": 19, "rows": 30 }),
        )
        .await;
    assert_eq!(code(&r), -32602, "out of range: {r}");
    let big = "x".repeat(64 * 1024 + 1);
    let r = a.call("pty.input", typed(&held["stream"], &big)).await;
    assert_eq!(code(&r), -32602, "over 64 KiB: {r}");
    let r = b.call("pty.input", typed(&held["stream"], "x")).await;
    assert_eq!(code(&r), -32001, "another connection's stream: {r}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn hold_here_moves_the_hold_and_every_stream_is_told() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut a = client(server.port, "term").await;
    let first = open(&mut a, &session, "hold").await;
    let mut b = client(server.port, "term").await;
    let second = open(&mut b, &session, "view").await;
    let mut c = client(server.port, "term").await;
    open(&mut c, &session, "view").await;

    let r = b
        .call("pty.hold", json!({ "stream": second["stream"] }))
        .await;
    assert!(r.get("error").is_none(), "{r}");
    assert_eq!(
        next_hold(&mut a).await,
        (false, true),
        "the former holder views"
    );
    assert_eq!(next_hold(&mut b).await, (true, false), "Hold here holds");
    assert_eq!(
        next_hold(&mut c).await,
        (false, true),
        "a third widget is told too"
    );
    assert_eq!(session.answerer(), Answerer::Widget);

    let r = a.call("pty.input", typed(&first["stream"], "x")).await;
    assert_eq!(code(&r), -32002, "{r}");
    let r = b
        .call("pty.input", typed(&second["stream"], "echo papote-moved\r"))
        .await;
    assert!(r.get("error").is_none(), "{r}");
    live_until(&mut b, second["seq"].as_u64().unwrap(), "papote-moved").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_resize_reaches_the_pty_the_emulator_and_the_viewers() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut a = client(server.port, "term").await;
    let held = open(&mut a, &session, "hold").await;
    let mut b = client(server.port, "term").await;
    open(&mut b, &session, "view").await;

    let r = a
        .call(
            "pty.resize",
            json!({ "stream": held["stream"], "cols": 100, "rows": 30 }),
        )
        .await;
    assert!(r.get("error").is_none(), "{r}");
    assert_eq!(
        session.size(),
        TermSize::new(100, 30),
        "the emulator's size"
    );
    for widget in [&mut a, &mut b] {
        let s = next_state(widget).await;
        assert_eq!(
            (&s["cols"], &s["rows"], &s["state"]),
            (&json!(100), &json!(30), &json!("running"))
        );
    }
    // The program sees it: the console's or the terminal's own size. The marker's quoting
    // keeps its echoed command line from matching before the answer is printed.
    let (ask, seen): (_, fn(&str) -> bool) = if cfg!(windows) {
        ("mode con & echo papote-^sized\r", |row| {
            row.contains("Columns:") && row.ends_with(" 100")
        })
    } else {
        ("stty size; echo papote-''sized\r", |row| row == "30 100")
    };
    a.call("pty.input", typed(&held["stream"], ask)).await;
    live_until(&mut a, held["seq"].as_u64().unwrap(), "papote-sized").await;
    let screen = session.screen();
    assert!(screen.rows.iter().any(|r| seen(r)), "{:?}", screen.rows);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_answerer_follows_the_hold_and_a_holders_disconnect_frees_it() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    assert_eq!(session.answerer(), Answerer::Session, "nobody attached");
    let mut a = client(server.port, "term").await;
    open(&mut a, &session, "hold").await;
    assert_eq!(
        session.answerer(),
        Answerer::Widget,
        "the holder's xterm answers"
    );
    let mut b = client(server.port, "term").await;
    let viewer = open(&mut b, &session, "view").await;

    drop(a);
    assert_eq!(next_hold(&mut b).await, (false, false), "nobody holds now");
    until("the hold to go", || session.holder().is_none()).await;
    assert_eq!(session.answerer(), Answerer::Session);

    b.call("pty.hold", json!({ "stream": viewer["stream"] }))
        .await;
    assert_eq!(next_hold(&mut b).await, (true, false));
    assert_eq!(session.answerer(), Answerer::Widget);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_view_never_holds_even_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut c = client(server.port, "term").await;
    let viewed = open(&mut c, &session, "view").await;
    assert_eq!(
        (&viewed["holder"], &viewed["heldElsewhere"]),
        (&json!(false), &json!(false)),
        "alone, and still a viewer"
    );
    assert_eq!(session.holder(), None);
    assert_eq!(session.answerer(), Answerer::Session);
    let r = c.call("pty.input", typed(&viewed["stream"], "x")).await;
    assert_eq!(code(&r), -32002, "{r}");
    assert!(
        c.notes.iter().all(|m| m["method"] != "pty.state"),
        "joining as a viewer moved no hold"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_that_falls_behind_starts_over_with_the_whole_state() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session = session(&server).await;
    let mut c = client(server.port, "term").await;
    let viewed = open(&mut c, &session, "view").await;

    // Far more hold changes than the session's 64 queued events, at once.
    let (x, y) = (session.seat(), session.seat());
    for _ in 0..5_000 {
        x.hold();
        y.hold();
    }
    drop((x, y));
    let replayed = loop {
        let m = next_pty(&mut c).await;
        if m["method"] == "pty.replayed" {
            break m["params"]["seq"].as_u64().unwrap();
        }
    };
    let whole = next_pty(&mut c).await;
    assert_eq!(whole["method"], "pty.state", "{whole}");
    for field in ["state", "holder", "heldElsewhere", "cols", "rows"] {
        assert!(whole["params"].get(field).is_some(), "{field} in {whole}");
    }
    // Live again, from where it started over.
    c.call("pty.hold", json!({ "stream": viewed["stream"] }))
        .await;
    c.call("pty.input", typed(&viewed["stream"], "echo papote-again\r"))
        .await;
    live_until(&mut c, replayed, "papote-again").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_closed_session_detaches_its_streams() {
    let tmp = tempfile::tempdir().unwrap();
    let server = server(tmp.path()).await;
    let session: Arc<Session> = session(&server).await;
    let mut c = client(server.port, "term").await;
    let held = open(&mut c, &session, "hold").await;

    let sessions = server.app.terminals.as_ref().unwrap().sessions(
        &WorkspaceSlug::parse("default").unwrap(),
        &PluginId::parse("term").unwrap(),
    );
    sessions.close(session.id(), Close::Kill).await.unwrap();
    let detached = loop {
        let m = next_pty(&mut c).await;
        if m["method"] == "pty.detached" {
            break m;
        }
    };
    assert_eq!(detached["params"]["stream"], held["stream"]);
    until("the seat to go", || session.seats() == 0).await;
    assert_eq!(server.app.pty.count(), 0);
    let r = c
        .call("pty.ack", json!({ "stream": held["stream"], "seq": 1 }))
        .await;
    assert_eq!(code(&r), -32001, "{r}");
}
