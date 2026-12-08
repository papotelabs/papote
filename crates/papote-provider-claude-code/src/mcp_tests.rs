//! The endpoint over real loopback HTTP, a client written by hand.

use super::*;
use papote_core::attachment::ImageMime;
use papote_core::outside::SegmentImage;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

async fn post(
    port: u16,
    path: &str,
    headers: &[(&str, &str)],
    body: &Value,
) -> (u16, Option<Value>) {
    let body = body.to_string();
    let mut head = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    stream
        .write_all(format!("{head}\r\n{body}").as_bytes())
        .await
        .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    let code = answer[9..12].parse().unwrap();
    let json = answer
        .split_once("\r\n\r\n")
        .and_then(|(_, b)| serde_json::from_str(b).ok());
    (code, json)
}

fn tool() -> ToolSpec {
    ToolSpec {
        name: "files__read".into(),
        description: "Reads a file".into(),
        input_schema: json!({"type": "object"}),
    }
}

const AUTH: (&str, &str) = ("Authorization", "Bearer c0ffee");

#[tokio::test]
async fn it_lists_the_tools_to_the_holder_of_the_credential_only() {
    let endpoint = Endpoint::start().await.unwrap();
    let port = endpoint.port();
    let (tx, _rx) = mpsc::channel(crate::segment::CHANNEL);
    let _route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});

    let (code, body) = post(port, "/mcp/r_1", &[AUTH], &list).await;
    assert_eq!(code, 200);
    assert_eq!(body.unwrap()["result"]["tools"][0]["name"], "files__read");
    let init = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": {"protocolVersion": "2025-03-26"}});
    let (_, body) = post(port, "/mcp/r_1", &[AUTH], &init).await;
    assert_eq!(body.unwrap()["result"]["protocolVersion"], "2025-03-26");
    let unknown = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": {"protocolVersion": "2099-01-01"}});
    let (_, body) = post(port, "/mcp/r_1", &[AUTH], &unknown).await;
    assert_eq!(body.unwrap()["result"]["protocolVersion"], "2025-06-18");
    let note = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    assert_eq!(post(port, "/mcp/r_1", &[AUTH], &note).await.0, 202);
    let discover = json!({"jsonrpc": "2.0", "id": 2, "method": "server/discover"});
    let (_, body) = post(port, "/mcp/r_1", &[AUTH], &discover).await;
    assert_eq!(body.unwrap()["error"]["code"], -32601);

    let wrong = ("Authorization", "Bearer c0ffef");
    assert_eq!(post(port, "/mcp/r_1", &[wrong], &list).await.0, 401);
    assert_eq!(post(port, "/mcp/r_1", &[], &list).await.0, 401);
    assert_eq!(post(port, "/mcp/r_2", &[AUTH], &list).await.0, 404);
    let page = ("Origin", "http://evil.example");
    assert_eq!(post(port, "/mcp/r_1", &[AUTH, page], &list).await.0, 403);
}

#[tokio::test]
async fn a_call_waits_for_its_tool_use_then_for_the_engine() {
    let endpoint = Endpoint::start().await.unwrap();
    let port = endpoint.port();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    let call = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
        "name": "files__read", "arguments": {"path": "a"},
        "_meta": {"claudecode/toolUseId": "toolu_1"}}});
    let asking = tokio::spawn(async move { post(port, "/mcp/r_1", &[AUTH], &call).await });
    route.seen.add("toolu_1");
    let Some(Item::Request(request)) = rx.recv().await else {
        panic!("no request");
    };
    assert_eq!(request.call_id.0, "toolu_1");
    assert_eq!(route.in_flight(), 1);
    request.reply.send(ToolAnswer {
        content: "contents".into(),
        is_error: false,
        images: vec![SegmentImage {
            mime: ImageMime::Png,
            data: b"PNG-bytes".to_vec(),
        }],
    });
    let (code, body) = asking.await.unwrap();
    assert_eq!(code, 200);
    let result = &body.unwrap()["result"];
    assert_eq!(result["content"][0]["text"], "contents");
    // The tool's image follows its text as an MCP `image` item.
    assert_eq!(
        result["content"][1],
        json!({"type": "image", "data": STANDARD.encode(b"PNG-bytes"), "mimeType": "image/png"})
    );
    assert_eq!(result["isError"], false);
    assert_eq!(route.in_flight(), 0);
}

#[tokio::test]
async fn a_held_call_ends_only_with_its_segment() {
    let endpoint = Endpoint::start().await.unwrap();
    let port = endpoint.port();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    route.seen.add("toolu_1");
    let call = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
        "name": "files__read", "_meta": {"claudecode/toolUseId": "toolu_1"}}});
    let asking = tokio::spawn(async move { post(port, "/mcp/r_1", &[AUTH], &call).await });
    let Some(Item::Request(request)) = rx.recv().await else {
        panic!("no request");
    };
    drop(request);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(
        !asking.is_finished(),
        "a held call gets no answer while the segment lives"
    );
    endpoint.unregister("r_1", &route);
    let (_, body) = asking.await.unwrap();
    assert_eq!(body.unwrap()["result"]["isError"], true);
}

#[tokio::test]
async fn an_unknown_tool_or_an_unannounced_call_is_an_error_result() {
    let endpoint = Endpoint::start().await.unwrap();
    let port = endpoint.port();
    let (tx, _rx) = mpsc::channel(crate::segment::CHANNEL);
    let _route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    let call = |name: &str, meta: Value| {
        json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call",
            "params": {"name": name, "_meta": meta}})
    };
    let (_, body) = post(port, "/mcp/r_1", &[AUTH], &call("Bash", json!({}))).await;
    let text = body.unwrap()["result"]["content"][0]["text"].clone();
    assert_eq!(text, "unknown tool: Bash");
    let (_, body) = post(port, "/mcp/r_1", &[AUTH], &call("files__read", json!({}))).await;
    assert_eq!(body.unwrap()["result"]["isError"], true);
}

#[tokio::test]
async fn a_call_dropped_while_it_waits_leaves_nothing_in_flight() {
    let endpoint = Endpoint::start().await.unwrap();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    route.seen.add("toolu_1");
    let params = json!({"name": "files__read", "_meta": {"claudecode/toolUseId": "toolu_1"}});
    let calling = tokio::spawn({
        let route = route.clone();
        async move { call(&route, &params).await }
    });
    // Kept, so the call waits for its answer as one the engine is running does.
    let Some(Item::Request(_request)) = rx.recv().await else {
        panic!("the call reached the segment");
    };
    assert_eq!(route.in_flight(), 1);
    // As hyper does when claude closes the connection.
    calling.abort();
    assert!(calling.await.unwrap_err().is_cancelled());
    assert_eq!(
        route.in_flight(),
        0,
        "the dropped call is no longer counted"
    );
}
