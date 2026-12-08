//! The modern era and finding the era against a fake server: `server/discover`, the fallback
//! to the handshake and back, the requests' metadata and headers, pages, a call's refusals,
//! and cancel.

use super::server::{Answer, FakeServer};
use super::*;
use papote_core::link::McpClient;
use papote_core::link::record::{LinkTool, ToolHints};
use papote_core::permission_items::Size;

const VERSION: &str = "2026-07-28";

fn modern() -> LinkProtocol {
    LinkProtocol {
        era: Era::Modern,
        version: VERSION.into(),
    }
}

/// A modern server: `server/discover` answers versions 2026-07-28 and 2025-11-25, and every
/// other request is answered by `rest`.
fn modern_server(
    rest: impl Fn(&Seen) -> Answer + Send + Sync + 'static,
) -> impl Fn(&Seen) -> Answer + Send + Sync + 'static {
    move |seen| match seen.method() {
        "server/discover" => result(
            seen,
            json!({
                "resultType": "complete",
                "supportedVersions": ["2025-11-25", VERSION],
                "capabilities": { "tools": {} },
                "_meta": { "io.modelcontextprotocol/serverInfo": { "name": "lab-modern" } },
                "instructions": "Ask nicely.",
                "ttlMs": 0,
                "cacheScope": "private",
            }),
        ),
        _ => rest(seen),
    }
}

/// The JSON-RPC error `code` answered with `status`.
fn rpc_error(seen: &Seen, status: u16, code: i64, data: Value) -> Answer {
    let error = json!({ "jsonrpc": "2.0", "id": seen.body["id"],
        "error": { "code": code, "message": format!("error {code}"), "data": data } });
    Answer::Json(status, error, Vec::new())
}

fn count(server: &FakeServer, method: &str) -> usize {
    server.methods().iter().filter(|m| *m == method).count()
}

/// The request was sent in the modern form of `method`.
fn assert_modern(seen: &Seen, method: &str) {
    assert_eq!(seen.method(), method);
    assert_eq!(seen.header("mcp-protocol-version"), Some(VERSION));
    assert_eq!(seen.header("mcp-method"), Some(method));
    assert_eq!(seen.header("mcp-session-id"), None);
    let meta = &seen.body["params"]["_meta"];
    assert_eq!(meta["io.modelcontextprotocol/protocolVersion"], VERSION);
    assert_eq!(meta["io.modelcontextprotocol/clientInfo"]["name"], "papote");
    assert_eq!(
        meta["io.modelcontextprotocol/clientCapabilities"],
        json!({})
    );
}

#[tokio::test]
async fn discovery_finds_a_modern_server_and_its_pages_are_read_statelessly() {
    let server = FakeServer::start(modern_server(|s| {
        let page = match s.body["params"]["cursor"].as_str() {
            None => json!({ "resultType": "complete", "nextCursor": "p2",
                            "tools": [{ "name": "a", "inputSchema": { "type": "object" } }] }),
            Some(_) => one_tool(),
        };
        result(s, page)
    }))
    .await;
    let client = client();
    let link = local_link(&server.url);
    let probe = client.probe(&link).await.unwrap();
    assert_eq!(probe.protocol, modern());
    assert_eq!(probe.server_name.as_deref(), Some("lab-modern"));
    assert_eq!(probe.instructions.as_deref(), Some("Ask nicely."));
    assert!(client.take_news(&link.id).is_empty(), "the registry asked");
    let mut link = link;
    link.protocol = Some(probe.protocol);
    let first = client.list_tools(&link, None).await.unwrap();
    assert_eq!(first["nextCursor"], "p2");
    let second = client.list_tools(&link, Some("p2")).await.unwrap();
    assert_eq!(second, one_tool());
    let seen = server.seen();
    assert_eq!(
        server.methods(),
        ["server/discover", "tools/list", "tools/list"]
    );
    assert_modern(&seen[0], "server/discover");
    assert_modern(&seen[1], "tools/list");
    assert_eq!(seen[2].body["params"]["cursor"], "p2");
    assert_eq!(seen[1].header("mcp-name"), None);
}

