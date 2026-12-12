//! The legacy era against a fake server: the handshake, the session, pages, SSE replies and
//! the server's own messages, an ended session, and a reply only the other era gives.

use super::server::{Answer, FakeServer};
use super::*;
use papote_core::link::LinkError;
use papote_core::link::McpClient;
use papote_core::link::tool_list::ToolListing;
use std::sync::Mutex;

#[tokio::test]
async fn a_probe_shakes_hands_and_the_session_carries_the_next_requests() {
    let server = FakeServer::start(legacy_server("2025-06-18", |s| result(s, one_tool()))).await;
    let client = client();
    let link = local_link(&server.url);
    let probe = client.probe(&link).await.unwrap();
    assert_eq!(probe.protocol, legacy("2025-06-18"));
    assert_eq!(probe.server_name.as_deref(), Some("lab-server"));
    assert_eq!(probe.instructions.as_deref(), Some("Use search first."));
    let mut link = link;
    link.protocol = Some(probe.protocol);
    let page = client.list_tools(&link, None).await.unwrap();
    assert_eq!(page, one_tool());
    let seen = server.seen();
    let methods: Vec<_> = seen.iter().map(|s| s.method()).collect();
    assert_eq!(
        methods,
        [
            "server/discover",
            "initialize",
            "notifications/initialized",
            "tools/list"
        ]
    );
    let init = &seen[1];
    assert_eq!(init.verb, "POST");
    assert_eq!(init.body["params"]["protocolVersion"], "2025-06-18");
    assert_eq!(init.body["params"]["capabilities"], json!({}));
    assert_eq!(init.body["params"]["clientInfo"]["name"], "papote");
    assert_eq!(
        init.header("accept"),
        Some("application/json, text/event-stream")
    );
    assert_eq!(init.header("mcp-protocol-version"), None);
    assert_eq!(init.header("mcp-session-id"), None);
    for later in &seen[2..] {
        assert_eq!(later.header("mcp-session-id"), Some("s1"));
        assert_eq!(later.header("mcp-protocol-version"), Some("2025-06-18"));
    }
    assert!(client.take_news(&link.id).is_empty(), "nothing changed");
}

#[tokio::test]
async fn pages_are_read_with_their_cursor() {
    let server = FakeServer::start(legacy_server("2025-11-25", |s| {
        let page = match s.body["params"]["cursor"].as_str() {
            None => json!({ "tools": [{ "name": "a", "inputSchema": { "type": "object" } }],
                            "nextCursor": "p2" }),
            Some(_) => json!({ "tools": [{ "name": "b", "inputSchema": { "type": "object" } }] }),
        };
        result(s, page)
    }))
    .await;
    let client = client();
    let link = local_link(&server.url);
    let mut listing = ToolListing::default();
    let mut cursor = None;
    loop {
        let page = client.list_tools(&link, cursor.as_deref()).await.unwrap();
        match listing.add_page(&page) {
            Some(next) => cursor = Some(next),
            None => break,
        }
    }
    let names: Vec<_> = listing
        .tools
        .iter()
        .map(|t| t.server_name.as_str())
        .collect();
    assert_eq!(names, ["a", "b"]);
    let lists: Vec<_> = server
        .seen()
        .into_iter()
        .filter(|s| s.method() == "tools/list")
        .map(|s| s.body["params"].clone())
        .collect();
    assert_eq!(lists, [json!({}), json!({ "cursor": "p2" })]);
    assert_eq!(
        client.take_news(&link.id).protocol,
        Some(legacy("2025-11-25")),
        "a link with no protocol remembered learns it"
    );
}

