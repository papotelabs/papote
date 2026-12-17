//! Hostile JSON-RPC input over a real WebSocket: frames that are not requests, ids of every
//! shape, params of the wrong shape, floods, binary and oversized frames. The server must answer
//! with the JSON-RPC error the wiki names (Backend design, As built in the MVP: the methods) and
//! keep serving the connection, or, for a frame it cannot read, drop that connection only.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

/// A well-formed id of a conversation that does not exist.
const NO_CONV: &str = "c_01J00000000000000000000000";

#[tokio::test]
async fn frames_that_are_not_requests_get_errors_and_the_connection_lives_on() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;

    // Not JSON: -32700, id null (it cannot be read).
    for text in [
        "{not json",
        "",
        "\u{feff}{}",
        "{\"jsonrpc\":\"2.0\",\"id\":1,",
    ] {
        c.send_raw(text).await;
        let reply = c.recv().await;
        assert_eq!(reply["error"]["code"], -32700, "{text:?}: {reply}");
        assert_eq!(reply["id"], Value::Null);
    }
    // JSON, but not a request: -32600.
    for text in [
        "42",
        "\"hello\"",
        "null",
        "[]",
        "{}",
        r#"{"jsonrpc":"2.0","id":1}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":42}"#,
        r#"{"jsonrpc":"2.0","id":1,"method":null}"#,
        r#"{"jsonrpc":2.0,"id":1,"method":"workspace.list"}"#,
    ] {
        c.send_raw(text).await;
        let reply = c.recv().await;
        assert_eq!(reply["error"]["code"], -32600, "{text}: {reply}");
    }
    // A request with the wrong version: -32600, its id echoed.
    c.send_raw(r#"{"jsonrpc":"1.0","id":7,"method":"workspace.list"}"#)
        .await;
    let reply = c.recv().await;
    assert_eq!(
        (reply["error"]["code"].clone(), reply["id"].clone()),
        (json!(-32600), json!(7))
    );

    // Binary frames and pings are not requests: no reply, nothing breaks.
    c.ws.send(Message::Binary(vec![0xff, 0x00, 0x7b].into()))
        .await
        .unwrap();
    c.ws.send(Message::Ping(b"are you there".to_vec().into()))
        .await
        .unwrap();
    let pong = tokio::time::timeout(Duration::from_secs(5), c.ws.next())
        .await
        .expect("timed out")
        .unwrap()
        .unwrap();
    assert_eq!(pong, Message::Pong(b"are you there".to_vec().into()));

    let list = c.call("workspace.list", json!({})).await;
    assert_eq!(list["result"]["workspaces"][0]["slug"], "default", "{list}");
    assert!(
        c.notes.is_empty(),
        "nothing answered the binary frame: {:?}",
        c.notes
    );
}

#[tokio::test]
async fn ids_are_echoed_exactly_whatever_their_shape() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let ids = [
        json!("abc"),
        json!(""),
        json!("é🙂\u{0}\u{202e}"),
        json!(u64::MAX),
        json!(i64::MIN),
        json!(-1),
        json!(1.5),
        json!(0),
    ];
    for id in &ids {
        let req = json!({ "jsonrpc": "2.0", "id": id, "method": "workspace.list" });
        c.send_raw(&req.to_string()).await;
        let reply = c.recv().await;
        assert_eq!(&reply["id"], id, "{reply}");
        assert!(reply["result"]["workspaces"].is_array(), "{reply}");
    }

    // Two requests in flight with one id: each gets its own reply, both carrying the id.
    let dup = json!({ "jsonrpc": "2.0", "id": "dup", "method": "workspace.list" }).to_string();
    let bad = json!({ "jsonrpc": "2.0", "id": "dup", "method": "nope.nothing" }).to_string();
    c.send_raw(&dup).await;
    c.send_raw(&bad).await;
    let (a, b) = (c.recv().await, c.recv().await);
    assert_eq!((&a["id"], &b["id"]), (&json!("dup"), &json!("dup")));
    let codes: Vec<&Value> = [&a, &b].iter().map(|r| &r["error"]["code"]).collect();
    assert!(codes.contains(&&json!(-32601)), "{a} {b}");
    assert!(
        [&a, &b]
            .iter()
            .any(|r| r["result"]["workspaces"].is_array()),
        "{a} {b}"
    );
}

