//! The endpoint over real loopback HTTP, a client written by hand.

use super::*;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use papote_core::attachment::ImageMime;
use papote_core::outside::SegmentImage;
use papote_core::provider::ToolSpec;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;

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

/// A POST from a client that reads event streams, as `claude` is: the whole raw answer.
async fn post_raw(port: u16, path: &str, body: &Value) -> String {
    let body = body.to_string();
    let head = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nAuthorization: Bearer c0ffee\r\n\
         Content-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    stream
        .write_all(format!("{head}\r\n{body}").as_bytes())
        .await
        .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    answer
}

/// The JSON-RPC messages of a streamed answer, in order.
fn events(answer: &str) -> Vec<Value> {
    answer
        .lines()
        .filter_map(|l| l.strip_prefix("data: "))
        .map(|d| serde_json::from_str(d).unwrap())
        .collect()
}

/// A `tools/call` of `files__read` announced as `id`, from a client that takes progress.
fn long_call(id: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {
        "name": "files__read",
        "_meta": {"claudecode/toolUseId": id, "progressToken": "p1"}}})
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
async fn it_lists_what_the_segment_defers_and_the_tool_that_is_always_deferred() {
    let endpoint = Endpoint::start().await.unwrap();
    let port = endpoint.port();
    let (tx, _rx) = mpsc::channel(crate::segment::CHANNEL);
    let offer = Offer {
        search: true,
        deferred: ["files__write".to_owned()].into(),
        keeper: Default::default(),
    };
    let mut write = tool();
    write.name = "files__write".into();
    let tools = vec![tool(), write];
    let _route = endpoint.register_with("r_1", "c0ffee".into(), tools, tx, Extras::of(offer));
    let list = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"});
    let (_, body) = post(port, "/mcp/r_1", &[AUTH], &list).await;
    let listed = body.unwrap()["result"]["tools"].clone();
    let names: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["files__read", "files__write", "papote__more_tools"]);
    assert_eq!(listed[0].get("_meta"), None);
    assert_eq!(listed[1]["_meta"]["anthropic/alwaysLoad"], false);
    assert_eq!(listed[2]["_meta"]["anthropic/alwaysLoad"], false);
}

#[tokio::test]
async fn a_call_of_the_tool_that_does_nothing_goes_to_the_engine_like_any_unlisted_name() {
    let endpoint = Endpoint::start().await.unwrap();
    let port = endpoint.port();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let offer = Offer {
        search: true,
        ..Offer::default()
    };
    let route = endpoint.register_with("r_1", "c0ffee".into(), vec![tool()], tx, Extras::of(offer));
    let call = json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
        "name": "papote__more_tools", "_meta": {"claudecode/toolUseId": "toolu_3"}}});
    let asking = tokio::spawn(async move { post(port, "/mcp/r_1", &[AUTH], &call).await });
    route.seen.add("toolu_3");
    let Some(Item::Request(request)) = rx.recv().await else {
        panic!("the call did not reach the engine");
    };
    request
        .reply
        .send(ToolAnswer::text("unknown tool: papote.more_tools", true));
    let (_, body) = asking.await.unwrap();
    let result = body.unwrap()["result"].clone();
    assert_eq!(
        result["content"][0]["text"],
        "unknown tool: papote.more_tools"
    );
    assert_eq!(result["isError"], true);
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
async fn an_unannounced_call_is_an_error_result() {
    let endpoint = Endpoint::start().await.unwrap();
    let port = endpoint.port();
    let (tx, _rx) = mpsc::channel(crate::segment::CHANNEL);
    let _route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    let call = json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call",
        "params": {"name": "files__read", "_meta": {}}});
    let (_, body) = post(port, "/mcp/r_1", &[AUTH], &call).await;
    assert_eq!(body.unwrap()["result"]["isError"], true);
}

#[tokio::test]
async fn a_name_the_segment_does_not_list_goes_to_the_engine_whose_answer_is_sent() {
    // The engine names a tool of the workspace that is not offered; the route never words it.
    let endpoint = Endpoint::start().await.unwrap();
    let port = endpoint.port();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    let call = json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {
        "name": "papote__read_conversation", "_meta": {"claudecode/toolUseId": "toolu_2"}}});
    let asking = tokio::spawn(async move { post(port, "/mcp/r_1", &[AUTH], &call).await });
    route.seen.add("toolu_2");
    let Some(Item::Request(request)) = rx.recv().await else {
        panic!("the call did not reach the engine");
    };
    assert_eq!(request.call_id.0, "toolu_2");
    let named = "papote.read_conversation exists but is not available to this conversation.";
    request.reply.send(ToolAnswer::text(named, true));
    let (_, body) = asking.await.unwrap();
    let result = body.unwrap()["result"].clone();
    assert_eq!(result["content"][0]["text"], named);
    assert_eq!(result["isError"], true);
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

/// The beat of the tests that wait for one.
const SHORT: Duration = Duration::from_millis(25);

