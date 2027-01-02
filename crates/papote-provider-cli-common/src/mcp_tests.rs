//! The shared endpoint: the checks on a request, the JSON-RPC it speaks itself, the hand-off of
//! `tools/call` to the dialect, and the answers it builds.

use super::*;
use papote_core::attachment::ImageMime;
use papote_core::outside::SegmentImage;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A dialect that answers a call with its own name, and whose requests are the call ids.
struct Echo;

#[derive(Default)]
struct Extra {
    marker: u8,
}

impl Dialect for Echo {
    type Extra = Extra;
    type Event = ToolRequest;
    const CLI: &'static str = "echo";

    fn request(request: ToolRequest) -> ToolRequest {
        request
    }

    async fn tools_call(
        &self,
        route: Arc<Route<Self>>,
        id: Value,
        params: Value,
        streams: bool,
    ) -> Response<Answer> {
        let name = params["name"].as_str().unwrap_or_default();
        result_reply(
            &id,
            json!({"name": name, "streams": streams, "marker": route.marker}),
        )
    }
}

struct Sent {
    status: String,
    headers: String,
    body: String,
}

/// A request to the endpoint, the parts of it a test varies.
struct Req<'a> {
    method: &'a str,
    path: &'a str,
    host: Option<String>,
    auth: Option<&'a str>,
    origin: bool,
    accept: &'a str,
    body: Vec<u8>,
}

impl<'a> Req<'a> {
    fn post(path: &'a str, auth: Option<&'a str>, body: &Value) -> Self {
        Self {
            method: "POST",
            path,
            host: None,
            auth,
            origin: false,
            accept: "application/json, text/event-stream",
            body: body.to_string().into_bytes(),
        }
    }
}