#[tokio::test]
async fn requests_before_hello_are_all_refused_and_a_bad_hello_changes_nothing() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    for method in [
        "workspace.list",
        "sub",
        "conversation.send",
        "plugin.call",
        "nope",
    ] {
        let r = c.call(method, json!({})).await;
        assert_eq!(r["error"]["code"], -32004, "{method}: {r}");
    }
    for params in [
        json!({}),
        json!({ "api": "1" }),
        json!({ "api": -1 }),
        json!({ "api": 4_294_967_297u64 }),
    ] {
        let r = c.call("hello", params.clone()).await;
        assert_eq!(r["error"]["code"], -32602, "{params}: {r}");
    }
    assert_eq!(
        c.call("workspace.list", json!({})).await["error"]["code"],
        -32004,
        "a refused hello does not greet"
    );
    c.hello().await;
    // A later hello with another api is refused, and the connection stays greeted.
    assert_eq!(
        c.call("hello", json!({ "api": 2 })).await["error"]["code"],
        -32004
    );
    let list = c.call("workspace.list", json!({})).await;
    assert!(list["result"]["workspaces"].is_array(), "{list}");
}

/// The error code of `method` with `params`.
async fn code(c: &mut Client, method: &str, params: Value) -> Value {
    let r = c.call(method, params.clone()).await;
    assert!(r.get("result").is_none(), "{method} {params}: {r}");
    r["error"]["code"].clone()
}