#[tokio::test]
async fn a_link_with_nothing_remembered_learns_the_modern_era() {
    let server = FakeServer::start(modern_server(|s| result(s, one_tool()))).await;
    let client = client();
    let link = local_link(&server.url);
    client.list_tools(&link, None).await.unwrap();
    assert_eq!(client.take_news(&link.id).protocol, Some(modern()));
}

#[tokio::test]
async fn a_legacy_server_falls_back_to_the_handshake() {
    // A 400 with a non-modern error, a 404 with none, and a 200 carrying a non-modern error.
    let refusals: [fn(&Seen) -> Answer; 3] = [
        no_session,
        |_| Answer::Raw(404, "text/plain", b"Not Found".to_vec(), Vec::new()),
        |s| rpc_error(s, 200, -32601, Value::Null),
    ];
    for refuse in refusals {
        let legacy_part = legacy_server("2025-11-25", |s| result(s, one_tool()));
        let server = FakeServer::start(move |s: &Seen| {
            if s.method() == "server/discover" {
                return refuse(s);
            }
            legacy_part(s)
        })
        .await;
        let probe = client().probe(&local_link(&server.url)).await.unwrap();
        assert_eq!(probe.protocol, legacy("2025-11-25"));
        assert_eq!(
            server.methods(),
            ["server/discover", "initialize", "notifications/initialized"]
        );
    }
}

#[tokio::test]
async fn an_unsupported_version_retries_in_one_papote_speaks_or_fails() {
    let legacy_only = legacy_server("2025-11-25", |s| result(s, one_tool()));
    let server = FakeServer::start(move |s: &Seen| {
        if s.method() == "server/discover" {
            return rpc_error(s, 400, -32022, json!({ "supported": ["2025-11-25"] }));
        }
        legacy_only(s)
    })
    .await;
    let probe = client().probe(&local_link(&server.url)).await.unwrap();
    assert_eq!(
        probe.protocol,
        legacy("2025-11-25"),
        "a handshake version it names"
    );

    let server = FakeServer::start(|s: &Seen| {
        rpc_error(
            s,
            400,
            -32022,
            json!({ "supported": ["2099-01-01", "2024-11-05"] }),
        )
    })
    .await;
    let e = client().probe(&local_link(&server.url)).await.unwrap_err();
    assert_eq!(
        e.to_string(),
        "speaks protocol versions Papote does not: 2099-01-01, 2024-11-05"
    );
    assert_eq!(server.methods(), ["server/discover"], "no fallback");
}

#[tokio::test]
async fn another_modern_error_fails_without_falling_back() {
    for (status, code) in [(400, -32020), (400, -32021), (404, -32601)] {
        let server =
            FakeServer::start(move |s: &Seen| rpc_error(s, status, code, Value::Null)).await;
        let e = client().probe(&local_link(&server.url)).await.unwrap_err();
        assert_eq!(
            e.to_string(),
            format!("the server answered {status}: error {code}")
        );
        assert_eq!(server.methods(), ["server/discover"]);
    }
}

#[tokio::test]
async fn a_timeout_a_5xx_or_a_403_decides_nothing() {
    let answers: [fn(&Seen) -> Answer; 3] = [
        |_| Answer::Json(503, json!({}), Vec::new()),
        |_| Answer::Json(403, json!({}), Vec::new()),
        |_| Answer::Hang,
    ];
    for answer in answers {
        let server = FakeServer::start(answer).await;
        let client = client();
        let link = local_link(&server.url);
        assert!(client.probe(&link).await.is_err());
        assert_eq!(server.methods(), ["server/discover"], "no fallback");
        assert!(client.list_tools(&link, None).await.is_err());
        assert_eq!(
            count(&server, "server/discover"),
            2,
            "nothing was remembered"
        );
        assert!(client.take_news(&link.id).is_empty());
    }
}

