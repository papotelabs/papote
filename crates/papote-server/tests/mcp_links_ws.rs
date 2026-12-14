//! Settings › MCP servers over the socket (wiki: External MCP servers › Methods): `mcp.test`
//! asks to confirm a local address before any request and creates nothing, `mcp.add` saves a
//! tested draft with its secret and turns it on, the topic `mcpLinks` follows each change, and
//! `mcp.setTool`, `mcp.enable`, `mcp.check`, `mcp.update` and `mcp.remove` act on the saved
//! link, with the errors the page reads. The outside server is a small modern-era MCP server
//! on loopback, which records what it was sent.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_plugin_host::Catalog;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A made-up value, never a real token.
const TOKEN: &str = "test-token-not-real";

/// What the fake MCP server was sent: each request's method and `Authorization`.
pub type Seen = Arc<Mutex<Vec<(String, Option<String>)>>>;

/// A modern-era MCP server on `127.0.0.1` listing the tools `search` and `delete`.
pub async fn mcp_server() -> (u16, Seen) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen: Seen = Arc::default();
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            tokio::spawn(serve(stream, log.clone()));
        }
    });
    (port, seen)
}

/// Answers each request of one connection until it closes.
async fn serve(mut stream: TcpStream, seen: Seen) {
    let mut buf = Vec::new();
    loop {
        let Some(end) = find(&buf, b"\r\n\r\n") else {
            let mut chunk = [0u8; 4096];
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
            continue;
        };
        let head = String::from_utf8_lossy(&buf[..end]).to_string();
        let header = |name: &str| {
            head.lines().find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
            })
        };
        let length: usize = header("content-length").map_or(0, |v| v.parse().unwrap());
        while buf.len() < end + 4 + length {
            let mut chunk = [0u8; 4096];
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
        let body: Value = serde_json::from_slice(&buf[end + 4..end + 4 + length]).unwrap();
        buf.drain(..end + 4 + length);
        let method = body["method"].as_str().unwrap_or_default().to_owned();
        seen.lock()
            .unwrap()
            .push((method.clone(), header("authorization")));
        let result = match method.as_str() {
            "server/discover" => json!({ "resultType": "complete",
                "supportedVersions": ["2026-07-28"], "capabilities": { "tools": {} },
                "_meta": { "io.modelcontextprotocol/serverInfo": { "name": "lab" } } }),
            "tools/list" => json!({ "resultType": "complete", "tools": [
                { "name": "search", "description": "Searches.", "inputSchema": { "type": "object" } },
                { "name": "delete", "description": "Deletes.", "inputSchema": { "type": "object" } }
            ] }),
            _ => json!({ "resultType": "complete" }),
        };
        let answer = json!({ "jsonrpc": "2.0", "id": body["id"], "result": result }).to_string();
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{answer}",
            answer.len()
        );
        if stream.write_all(reply.as_bytes()).await.is_err() {
            return;
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// A server whose plugin `clashy` (a manifest without a backend) is added to `default`, with
/// the MCP servers experimental feature on (off by default: `mcp_servers_flag_ws`).
async fn papote(dir: &std::path::Path) -> Server {
    let plugin = dir.join("plugins/clashy");
    std::fs::create_dir_all(&plugin).unwrap();
    let m = json!({ "id": "clashy", "name": "Clashy", "version": "1.0.0", "api": 1 });
    std::fs::write(plugin.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let server = start_with_secrets(catalog, Arc::new(MemorySecretStore::new(true))).await;
    let flag = papote_core::experimental::ExperimentalFlag::McpServers;
    server.app.experimental.set(flag, true).await.unwrap();
    server
}

pub fn draft(id: &str, port: u16, local: bool) -> Value {
    let mut draft = json!({ "id": id, "name": "Lab", "auth": "bearer", "secret": TOKEN,
        "url": format!("http://127.0.0.1:{port}/mcp") });
    if local {
        draft["localAddress"] = json!("127.0.0.1");
    }
    draft
}

fn error(reply: &Value, code: i64) -> &Value {
    assert_eq!(reply["error"]["code"], code, "{reply}");
    &reply["error"]
}

#[tokio::test]
async fn a_link_is_tested_added_changed_and_removed_over_the_socket() {
    let tmp = tempfile::tempdir().unwrap();
    let server = papote(tmp.path()).await;
    let (port, seen) = mcp_server().await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let topic = c.resub("mcpLinks").await;
    assert_eq!(topic["snapshot"], json!({ "links": [] }), "{topic}");

    // A loopback address: confirmed first, before any request.
    let asked = c
        .call("mcp.test", json!({ "draft": draft("lab", port, false) }))
        .await;
    let asked = &asked["result"];
    assert_eq!(asked["outcome"], "needsConfirmation", "{asked}");
    assert_eq!(
        asked["local"],
        json!({ "address": "127.0.0.1", "kind": "loopback" })
    );
    assert!(seen.lock().unwrap().is_empty(), "nothing was sent");

    let tested = c
        .call("mcp.test", json!({ "draft": draft("lab", port, true) }))
        .await;
    let tested = &tested["result"];
    assert_eq!(tested["outcome"], "connected", "{tested}");
    assert_eq!(tested["serverName"], "lab");
    assert_eq!(tested["protocol"]["era"], "modern");
    assert_eq!(tested["tools"][1]["name"], "delete");
    assert!(!tested.to_string().contains(TOKEN), "never echoed");
    let bearer = format!("Bearer {TOKEN}");
    assert!(
        seen.lock()
            .unwrap()
            .iter()
            .all(|(_, auth)| auth.as_deref() == Some(bearer.as_str())),
        "the typed token was sent"
    );
    let listed = c.call("mcp.list", json!({})).await;
    assert_eq!(
        listed["result"]["links"],
        json!([]),
        "a test creates nothing"
    );

    let add = json!({ "draft": draft("lab", port, true), "tools": ["search"],
        "workspace": "default" });
    let added = c.call("mcp.add", add.clone()).await;
    let link = &added["result"]["link"];
    assert_eq!(link["id"], "lab", "{added}");
    assert_eq!(link["status"]["state"], "connected");
    assert_eq!(link["on"], json!(["default"]));
    assert_eq!(
        link["secrets"],
        json!({ "token": true, "header": false, "oauth": false })
    );
    assert_eq!(link["localAddress"], "127.0.0.1");
    assert_eq!(link["tools"][0]["on"], true);
    assert_eq!(link["tools"][1]["on"], false);
    assert!(!added.to_string().contains(TOKEN));
    let patch = c.patch().await;
    assert_eq!(patch["topic"], "mcpLinks", "{patch}");
    assert_eq!(patch["ops"][0]["path"], json!(["links"]));
    assert!(!patch.to_string().contains(TOKEN));

    let again = c.call("mcp.add", add).await;
    assert!(
        error(&again, -32602)["message"]
            .as_str()
            .unwrap()
            .contains("already exists")
    );

    let set = json!({ "link": "lab", "tool": "delete", "on": true, "size": "large" });
    let changed = c.call("mcp.setTool", set).await;
    let delete = &changed["result"]["link"]["tools"][1];
    assert_eq!(
        (delete["on"].clone(), delete["size"].clone()),
        (json!(true), json!("large"))
    );

    let off = json!({ "workspace": "default", "link": "lab", "on": false });
    let off = c.call("mcp.enable", off).await;
    assert_eq!(off["result"]["link"]["on"], json!([]), "{off}");

    let checked = c.call("mcp.check", json!({ "link": "lab" })).await;
    assert_eq!(checked["result"]["link"]["status"]["state"], "connected");

    let mut renamed = draft("lab", port, true);
    renamed["name"] = json!("Lab server");
    renamed.as_object_mut().unwrap().remove("secret");
    let updated = c.call("mcp.update", json!({ "draft": renamed })).await;
    assert_eq!(updated["result"]["link"]["name"], "Lab server", "{updated}");
    assert_eq!(updated["result"]["link"]["secrets"]["token"], true, "kept");

    let removed = c.call("mcp.remove", json!({ "link": "lab" })).await;
    assert_eq!(removed["result"], json!({}), "{removed}");
    let listed = c.call("mcp.list", json!({})).await;
    assert_eq!(listed["result"]["links"], json!([]));
    let gone = c.call("mcp.check", json!({ "link": "lab" })).await;
    assert_eq!(error(&gone, -32001)["data"]["reason"], "unknown-mcp-link");
}

#[tokio::test]
async fn the_page_reads_why_a_change_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let server = papote(tmp.path()).await;
    let (port, _seen) = mcp_server().await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;

    let mut query = draft("lab", port, true);
    query["url"] = json!(format!("http://127.0.0.1:{port}/mcp?key=1"));
    let bad = c.call("mcp.test", json!({ "draft": query })).await;
    assert!(
        error(&bad, -32602)["message"]
            .as_str()
            .unwrap()
            .contains("bearer token")
    );

    let taken = c
        .call(
            "mcp.add",
            json!({ "draft": draft("clashy", port, true), "tools": [] }),
        )
        .await;
    let message = error(&taken, -32602)["message"].as_str().unwrap();
    assert_eq!(message, "id taken by a plugin: clashy");

    // A port nothing listens on: the read fails and nothing is saved.
    let closed = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let dead = closed.local_addr().unwrap().port();
    drop(closed);
    let failed = c
        .call(
            "mcp.add",
            json!({ "draft": draft("lab", dead, true), "tools": [] }),
        )
        .await;
    assert_eq!(error(&failed, -32002)["data"]["reason"], "failed");
    let listed = c.call("mcp.list", json!({})).await;
    assert_eq!(listed["result"]["links"], json!([]));

    let unconfirmed = c
        .call(
            "mcp.add",
            json!({ "draft": draft("lab", port, false), "tools": [] }),
        )
        .await;
    let refusal = &error(&unconfirmed, -32002)["data"];
    assert_eq!(refusal["reason"], "needs-confirmation", "{unconfirmed}");
    assert_eq!(refusal["local"]["address"], "127.0.0.1");

    let unknown = json!({ "workspace": "default", "link": "nope", "on": true });
    let unknown = c.call("mcp.enable", unknown).await;
    assert_eq!(
        error(&unknown, -32001)["data"]["reason"],
        "unknown-mcp-link"
    );
    let nowhere = json!({ "workspace": "nowhere", "link": "nope", "on": true });
    let nowhere = c.call("mcp.enable", nowhere).await;
    assert_eq!(
        error(&nowhere, -32001)["data"]["reason"],
        "unknown-workspace"
    );
}

#[tokio::test]
async fn an_oauth_link_is_saved_before_it_signs_in() {
    let tmp = tempfile::tempdir().unwrap();
    let server = papote(tmp.path()).await;
    let (port, seen) = mcp_server().await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;

    let mut oauth = draft("lab", port, true);
    oauth["auth"] = json!("oauth");
    oauth.as_object_mut().unwrap().remove("secret");
    let tested = c.call("mcp.test", json!({ "draft": oauth.clone() })).await;
    assert_eq!(tested["result"]["outcome"], "needsSignIn", "{tested}");
    let added = c
        .call("mcp.add", json!({ "draft": oauth, "tools": [] }))
        .await;
    let link = &added["result"]["link"];
    assert_eq!(
        link["status"],
        json!({ "state": "needsSignIn", "reason": "this link is not signed in yet" }),
        "{added}"
    );
    assert_eq!(link["tools"], json!([]));
    assert!(
        seen.lock().unwrap().is_empty(),
        "nothing was sent without a token"
    );

    // The fake server answers without a token: there is nothing to sign in to.
    let not_needed = c.call("mcp.signIn", json!({ "link": "lab" })).await;
    let refused = error(&not_needed, -32002);
    assert_eq!(refused["data"]["reason"], "failed");
    assert!(
        refused["message"]
            .as_str()
            .unwrap()
            .starts_with("this server asks for no sign-in")
    );
    let cancelled = c.call("mcp.cancelSignIn", json!({ "link": "lab" })).await;
    assert_eq!(cancelled["result"], json!({}), "{cancelled}");

    let unknown = c.call("mcp.signIn", json!({ "link": "nope" })).await;
    assert_eq!(
        error(&unknown, -32001)["data"]["reason"],
        "unknown-mcp-link"
    );
    let unknown = c.call("mcp.cancelSignIn", json!({ "link": "nope" })).await;
    assert_eq!(
        error(&unknown, -32001)["data"]["reason"],
        "unknown-mcp-link"
    );

    let bearer = json!({ "draft": draft("bear", port, true), "tools": [] });
    c.call("mcp.add", bearer).await;
    let wrong_kind = c.call("mcp.signIn", json!({ "link": "bear" })).await;
    error(&wrong_kind, -32602);
}
