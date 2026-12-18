//! A native plugin is started with the proxy variables pointing at the core proxy, with a
//! credential issued at its start, scoped to its `permissions.network`, and withdrawn when it
//! stops, restarts or is removed (wiki: Plugin sandbox › The proxy and its credential; advisory,
//! as for a wasm plugin's programs).

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use base64::Engine as _;
use papote_core::fakes::RecordingSink;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::PluginHost;
use papote_core::plugin::added::PluginGrant;
use papote_core::time::Timestamp;
use papote_plugin_host::{Catalog, Host, Sandbox, Timeouts};
use papote_proxy::Proxy;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A native plugin that answers the handler `proxy` with its proxy variables, and `quit` by
/// exiting.
const MAIN: &str = r#"
import { createInterface } from "node:readline";
const write = (m) => process.stdout.write(JSON.stringify(m) + "\n");
createInterface({ input: process.stdin }).on("line", (line) => {
  const { id, method } = JSON.parse(line);
  const answer = (result) => write({ jsonrpc: "2.0", id, result });
  if (method === "initialize") return answer({ protocolVersion: "2025-06-18",
    capabilities: { tools: {} }, serverInfo: { name: "netty", version: "0.0.1" } });
  if (method === "tools/list") return answer({ tools: [] });
  const env = (k) => process.env[k] ?? null;
  if (method === "proxy") return answer({ https: env("HTTPS_PROXY"), http: env("HTTP_PROXY"),
    all: env("ALL_PROXY"), no: env("NO_PROXY") });
  if (method === "quit") process.exit(0);
  if (id !== undefined) write({ jsonrpc: "2.0", id, error: { code: -32601, message: "no" } });
});
"#;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

/// A loopback server that answers `ok` to anything.
async fn server() -> u16 {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let _ = s.write_all(b"ok").await;
        }
    });
    port
}

/// The status line's code of a `CONNECT` to `target` through the proxy at `address`, with
/// `credential`.
async fn connect(address: &str, credential: &str, target: &str) -> String {
    let auth = base64::engine::general_purpose::STANDARD.encode(format!("papote:{credential}"));
    let mut s = TcpStream::connect(address).await.unwrap();
    let head = format!("CONNECT {target} HTTP/1.1\r\nProxy-Authorization: Basic {auth}\r\n\r\n");
    s.write_all(head.as_bytes()).await.unwrap();
    let mut status = [0u8; 12];
    s.read_exact(&mut status).await.unwrap();
    String::from_utf8_lossy(&status[9..12]).into_owned()
}

/// The credential and the address in the plugin's `HTTPS_PROXY`, after checking the others.
async fn variables(host: &Host) -> (String, String) {
    let seen: Value = host
        .call_handler(&ws(), "netty", "proxy", json!({}))
        .await
        .unwrap();
    let https = seen["https"].as_str().unwrap_or_else(|| panic!("{seen}"));
    assert_eq!(seen["http"], seen["https"], "{seen}");
    assert_eq!(
        seen["no"],
        Value::Null,
        "no host goes around the proxy: {seen}"
    );
    let rest = https.strip_prefix("http://papote:").unwrap();
    let (credential, address) = rest.split_once('@').unwrap();
    assert_eq!(
        seen["all"],
        format!("socks5h://papote:{credential}@{address}")
    );
    (credential.to_owned(), address.to_owned())
}

fn write_plugin(dir: &Path, port: u16) {
    let folder = dir.join("plugins/netty");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("main.mjs"), MAIN).unwrap();
    let m = json!({ "id": "netty", "name": "Netty", "version": "1.0.0", "api": 1,
        "power": true, "backend": { "kind": "native", "run": ["node", "main.mjs"] },
        "permissions": { "programs": { "always": ["node"] },
            "network": [format!("http://localhost:{port}")] } });
    std::fs::write(folder.join("plugin.json"), m.to_string()).unwrap();
}

#[tokio::test]
async fn a_native_plugin_gets_the_proxy_with_a_credential_of_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let port = server().await;
    write_plugin(dir.path(), port);
    let proxy = Proxy::start(Arc::new(|_| {})).await.unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let sandbox = Sandbox {
        runner: dir.path().join("no-runner"),
        app_data: dir.path().join("app"),
        home: None,
        proxy: Some(proxy.handle()),
        secrets: Default::default(),
        claude: Default::default(),
        providers: Default::default(),
        browser: Default::default(),
        terminal: Default::default(),
        run: Default::default(),
    };
    let host = Host::with_sandbox(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        Timeouts::default(),
        Some(sandbox),
    );
    let grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    host.set_added(&ws(), vec![grant]);

    // Its variables name the core proxy, whose credential reaches the granted host only.
    let (first, address) = variables(&host).await;
    assert_eq!(address, proxy.handle().address().to_string());
    let granted = format!("localhost:{port}");
    assert_eq!(connect(&address, &first, &granted).await, "200");
    assert_ne!(connect(&address, &first, "localhost:1").await, "200");

    // A restart issues a new credential; the old one stops working.
    host.restart(&ws(), "netty").await.unwrap();
    let (second, _) = variables(&host).await;
    assert_ne!(first, second);
    assert_eq!(connect(&address, &first, &granted).await, "407");
    assert_eq!(connect(&address, &second, &granted).await, "200");

    // When the process stops, its credential goes with it.
    let _ = host.call_handler(&ws(), "netty", "quit", json!({})).await;
    let mut withdrawn = false;
    for _ in 0..200 {
        if connect(&address, &second, &granted).await == "407" {
            withdrawn = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(withdrawn, "the credential outlived the process");

    // Started again, then removed: withdrawn again.
    host.restart(&ws(), "netty").await.unwrap();
    let (third, _) = variables(&host).await;
    assert_eq!(connect(&address, &third, &granted).await, "200");
    host.set_added(&ws(), vec![]);
    assert_eq!(connect(&address, &third, &granted).await, "407");
}