/// A server that speaks only the handshake era: a request with no session is refused.
fn strict_legacy() -> impl Fn(&Seen) -> Answer + Send + Sync + 'static {
    legacy_server("2025-06-18", |s| {
        if s.header("mcp-session-id").is_none() {
            return no_session(s);
        }
        result(
            s,
            if s.method() == "tools/call" {
                text("ok")
            } else {
                one_tool()
            },
        )
    })
}

#[tokio::test]
async fn a_link_remembered_as_modern_that_meets_a_legacy_server_probes_again() {
    let server = FakeServer::start(strict_legacy()).await;
    let client = client();
    let mut link = local_link(&server.url);
    link.protocol = Some(modern());
    let page = client.list_tools(&link, None).await.unwrap();
    assert_eq!(page, one_tool(), "asked again in the era found");
    assert_eq!(
        server.methods(),
        [
            "tools/list",
            "server/discover",
            "initialize",
            "notifications/initialized",
            "tools/list"
        ]
    );
    assert_eq!(
        client.take_news(&link.id).protocol,
        Some(legacy("2025-06-18"))
    );
}

#[tokio::test]
async fn a_modern_call_that_meets_a_legacy_server_is_not_repeated() {
    let server = FakeServer::start(strict_legacy()).await;
    let client = client();
    let mut link = local_link(&server.url);
    link.protocol = Some(modern());
    let limit = Duration::from_secs(5);
    let e = client
        .call_tool(&link, "search", &json!({}), limit)
        .await
        .unwrap_err();
    assert_eq!(
        e.to_string(),
        "the server answered 400: Bad Request: Server not initialized; Papote checked the \
         server's protocol again, and the call was not repeated"
    );
    assert_eq!(count(&server, "tools/call"), 1);
    assert_eq!(
        client.take_news(&link.id).protocol,
        Some(legacy("2025-06-18"))
    );
    let out = client.call_tool(&link, "search", &json!({}), limit).await;
    assert_eq!(
        out.unwrap(),
        text("ok"),
        "the next call speaks the era found"
    );
}

#[tokio::test]
async fn a_version_the_server_dropped_probes_again() {
    let dropped = Arc::new(AtomicUsize::new(0));
    let server = FakeServer::start(modern_server(move |s| {
        if dropped.fetch_add(1, Ordering::SeqCst) == 0 {
            return rpc_error(s, 400, -32022, json!({ "supported": [VERSION] }));
        }
        result(s, one_tool())
    }))
    .await;
    let mut link = local_link(&server.url);
    link.protocol = Some(modern());
    let page = client().list_tools(&link, None).await.unwrap();
    assert_eq!(page, one_tool());
    assert_eq!(
        server.methods(),
        ["tools/list", "server/discover", "tools/list"]
    );
}

fn tool(server_name: &str, input_schema: Value) -> LinkTool {
    LinkTool {
        server_name: server_name.into(),
        name: "t".into(),
        title: None,
        description: String::new(),
        input_schema,
        hints: ToolHints::default(),
        hash: String::new(),
        approved: true,
        on: true,
        size: Size::Medium,
    }
}