async fn send(port: u16, req: Req<'_>) -> Sent {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let host = req.host.unwrap_or_else(|| format!("127.0.0.1:{port}"));
    let auth = req
        .auth
        .map(|a| format!("Authorization: Bearer {a}\r\n"))
        .unwrap_or_default();
    let origin = if req.origin {
        "Origin: http://page.example\r\n"
    } else {
        ""
    };
    let head = format!(
        "{} {} HTTP/1.1\r\nHost: {host}\r\n{auth}{origin}Content-Type: application/json\r\n\
         Accept: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        req.method,
        req.path,
        req.accept,
        req.body.len()
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(&req.body).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap_or((&answer, ""));
    let (status, headers) = head.split_once("\r\n").unwrap_or((head, ""));
    Sent {
        status: status.to_owned(),
        headers: headers.to_ascii_lowercase(),
        body: body.to_owned(),
    }
}

fn tool() -> ToolSpec {
    ToolSpec::new("files__read", "Reads a file.", json!({"type": "object"}))
}

#[test]
fn a_tool_marked_deferred_is_listed_whole_by_every_cli() {
    // Codex and Gemini CLI list every definition: only Claude Code's dialect defers one.
    assert_eq!(tool_entry(&tool().with_deferred(true)), tool_entry(&tool()));
}

async fn served() -> (
    Arc<Endpoint<Echo>>,
    Arc<Route<Echo>>,
    mpsc::Receiver<ToolRequest>,
) {
    let endpoint = Endpoint::serve(Echo).await.unwrap();
    let (tx, rx) = mpsc::channel(4);
    let route = endpoint.register("r_1", "secret".into(), vec![tool()], tx);
    (endpoint, route, rx)
}

fn rpc(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": 7, "method": method, "params": params})
}

#[tokio::test]
async fn a_request_is_refused_unless_it_is_a_loopback_post_with_the_credential() {
    let (endpoint, _route, _rx) = served().await;
    let port = endpoint.port();
    let ping = rpc("ping", Value::Null);

    let mut req = Req::post("/mcp/r_1", Some("secret"), &ping);
    req.origin = true;
    assert!(send(port, req).await.status.contains("403"), "an Origin");

    let mut req = Req::post("/mcp/r_1", Some("secret"), &ping);
    req.host = Some("evil.example".into());
    assert!(send(port, req).await.status.contains("403"), "another Host");

    let req = Req::post("/other", Some("secret"), &ping);
    assert!(
        send(port, req).await.status.contains("404"),
        "no /mcp/ prefix"
    );
    let req = Req::post("/mcp/r_9", Some("secret"), &ping);
    assert!(
        send(port, req).await.status.contains("404"),
        "an unknown route"
    );

    let req = Req::post("/mcp/r_1", None, &ping);
    assert!(
        send(port, req).await.status.contains("401"),
        "no credential"
    );
    let req = Req::post("/mcp/r_1", Some("secreT"), &ping);
    assert!(
        send(port, req).await.status.contains("401"),
        "a wrong credential"
    );
    let req = Req::post("/mcp/r_1", Some("secret-longer"), &ping);
    assert!(
        send(port, req).await.status.contains("401"),
        "a longer credential"
    );

    let mut req = Req::post("/mcp/r_1", Some("secret"), &ping);
    req.method = "GET";
    assert!(send(port, req).await.status.contains("405"), "a GET");
}

#[tokio::test]
async fn a_dialect_that_lists_nothing_of_its_own_lists_the_tools_as_before() {
    let (endpoint, _route, _rx) = served().await;
    let list = rpc("tools/list", Value::Null);
    let sent = send(
        endpoint.port(),
        Req::post("/mcp/r_1", Some("secret"), &list),
    )
    .await;
    // The reply as it was written before a dialect could add to an entry, byte for byte.
    let was = json!({"jsonrpc": "2.0", "id": 7, "result": {"tools": [{
        "name": "files__read", "description": "Reads a file.", "inputSchema": {"type": "object"},
    }]}});
    assert_eq!(sent.body, was.to_string());
}

#[tokio::test]
async fn a_route_registered_with_its_extra_holds_it() {
    let endpoint = Endpoint::serve(Echo).await.unwrap();
    let (tx, _rx) = mpsc::channel(4);
    let extra = Extra { marker: 9 };
    let route = endpoint.register_with("r_1", "secret".into(), vec![tool()], tx, extra);
    assert_eq!(route.marker, 9);
    let call = rpc("tools/call", json!({"name": "files__read"}));
    let sent = send(
        endpoint.port(),
        Req::post("/mcp/r_1", Some("secret"), &call),
    )
    .await;
    let answer: Value = serde_json::from_str(&sent.body).unwrap();
    assert_eq!(answer["result"]["marker"], 9);
}

#[tokio::test]
async fn an_oversized_body_is_refused() {
    let (endpoint, _route, _rx) = served().await;
    let mut req = Req::post("/mcp/r_1", Some("secret"), &Value::Null);
    req.body = vec![b' '; MAX_BODY + 1];
    let sent = send(endpoint.port(), req).await;
    assert!(sent.status.contains("413"), "{}", sent.status);
}

#[tokio::test]
async fn the_endpoint_speaks_the_json_rpc_of_mcp_itself() {
    let (endpoint, _route, _rx) = served().await;
    let port = endpoint.port();
    let call = |body: Value| async move {
        let sent = send(port, Req::post("/mcp/r_1", Some("secret"), &body)).await;
        (sent.status.clone(), sent.headers.clone(), sent.body)
    };

    let (status, headers, body) =
        call(rpc("initialize", json!({"protocolVersion": "2024-11-05"}))).await;
    assert!(status.contains("200"), "{status}");
    assert!(headers.contains("application/json"), "{headers}");
    let answer: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(answer["id"], 7);
    assert_eq!(answer["result"]["protocolVersion"], "2024-11-05");
    assert_eq!(answer["result"]["serverInfo"]["name"], "papote");

    let (_, _, body) = call(rpc("initialize", json!({"protocolVersion": "1999-01-01"}))).await;
    let answer: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(answer["result"]["protocolVersion"], PROTOCOL);

    let (_, _, body) = call(rpc("ping", Value::Null)).await;
    let answer: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(answer["result"], json!({}));

    let (_, _, body) = call(rpc("tools/list", Value::Null)).await;
    let answer: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(answer["result"]["tools"][0]["name"], "files__read");
    assert_eq!(answer["result"]["tools"][0]["description"], "Reads a file.");
    assert_eq!(
        answer["result"]["tools"][0]["inputSchema"],
        json!({"type": "object"})
    );

    let (_, _, body) = call(rpc("nope", Value::Null)).await;
    let answer: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(answer["error"]["code"], -32601);

    let (status, _, body) =
        call(json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).await;
    assert!(status.contains("202"), "{status}");
    assert!(body.is_empty(), "{body}");
}

#[tokio::test]
async fn a_body_that_is_not_json_gets_a_parse_error() {
    let (endpoint, _route, _rx) = served().await;
    let mut req = Req::post("/mcp/r_1", Some("secret"), &Value::Null);
    req.body = b"{not json".to_vec();
    let sent = send(endpoint.port(), req).await;
    let answer: Value = serde_json::from_str(&sent.body).unwrap();
    assert_eq!(answer["error"]["code"], -32700);
    assert_eq!(answer["id"], Value::Null);
}

#[tokio::test]
async fn a_tools_call_goes_to_the_dialect_with_the_route_and_whether_the_client_streams() {
    let (endpoint, _route, _rx) = served().await;
    let port = endpoint.port();
    let call = rpc("tools/call", json!({"name": "files__read"}));

    let sent = send(port, Req::post("/mcp/r_1", Some("secret"), &call)).await;
    let answer: Value = serde_json::from_str(&sent.body).unwrap();
    assert_eq!(answer["result"]["name"], "files__read");
    assert_eq!(answer["result"]["streams"], true);
    assert_eq!(answer["result"]["marker"], 0);

    let mut req = Req::post("/mcp/r_1", Some("secret"), &call);
    req.accept = "application/json";
    let answer: Value = serde_json::from_str(&send(port, req).await.body).unwrap();
    assert_eq!(answer["result"]["streams"], false);
}

#[tokio::test]
async fn unregistering_closes_the_route_only_while_it_is_the_registered_one() {
    let (endpoint, route, _rx) = served().await;
    let port = endpoint.port();
    let ping = rpc("ping", Value::Null);

    // A newer route took the name: closing the old one leaves the new one open.
    let (tx, _rx2) = mpsc::channel(1);
    let newer = endpoint.register("r_1", "other".into(), vec![], tx);
    endpoint.unregister("r_1", &route);
    let sent = send(port, Req::post("/mcp/r_1", Some("other"), &ping)).await;
    assert!(sent.status.contains("200"), "{}", sent.status);

    endpoint.unregister("r_1", &newer);
    let sent = send(port, Req::post("/mcp/r_1", Some("other"), &ping)).await;
    assert!(sent.status.contains("404"), "{}", sent.status);
}

#[tokio::test]
async fn a_dispatched_call_counts_while_it_waits_and_returns_the_engines_answer() {
    let (endpoint, route, mut rx) = served().await;
    let _ = &endpoint;
    let waiting = {
        let route = route.clone();
        tokio::spawn(async move {
            dispatch(&route, "call-1", |to| -> Box<dyn ToolReply> {
                Box::new(Reply(to))
            })
            .await
        })
    };
    let request = rx.recv().await.unwrap();
    assert_eq!(request.call_id.0, "call-1");
    assert_eq!(route.in_flight(), 1);
    request.reply.send(ToolAnswer::text("done", false));
    let answer = waiting.await.unwrap().unwrap();
    assert_eq!(answer.content, "done");
    assert_eq!(route.in_flight(), 0);
}

#[tokio::test]
async fn a_dispatched_call_the_segment_never_answers_ends_with_the_segment() {
    let (endpoint, route, mut rx) = served().await;
    let waiting = {
        let route = route.clone();
        tokio::spawn(async move {
            dispatch(&route, "call-2", |to| -> Box<dyn ToolReply> {
                Box::new(Reply(to))
            })
            .await
        })
    };
    // The engine holds the call: its reply is dropped unanswered.
    drop(rx.recv().await.unwrap());
    tokio::task::yield_now().await;
    endpoint.unregister("r_1", &route);
    let error = waiting.await.unwrap().unwrap_err();
    assert_eq!(error["isError"], true);
    assert!(
        error["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("run ended")
    );
    assert_eq!(route.in_flight(), 0);
}

#[tokio::test]
async fn a_dispatched_call_to_a_segment_that_is_gone_ends_with_the_route() {
    let (endpoint, route, rx) = served().await;
    drop(rx);
    endpoint.unregister("r_1", &route);
    let error = dispatch(&route, "call-3", |to| -> Box<dyn ToolReply> {
        Box::new(Reply(to))
    })
    .await
    .unwrap_err();
    assert_eq!(error["isError"], true);
}

struct Reply(oneshot::Sender<ToolAnswer>);

impl ToolReply for Reply {
    fn send(self: Box<Self>, answer: ToolAnswer) {
        let _ = self.0.send(answer);
    }
}

#[test]
fn the_protocol_version_asked_is_echoed_when_supported_else_ours() {
    assert_eq!(negotiate(Some("2025-03-26")), "2025-03-26");
    assert_eq!(negotiate(Some("2024-11-05")), "2024-11-05");
    assert_eq!(negotiate(Some("1999-01-01")), PROTOCOL);
    assert_eq!(negotiate(None), PROTOCOL);
}

#[test]
fn credentials_compare_equal_only_when_every_byte_matches() {
    assert!(same("secret", "secret"));
    assert!(same("", ""));
    assert!(!same("secret", "secreT"));
    assert!(!same("secret", "secrets"));
    assert!(!same("secret", ""));
}

#[test]
fn a_call_result_is_the_text_then_an_item_per_image() {
    let answer = ToolAnswer {
        content: "shot".into(),
        is_error: false,
        images: vec![SegmentImage {
            mime: ImageMime::Png,
            data: vec![1, 2, 3],
        }],
    };
    let result = call_result(answer);
    assert_eq!(result["isError"], false);
    assert_eq!(
        result["content"][0],
        json!({"type": "text", "text": "shot"})
    );
    assert_eq!(result["content"][1]["type"], "image");
    assert_eq!(result["content"][1]["data"], "AQID");
    assert_eq!(result["content"][1]["mimeType"], "image/png");
    assert_eq!(call_result(ToolAnswer::text("bad", true))["isError"], true);
}

#[test]
fn a_tool_error_is_an_error_result_saying_its_text() {
    assert_eq!(
        tool_error("nope".into()),
        json!({"content": [{"type": "text", "text": "nope"}], "isError": true})
    );
}

#[test]
fn the_replies_carry_their_status_and_json() {
    assert_eq!(status(StatusCode::ACCEPTED).status(), StatusCode::ACCEPTED);
    let r = reply(&json!({"a": 1}));
    assert_eq!(r.status(), StatusCode::OK);
    assert_eq!(r.headers()[CONTENT_TYPE], "application/json");
    let r = result_reply(&json!(3), json!({"ok": true}));
    assert_eq!(r.status(), StatusCode::OK);
}