#[tokio::test]
async fn a_long_call_sends_progress_until_its_result() {
    let endpoint = Endpoint::start_with(SHORT).await.unwrap();
    let port = endpoint.port();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    route.seen.add("toolu_1");
    let asking =
        tokio::spawn(async move { post_raw(port, "/mcp/r_1", &long_call("toolu_1")).await });
    let Some(Item::Request(request)) = rx.recv().await else {
        panic!("no request");
    };
    // Several beats with no result, as a nested agent or a build leaves.
    tokio::time::sleep(SHORT * 8).await;
    assert_eq!(route.in_flight(), 1, "the call still runs while it beats");
    request.reply.send(ToolAnswer::text("contents", false));
    let answer = asking.await.unwrap();

    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    assert!(
        answer
            .to_ascii_lowercase()
            .contains("content-type: text/event-stream"),
        "{answer}"
    );
    let mut events = events(&answer);
    let response = events.pop().expect("the response ends the stream");
    assert_eq!(response["id"], 3);
    assert_eq!(response["result"]["content"][0]["text"], "contents");
    assert_eq!(response["result"]["isError"], false);
    assert!(events.len() >= 2, "a beat per interval: {events:?}");
    let mut last = 0;
    for beat in &events {
        assert_eq!(beat["method"], "notifications/progress");
        assert_eq!(beat["params"]["progressToken"], "p1");
        assert!(beat.get("id").is_none(), "a notification has no id");
        let said = beat["params"]["message"].as_str().unwrap();
        assert!(said.starts_with("files__read is still running"), "{said}");
        let progress = beat["params"]["progress"].as_u64().unwrap();
        assert!(progress > last, "progress grows: {events:?}");
        last = progress;
    }
    assert_eq!(route.in_flight(), 0);
}

#[tokio::test]
async fn a_call_is_streamed_only_when_long_and_only_to_a_client_that_takes_progress() {
    let endpoint = Endpoint::start_with(SHORT).await.unwrap();
    let port = endpoint.port();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    let answering = tokio::spawn(async move {
        // The first call is answered at once, the second after several beats.
        for wait in [Duration::ZERO, SHORT * 6] {
            let Some(Item::Request(request)) = rx.recv().await else {
                panic!("no request");
            };
            tokio::time::sleep(wait).await;
            request.reply.send(ToolAnswer::text("contents", false));
        }
    });

    // Quick: JSON, though the client takes progress.
    route.seen.add("toolu_1");
    let answer = post_raw(port, "/mcp/r_1", &long_call("toolu_1")).await;
    assert!(
        answer
            .to_ascii_lowercase()
            .contains("content-type: application/json"),
        "{answer}"
    );
    assert!(events(&answer).is_empty(), "{answer}");

    // Long, with no progress token: JSON, once the result is there.
    route.seen.add("toolu_2");
    let mut call = long_call("toolu_2");
    call["params"]["_meta"] = json!({"claudecode/toolUseId": "toolu_2"});
    let accept = ("Accept", "application/json, text/event-stream");
    let (code, body) = post(port, "/mcp/r_1", &[AUTH, accept], &call).await;
    assert_eq!(code, 200);
    assert_eq!(body.unwrap()["result"]["content"][0]["text"], "contents");
    answering.await.unwrap();
}

#[tokio::test]
async fn a_streamed_call_its_client_drops_leaves_nothing_in_flight() {
    let endpoint = Endpoint::start_with(SHORT).await.unwrap();
    let port = endpoint.port();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    route.seen.add("toolu_1");
    let body = long_call("toolu_1").to_string();
    let head = format!(
        "POST /mcp/r_1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nAuthorization: Bearer c0ffee\r\n\
         Content-Length: {}\r\n",
        body.len()
    );
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    stream
        .write_all(format!("{head}\r\n{body}").as_bytes())
        .await
        .unwrap();
    // Kept, so the call runs on as one the engine is serving does.
    let Some(Item::Request(_request)) = rx.recv().await else {
        panic!("no request");
    };
    let mut read = Vec::new();
    while !String::from_utf8_lossy(&read).contains("notifications/progress") {
        let mut some = [0u8; 1024];
        let n = stream.read(&mut some).await.unwrap();
        assert!(n > 0, "the stream ended before a beat");
        read.extend_from_slice(&some[..n]);
    }
    assert_eq!(route.in_flight(), 1);
    // The client gives the call up.
    drop(stream);
    let gone = async {
        while route.in_flight() > 0 {
            tokio::time::sleep(SHORT).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(10), gone)
        .await
        .expect("the stream's call is dropped with its connection");
}

#[tokio::test]
async fn a_result_that_comes_late_is_handed_over_with_the_next_call() {
    let endpoint = Endpoint::start().await.unwrap();
    let (tx, mut rx) = mpsc::channel(crate::segment::CHANNEL);
    let route = endpoint.register("r_1", "c0ffee".into(), vec![tool()], tx);
    let params = |id: &str| json!({"name": "files__read", "_meta": {"claudecode/toolUseId": id}});
    let start = |id: &'static str| {
        route.seen.add(id);
        let route = route.clone();
        let params = params(id);
        tokio::spawn(async move { call(&route, &params).await })
    };

    // The client gives the first call up while the engine still runs it.
    let first = start("toolu_1");
    let Some(Item::Request(late)) = rx.recv().await else {
        panic!("no request");
    };
    first.abort();
    assert!(first.await.unwrap_err().is_cancelled());
    late.reply
        .send(ToolAnswer::text("the sub-agent's report", false));

    // Its result comes with the next call's, ahead of it, and once.
    let second = start("toolu_2");
    let Some(Item::Request(request)) = rx.recv().await else {
        panic!("no request");
    };
    request.reply.send(ToolAnswer::text("second", false));
    let result = second.await.unwrap();
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(
        text.starts_with("[Papote] These earlier tool calls finished after your client"),
        "{text}"
    );
    assert!(
        text.contains("- files__read (call toolu_1): result: the sub-agent's report"),
        "{text}"
    );
    assert!(
        text.ends_with("[Papote] The result of this call (files__read):\nsecond"),
        "{text}"
    );
    assert_eq!(result["isError"], false);

    let third = start("toolu_3");
    let Some(Item::Request(request)) = rx.recv().await else {
        panic!("no request");
    };
    request.reply.send(ToolAnswer::text("third", false));
    assert_eq!(third.await.unwrap()["content"][0]["text"], "third");
}