#[tokio::test]
async fn a_call_mirrors_its_name_and_marked_parameters_into_headers() {
    let server = FakeServer::start(modern_server(|s| {
        Answer::Sse(vec![
            json!({ "jsonrpc": "2.0", "method": "notifications/progress",
                    "params": { "progressToken": 1, "progress": 1 } }),
            json!({ "jsonrpc": "2.0", "method": "notifications/tools/list_changed" }),
            response(s, text("done")),
        ])
    }))
    .await;
    let client = client();
    let mut link = local_link(&server.url);
    link.protocol = Some(modern());
    let schema = json!({ "type": "object", "properties": {
        "region": { "type": "string", "x-mcp-header": "Region" },
        "greeting": { "type": "string", "x-mcp-header": "Greeting" },
        "count": { "type": "integer", "x-mcp-header": "Count" },
        "absent": { "type": "boolean", "x-mcp-header": "Absent" },
    } });
    link.tools = vec![tool("météo", schema)];
    let input = json!({ "region": "us-west1", "greeting": "Hello, 世界", "count": 3 });
    let out = client
        .call_tool(&link, "météo", &input, Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(out, text("done"));
    let call = &server.seen()[0];
    assert_modern(call, "tools/call");
    assert_eq!(call.header("mcp-name"), Some("=?base64?bcOpdMOpbw==?="));
    assert_eq!(call.header("mcp-param-region"), Some("us-west1"));
    assert_eq!(
        call.header("mcp-param-greeting"),
        Some("=?base64?SGVsbG8sIOS4lueVjA==?=")
    );
    assert_eq!(call.header("mcp-param-count"), Some("3"));
    assert_eq!(call.header("mcp-param-absent"), None, "no value, no header");
    assert_eq!(call.body["params"]["name"], "météo");
    assert_eq!(call.body["params"]["arguments"], input);
    assert!(client.take_news(&link.id).list_changed);
}

#[tokio::test]
async fn a_value_that_cannot_be_mirrored_fails_before_sending() {
    let server = FakeServer::start(modern_server(|s| result(s, text("ok")))).await;
    let mut link = local_link(&server.url);
    link.protocol = Some(modern());
    let schema = json!({ "type": "object", "properties": {
        "n": { "type": "integer", "x-mcp-header": "N" } } });
    link.tools = vec![tool("count", schema)];
    let input = json!({ "n": { "not": "a number" } });
    let e = client()
        .call_tool(&link, "count", &input, Duration::from_secs(5))
        .await
        .unwrap_err();
    assert_eq!(
        e.to_string(),
        "argument n cannot be sent in header Mcp-Param-N"
    );
    assert!(server.seen().is_empty());
}

#[tokio::test]
async fn a_header_mismatch_marks_the_list_and_the_call_is_not_repeated() {
    let server = FakeServer::start(modern_server(|s| rpc_error(s, 400, -32020, Value::Null))).await;
    let client = client();
    let mut link = local_link(&server.url);
    link.protocol = Some(modern());
    let e = client
        .call_tool(&link, "search", &json!({}), Duration::from_secs(5))
        .await
        .unwrap_err();
    assert_eq!(
        e.to_string(),
        "the server answered 400: error -32020; Papote reads the server's tool list again, \
         and the call was not repeated"
    );
    assert_eq!(count(&server, "tools/call"), 1);
    let news = client.take_news(&link.id);
    assert!(news.list_changed && news.protocol.is_none());
}

#[tokio::test]
async fn a_server_asking_for_input_is_refused() {
    let server = FakeServer::start(modern_server(|s| {
        result(
            s,
            json!({ "resultType": "input_required",
                    "inputRequests": { "q": { "method": "elicitation/create", "params": {} } } }),
        )
    }))
    .await;
    let mut link = local_link(&server.url);
    link.protocol = Some(modern());
    let e = client()
        .call_tool(&link, "search", &json!({}), Duration::from_secs(5))
        .await
        .unwrap_err();
    assert_eq!(
        e.to_string(),
        "the server asked for input Papote cannot give"
    );
    assert_eq!(count(&server, "tools/call"), 1);
}

#[tokio::test]
async fn a_call_out_of_time_sends_no_cancel() {
    let server = FakeServer::start(modern_server(|_| Answer::Hang)).await;
    let mut link = local_link(&server.url);
    link.protocol = Some(modern());
    let limit = Duration::from_millis(300);
    let e = client()
        .call_tool(&link, "slow", &json!({}), limit)
        .await
        .unwrap_err();
    assert_eq!(e.to_string(), "did not answer in 300 ms");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(
        server.methods(),
        ["tools/call"],
        "closing the response is the cancel"
    );
}
