//! The endpoint: calls matched to the stream by tool and arguments, and the guards of a route.

use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[test]
fn a_call_takes_the_oldest_announced_call_with_its_arguments_else_its_tool() {
    let seen = Seen::default();
    seen.add("x-item_1", "files__read", &json!({"path": "a"}));
    seen.add("x-item_2", "files__read", &json!({"path": "b"}));
    seen.add("x-item_3", "git__status", &Value::Null);
    assert_eq!(
        seen.take("files__read", &json!({"path": "b"})).as_deref(),
        Some("x-item_2")
    );
    assert_eq!(
        seen.take("git__status", &json!({})).as_deref(),
        Some("x-item_3")
    );
    // Arguments the CLI did not report, or reshaped: the oldest call of the tool.
    assert_eq!(
        seen.take("files__read", &json!({"path": "c"})).as_deref(),
        Some("x-item_1")
    );
    assert_eq!(
        seen.take("files__read", &json!({"path": "a"})),
        None,
        "each is taken once"
    );
}

/// Sends one HTTP request to the endpoint and returns the status line and the body.
async fn send(
    port: u16,
    path: &str,
    headers: &str,
    auth: Option<&str>,
    body: &Value,
) -> (String, String) {
    let mut stream = tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .unwrap();
    let body = body.to_string();
    let auth = auth
        .map(|a| format!("Authorization: Bearer {a}\r\n"))
        .unwrap_or_default();
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{auth}{headers}Content-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    let status = answer.lines().next().unwrap_or_default().to_owned();
    let body = answer
        .split("\r\n\r\n")
        .nth(1)
        .unwrap_or_default()
        .to_owned();
    (status, body)
}

#[tokio::test]
async fn a_route_lists_its_tools_and_hands_a_matched_call_to_the_segment() {
    let endpoint = Endpoint::start().await.unwrap();
    let (tx, mut rx) = mpsc::channel(8);
    let tool = ToolSpec {
        name: "files__read".into(),
        description: "Reads a file.".into(),
        input_schema: json!({"type": "object"}),
    };
    let route = endpoint.register("r_1", "secret".into(), vec![tool], tx);
    let port = endpoint.port();

    let init = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
        "params": {"protocolVersion": "2025-03-26"}});
    let (status, body) = send(port, "/mcp/r_1", "", Some("secret"), &init).await;
    assert!(status.contains("200"), "{status}");
    assert!(body.contains("\"2025-03-26\""), "{body}");
    let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
    let (status, _) = send(port, "/mcp/r_1", "", None, &list).await;
    assert!(status.contains("401"), "{status}");
    let (status, _) = send(port, "/mcp/r_2", "", Some("secret"), &list).await;
    assert!(status.contains("404"), "{status}");
    let page = "Origin: http://evil.example\r\n";
    let (status, _) = send(port, "/mcp/r_1", page, Some("secret"), &list).await;
    assert!(status.contains("403"), "{status}");
    let (status, body) = send(port, "/mcp/r_1", "", Some("secret"), &list).await;
    assert!(status.contains("200"), "{status}");
    assert!(body.contains("\"files__read\""), "{body}");

    route
        .seen
        .add("x-item_1", "files__read", &json!({"path": "a"}));
    let call = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": {"name": "files__read", "arguments": {"path": "a"}}});
    let calling =
        tokio::spawn(async move { send(port, "/mcp/r_1", "", Some("secret"), &call).await });
    let Some(Item::Request(request)) = rx.recv().await else {
        panic!("a request");
    };
    assert_eq!(request.call_id.0, "x-item_1");
    assert_eq!(route.in_flight(), 1);
    request.reply.send(ToolAnswer::text("contents", false));
    let (status, body) = calling.await.unwrap();
    assert!(status.contains("200"), "{status}");
    let answer: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(answer["result"]["content"][0]["text"], "contents");
    assert_eq!(answer["result"]["isError"], false);
    endpoint.unregister("r_1", &route);
}