#[tokio::test]
async fn params_of_the_wrong_shape_are_invalid_params() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let conv = c.create().await;
    let invalid = json!(-32602);
    let cases = [
        ("conversation.create", json!("default")),
        // `null` params mean `{}`: a conversation outside any workspace (tests/home_ws.rs).
        ("conversation.create", json!({ "workspace": "" })),
        ("conversation.create", json!({ "workspace": 5 })),
        ("conversation.create", json!({ "workspace": "Default" })),
        ("conversation.create", json!({ "workspace": "../default" })),
        (
            "conversation.create",
            json!({ "workspace": "default", "extra": 1 }),
        ),
        (
            "conversation.send",
            json!({ "conversation": conv, "text": 1 }),
        ),
        ("conversation.send", json!({ "conversation": conv })),
        (
            "conversation.send",
            json!({ "conversation": conv, "text": "  \n\t " }),
        ),
        (
            "conversation.send",
            json!({ "conversation": "c_../../etc/passwd", "text": "x" }),
        ),
        (
            "conversation.send",
            json!({ "conversation": conv.to_lowercase(), "text": "x" }),
        ),
        (
            "conversation.send",
            json!({ "conversation": conv.replacen("c_", "m_", 1), "text": "x" }),
        ),
        ("conversation.stop", json!({ "conversation": [conv] })),
        (
            "card.answer",
            json!({ "card": "k_x", "answer": { "kind": "question", "answers": [] } }),
        ),
        (
            "card.answer",
            json!({ "card": "k_01J00000000000000000000000", "answer": { "kind": "nope" } }),
        ),
        (
            "card.answer",
            json!({ "card": "k_01J00000000000000000000000" }),
        ),
        (
            "card.explain",
            json!({ "conversation": "c_x", "card": "A" }),
        ),
        ("card.explain", json!({ "conversation": conv, "card": "" })),
        (
            "card.explain",
            json!({ "conversation": conv, "card": " \n" }),
        ),
        (
            "card.explain",
            json!({ "conversation": conv, "card": "x".repeat(16_001) }),
        ),
        ("card.explain", json!({ "conversation": conv })),
        (
            "card.explain",
            json!({ "conversation": conv, "card": "A", "extra": 1 }),
        ),
        (
            "settings.set",
            json!({ "workspace": "default", "settings": { "maxStepsPerTurn": -1 } }),
        ),
        (
            "settings.set",
            json!({ "workspace": "default", "settings": { "maxStepsPerTurn": 1.5 } }),
        ),
        (
            "settings.set",
            json!({ "workspace": "default", "settings": { "maxCostPerTurn": 0.0000001 } }),
        ),
        (
            "settings.set",
            json!({ "workspace": "default", "settings": { "maxCostPerTurn": -3 } }),
        ),
        (
            "settings.set",
            json!({ "workspace": "default", "settings": { "maxCostPerTurn": "5" } }),
        ),
        (
            "settings.set",
            json!({ "workspace": "default", "settings": { "colour": "red" } }),
        ),
        ("sub", json!({})),
        ("sub", json!({ "topic": 1 })),
        ("sub", json!({ "topic": "workspace/" })),
        ("sub", json!({ "topic": "workspace/default/" })),
        (
            "sub",
            json!({ "topic": "workspace/default/plugins/plugins" }),
        ),
        ("sub", json!({ "topic": "conversation/" })),
        ("sub", json!({ "topic": "/workspace/default" })),
        ("sub", json!({ "topic": "WORKSPACE/default" })),
        ("unsub", json!({ "topic": "files/x" })),
        (
            "plugin.call",
            json!({ "workspace": "default", "plugin": "x" }),
        ),
        (
            "plugin.call",
            json!({ "workspace": "default", "plugin": "x", "handler": "h", "more": 1 }),
        ),
        (
            "plugin.view",
            json!({ "workspace": "default", "plugin": "x" }),
        ),
    ];
    for (method, params) in cases {
        assert_eq!(
            code(&mut c, method, params.clone()).await,
            invalid,
            "{method} {params}"
        );
    }

    // Well-formed, but naming nothing: -32001.
    let not_found = json!(-32001);
    let cases = [
        ("conversation.create", json!({ "workspace": "nope" })),
        (
            "conversation.send",
            json!({ "conversation": NO_CONV, "text": "x" }),
        ),
        (
            "card.explain",
            json!({ "conversation": NO_CONV, "card": "A card" }),
        ),
        (
            "card.answer",
            json!({ "card": "k_01J00000000000000000000000", "answer": { "kind": "question", "answers": [] } }),
        ),
        (
            "settings.set",
            json!({ "workspace": "nope", "settings": {} }),
        ),
        ("sub", json!({ "topic": format!("conversation/{NO_CONV}") })),
        ("sub", json!({ "topic": "workspace/nope" })),
        (
            "plugin.call",
            json!({ "workspace": "default", "plugin": "nope", "handler": "h" }),
        ),
        (
            "plugin.call",
            json!({ "workspace": "nope", "plugin": "nope", "handler": "h" }),
        ),
        (
            "plugin.restart",
            json!({ "workspace": "default", "plugin": "nope" }),
        ),
    ];
    for (method, params) in cases {
        assert_eq!(
            code(&mut c, method, params.clone()).await,
            not_found,
            "{method} {params}"
        );
    }

    // Method names are exact.
    for method in [
        "SUB",
        "sub ",
        "conversation.send.",
        "conversation",
        "plugin.",
        "__proto__",
        "",
    ] {
        assert_eq!(
            code(&mut c, method, json!({})).await,
            json!(-32601),
            "{method:?}"
        );
    }

    // After all that, the conversation is untouched and still usable.
    let snap = c
        .call("sub", json!({ "topic": format!("conversation/{conv}") }))
        .await;
    assert_eq!(
        snap["result"]["snapshot"]["conversation"]["state"],
        "your-turn"
    );
    assert_eq!(snap["result"]["snapshot"]["messages"], json!({}));
}