#[tokio::test]
async fn an_sse_reply_answers_pings_refuses_sampling_and_hears_list_changed() {
    let server = FakeServer::start(legacy_server("2025-06-18", |s| {
        Answer::Sse(vec![
            json!({ "jsonrpc": "2.0", "id": "srv-1", "method": "ping" }),
            json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" }),
            json!({ "jsonrpc": "2.0", "id": 7, "method": "sampling/createMessage", "params": {} }),
            json!({ "jsonrpc": "2.0", "id": 999, "result": {} }),
            response(s, text("found")),
        ])
    }))
    .await;
    let client = client();
    let mut link = local_link(&server.url);
    link.protocol = Some(legacy("2025-06-18"));
    let input = json!({ "q": "plan" });
    let out = client
        .call_tool(&link, "search", &input, Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(out, text("found"));
    let call = server
        .wait_for(|s| s.method() == "tools/call")
        .await
        .unwrap();
    assert_eq!(
        call.body["params"],
        json!({ "name": "search", "arguments": input })
    );
    let pong = server.wait_for(|s| s.body["id"] == "srv-1").await.unwrap();
    assert_eq!(pong.body["result"], json!({}));
    assert_eq!(pong.header("mcp-session-id"), Some("s1"));
    let refused = server.wait_for(|s| s.body["id"] == 7).await.unwrap();
    assert_eq!(refused.body["error"]["code"], -32601);
    let news = client.take_news(&link.id);
    assert!(news.list_changed && news.protocol.is_none());
    assert!(client.take_news(&link.id).is_empty(), "handed over once");
    assert!(
        !server
            .methods()
            .contains(&"notifications/cancelled".to_owned()),
        "an answered call is not cancelled"
    );
}

#[tokio::test]
async fn an_ended_session_starts_again_for_a_list_but_a_call_is_not_repeated() {
    let ended = Arc::new(Mutex::new(Vec::<String>::new()));
    let gone = ended.clone();
    let server = FakeServer::start(legacy_server("2025-06-18", move |s| {
        let session = s.header("mcp-session-id").unwrap_or_default().to_owned();
        if gone.lock().unwrap().contains(&session) {
            return Answer::Json(404, json!({}), Vec::new());
        }
        result(
            s,
            if s.method() == "tools/call" {
                text("ok")
            } else {
                one_tool()
            },
        )
    }))
    .await;
    let client = client();
    let link = local_link(&server.url);
    client.list_tools(&link, None).await.unwrap();
    ended.lock().unwrap().push("s1".into());
    client.list_tools(&link, None).await.unwrap();
    let sessions: Vec<_> = server
        .seen()
        .iter()
        .filter(|s| s.method() == "tools/list")
        .map(|s| s.header("mcp-session-id").unwrap_or_default().to_owned())
        .collect();
    assert_eq!(sessions, ["s1", "s1", "s2"], "asked again in a new session");
    ended.lock().unwrap().push("s2".into());
    let limit = Duration::from_secs(5);
    let e = client
        .call_tool(&link, "search", &json!({}), limit)
        .await
        .unwrap_err();
    assert!(e.to_string().contains("was not repeated"), "{e}");
    let calls = || {
        server
            .methods()
            .iter()
            .filter(|m| *m == "tools/call")
            .count()
    };
    assert_eq!(calls(), 1);
    let out = client
        .call_tool(&link, "search", &json!({}), limit)
        .await
        .unwrap();
    assert_eq!(out, text("ok"), "the next call starts a session");
    assert_eq!(calls(), 2);
    assert_eq!(
        server
            .methods()
            .iter()
            .filter(|m| *m == "initialize")
            .count(),
        3
    );
}

#[tokio::test]
async fn only_the_handshake_versions_are_spoken() {
    for (version, ok) in [
        ("2025-03-26", true),
        ("2025-11-25", true),
        ("2024-11-05", false),
    ] {
        let server = FakeServer::start(legacy_server(version, |s| result(s, one_tool()))).await;
        let probed = client().probe(&local_link(&server.url)).await;
        match probed {
            Ok(probe) => assert!(ok && probe.protocol == legacy(version)),
            Err(e) => {
                assert!(!ok);
                assert_eq!(
                    e.to_string(),
                    "speaks a protocol version Papote does not: \"2024-11-05\""
                );
            }
        }
    }
}

#[tokio::test]
async fn a_refused_initialize_names_the_old_transport() {
    let server = FakeServer::start(|_| {
        Answer::Raw(
            405,
            "text/plain",
            b"Method Not Allowed".to_vec(),
            Vec::new(),
        )
    })
    .await;
    let e = client().probe(&local_link(&server.url)).await.unwrap_err();
    assert_eq!(
        e.to_string(),
        "the server answered 405: Method Not Allowed; if this is an older SSE-only server, \
         Papote does not support it"
    );
}

#[tokio::test]
async fn a_401_needs_a_sign_in() {
    let server = FakeServer::start(|_| Answer::Json(401, json!({}), Vec::new())).await;
    let e = client().probe(&local_link(&server.url)).await.unwrap_err();
    assert!(matches!(e, LinkError::NeedsSignIn(_)), "{e:?}");
}

#[tokio::test]
async fn an_error_only_a_modern_server_gives_probes_again() {
    let modern_error = json!({ "jsonrpc": "2.0", "id": null,
        "error": { "code": -32022, "message": "Unsupported protocol version",
                   "data": { "supported": ["2026-07-28"] } } });
    let first = Arc::new(AtomicUsize::new(0));
    let server = FakeServer::start(legacy_server("2025-11-25", move |s| {
        if first.fetch_add(1, Ordering::SeqCst) == 0 {
            return Answer::Json(400, modern_error.clone(), Vec::new());
        }
        result(s, one_tool())
    }))
    .await;
    let client = client();
    let mut link = local_link(&server.url);
    link.protocol = Some(legacy("2025-06-18"));
    let page = client.list_tools(&link, None).await.unwrap();
    assert_eq!(page, one_tool(), "asked again in the era found");
    assert_eq!(
        client.take_news(&link.id).protocol,
        Some(legacy("2025-11-25"))
    );
    assert_eq!(
        server
            .methods()
            .iter()
            .filter(|m| *m == "initialize")
            .count(),
        2,
        "the session, then the probe"
    );
}

#[tokio::test]
async fn a_call_that_meets_the_other_era_is_not_repeated() {
    let server = FakeServer::start(legacy_server("2025-06-18", |s| {
        if s.method() == "tools/call" {
            let error = json!({ "jsonrpc": "2.0", "id": s.body["id"],
                "error": { "code": -32020, "message": "Header mismatch" } });
            return Answer::Json(400, error, Vec::new());
        }
        result(s, one_tool())
    }))
    .await;
    let client = client();
    let link = local_link(&server.url);
    let limit = Duration::from_secs(5);
    let e = client
        .call_tool(&link, "search", &json!({}), limit)
        .await
        .unwrap_err();
    assert_eq!(
        e.to_string(),
        "the server answered error -32020: Header mismatch; Papote checked the server's \
         protocol again, and the call was not repeated"
    );
    let calls = server
        .methods()
        .iter()
        .filter(|m| *m == "tools/call")
        .count();
    assert_eq!(calls, 1);
}

#[tokio::test]
async fn ending_a_session_deletes_it_and_a_405_is_fine() {
    let server = FakeServer::start(legacy_server("2025-06-18", |s| {
        if s.verb == "DELETE" {
            return Answer::Json(405, json!({}), Vec::new());
        }
        result(s, one_tool())
    }))
    .await;
    let client = client();
    let link = local_link(&server.url);
    client.list_tools(&link, None).await.unwrap();
    client.end_session(&link.id).await.unwrap();
    let delete = server.wait_for(|s| s.verb == "DELETE").await.unwrap();
    assert_eq!(delete.header("mcp-session-id"), Some("s1"));
    client.list_tools(&link, None).await.unwrap();
    assert_eq!(
        server
            .methods()
            .iter()
            .filter(|m| *m == "initialize")
            .count(),
        2,
        "a new session after the end"
    );
}