#[tokio::test]
async fn a_flood_of_requests_is_answered_once_each() {
    let (port, _) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    const N: u64 = 2000;
    let methods = ["workspace.list", "nope.nothing", "conversation.stop"];
    for i in 0..N {
        let method = methods[(i % 3) as usize];
        let params = if method == "conversation.stop" {
            json!({ "conversation": NO_CONV })
        } else {
            json!({})
        };
        let req = json!({ "jsonrpc": "2.0", "id": i, "method": method, "params": params });
        c.send_raw(&req.to_string()).await;
    }
    let mut seen: HashMap<u64, Value> = HashMap::new();
    while (seen.len() as u64) < N {
        let reply = c.recv().await;
        let id = reply["id"].as_u64().expect("an id");
        assert!(seen.insert(id, reply).is_none(), "id {id} answered twice");
    }
    for (id, reply) in &seen {
        match id % 3 {
            0 => assert!(reply["result"]["workspaces"].is_array(), "{reply}"),
            1 => assert_eq!(reply["error"]["code"], -32601, "{reply}"),
            _ => assert_eq!(reply["error"]["code"], -32001, "{reply}"),
        }
    }
    // Nothing more is owed.
    let last = c.call("workspace.list", json!({})).await;
    assert!(last["result"].is_object());
    assert!(c.notes.is_empty(), "{:?}", c.notes);
}

#[tokio::test]
async fn an_oversized_frame_drops_only_its_connection() {
    let (port, _) = start().await;
    let mut bystander = Client::connect(port).await;
    bystander.hello().await;
    bystander
        .call("sub", json!({ "topic": "workspace/default" }))
        .await;

    let mut c = Client::connect(port).await;
    c.hello().await;
    // Above tungstenite's default 16 MiB frame limit: the server cannot read it.
    let huge = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"conversation.create","params":{{"workspace":"default","pad":"{}"}}}}"#,
        "x".repeat(17 * 1024 * 1024)
    );
    // The server may close while the frame is still being written: the send may fail.
    let sent = tokio::time::timeout(
        Duration::from_secs(10),
        c.ws.send(Message::Text(huge.into())),
    )
    .await;
    assert!(sent.is_ok(), "writing the frame hung");
    let ended = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match c.ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(Message::Text(t))) => {
                    panic!("the oversized request was answered: {t:.200}")
                }
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(ended.is_ok(), "the connection was not closed");

    // The other connection and new ones work on; the request never ran.
    let list = bystander.call("workspace.list", json!({})).await;
    assert!(list["result"]["workspaces"].is_array());
    assert!(
        !bystander.notes.iter().any(|m| m["method"] == "patch"),
        "no conversation was created: {:?}",
        bystander.notes
    );
    let mut fresh = Client::connect(port).await;
    fresh.hello().await;
}

#[tokio::test]
async fn a_large_but_legal_request_is_served() {
    let (port, provider) = start().await;
    let mut c = Client::connect(port).await;
    c.hello().await;
    let conv = c.create().await;
    let topic = format!("conversation/{conv}");
    c.call("sub", json!({ "topic": topic })).await;
    let text = "é🙂 ".repeat(200_000); // ~1.6 MB of multi-byte text.
    provider.push_text("Read it.");
    let sent = c
        .call(
            "conversation.send",
            json!({ "conversation": conv, "text": text }),
        )
        .await;
    assert!(
        sent["result"]["turn"].is_string(),
        "{:.300}",
        sent.to_string()
    );
    let mut seq = 0;
    c.patches_until(&topic, &mut seq, |op| sets_state(op, "your-turn"))
        .await;
    let snap = c.resub(&topic).await;
    let user = snap["snapshot"]["messages"]
        .as_object()
        .unwrap()
        .values()
        .find(|m| m["role"] == "user")
        .unwrap()
        .clone();
    assert_eq!(user["blocks"][0]["text"], text.trim());
    // The title is cut on a character, not a byte.
    let title = snap["snapshot"]["conversation"]["title"].as_str().unwrap();
    assert!(
        title.chars().count() <= 60 && title.starts_with("é🙂"),
        "{title}"
    );
}
