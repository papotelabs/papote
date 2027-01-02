//! Phone pairing: `phone.pairing`, `phone.enable` and `phone.disable` on a local sidecar (the LAN
//! listener, made on 127.0.0.1 here) and on a remote backend, behind the `remoteBackend` flag,
//! for a plugin added to the workspace whose recorded grant holds `pairing`.

use crate::common::{self, Client, TOKEN};
use crate::remote_cert::{Pinned, provider};
use futures_util::{SinkExt, StreamExt};
use papote_plugin_host::Catalog;
use papote_server::auth::Token;
use papote_server::network::{Network, PublicOrigin};
use papote_server::phone::PhoneSetup;
use papote_store_sqlite::SqliteStore;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

const LOOPBACK: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 1);

/// A sidecar with phone pairing set up, and the folders it uses.
struct Rig {
    server: common::Server,
    data: tempfile::TempDir,
    _shell: tempfile::TempDir,
    _plugins: tempfile::TempDir,
}

/// Two plugins, both added to `default`: `pairer`, whose grant holds `pairing`, and `plain`,
/// whose grant holds nothing.
fn plugins() -> (tempfile::TempDir, Catalog) {
    let dir = tempfile::tempdir().unwrap();
    for (id, host) in [("pairer", json!(["pairing"])), ("plain", json!([]))] {
        let plugin = dir.path().join(id);
        std::fs::create_dir_all(&plugin).unwrap();
        let manifest = json!({ "id": id, "name": id, "version": "1.0.0", "api": 1,
            "permissions": { "host": host } });
        std::fs::write(plugin.join("plugin.json"), manifest.to_string()).unwrap();
    }
    let (catalog, warnings) = Catalog::load(&[dir.path().to_owned()]);
    assert!(warnings.is_empty(), "{warnings:?}");
    (dir, catalog)
}

/// The params of a call made by `plugin` of `default`.
fn asked_by(plugin: &str) -> Value {
    json!({ "workspace": "default", "plugin": plugin })
}

/// The params of a call made by the plugin that holds `pairing`.
fn ask() -> Value {
    asked_by("pairer")
}

async fn rig(flag_on: bool, remote: Option<&str>) -> Rig {
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.experimental = if flag_on {
        common::experimental_on()
    } else {
        common::experimental_off()
    };
    let (plugin_dir, catalog) = plugins();
    let server = common::start_stores_added(stores, catalog, None).await;
    let shell = tempfile::tempdir().unwrap();
    std::fs::write(shell.path().join("index.html"), "<html>phone shell</html>").unwrap();
    let data = tempfile::tempdir().unwrap();
    let network = match remote {
        Some(origin) => Network {
            listen: "127.0.0.1:0".parse().unwrap(),
            tls: None,
            behind_tls_proxy: true,
            public_origin: Some(PublicOrigin::parse(origin).unwrap()),
            trusted_proxies: vec!["127.0.0.1".parse().unwrap()],
            shell_dir: None,
        },
        None => Network::local(server.port),
    };
    let token = Token::parse(TOKEN).unwrap();
    let front = papote_server::build_front(&network, token, Vec::new(), server.port).unwrap();
    let setup = PhoneSetup::for_front(&front, data.path().to_owned(), None)
        .with_bind(IpAddr::V4(LOOPBACK))
        .with_addresses(Arc::new(|| vec![LOOPBACK]))
        .with_shell_dir(shell.path().to_owned());
    server.app.phone.configure(setup);
    Rig {
        server,
        data,
        _shell: shell,
        _plugins: plugin_dir,
    }
}

async fn desktop(rig: &Rig) -> Client {
    let mut client = Client::connect(rig.server.port).await;
    client.hello().await;
    client
}

fn pairing(reply: &Value) -> &Value {
    assert!(reply["error"].is_null(), "{reply}");
    &reply["result"]
}

/// The access key of a LAN address: the 64 hex after `#key=`.
fn key_of(url: &str) -> &str {
    let (_, key) = url.split_once("/#key=").unwrap();
    assert_eq!(key.len(), 64);
    key
}

async fn tls_to(port: u16, der: Vec<u8>) -> tokio_rustls::client::TlsStream<TcpStream> {
    let tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Pinned(der)))
        .with_no_client_auth();
    let name = ServerName::try_from("127.0.0.1").unwrap();
    tokio_rustls::TlsConnector::from(Arc::new(config))
        .connect(name, tcp)
        .await
        .unwrap()
}

fn cert_der(rig: &Rig) -> Vec<u8> {
    let pem = rig.data.path().join("phone-cert.pem");
    CertificateDer::from_pem_file(pem)
        .unwrap()
        .as_ref()
        .to_vec()
}

/// Sends `request` over TLS; the status and the body.
async fn https(rig: &Rig, port: u16, request: &str) -> (u16, String) {
    let mut stream = tls_to(port, cert_der(rig)).await;
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut all = Vec::new();
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        stream.read_to_end(&mut all),
    )
    .await;
    let text = String::from_utf8_lossy(&all).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let status = head.split_whitespace().nth(1).and_then(|s| s.parse().ok());
    (status.unwrap_or(0), body.to_owned())
}

async fn sign_in(rig: &Rig, port: u16, key: &str) -> (u16, String) {
    let body = json!({ "key": key }).to_string();
    let request = format!(
        "POST /papote/session HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\
         Origin: https://127.0.0.1:{port}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{body}",
        body.len()
    );
    https(rig, port, &request).await
}

#[tokio::test]
async fn with_the_flag_off_every_method_says_it_is_not_available() {
    let rig = rig(false, None).await;
    let mut client = desktop(&rig).await;
    for method in ["phone.pairing", "phone.enable", "phone.disable"] {
        let reply = client.call(method, ask()).await;
        let result = pairing(&reply);
        assert_eq!(result["available"], false, "{method}");
        assert_eq!(result["enabled"], false, "{method}");
        assert_eq!(result["mode"], "lan", "{method}");
        assert!(result["reason"].as_str().unwrap().contains("experimental"));
        assert!(result["url"].is_null());
    }
    assert!(!rig.data.path().join("phone-access-key").exists());
}

#[tokio::test]
async fn enabling_starts_the_lan_listener_and_disabling_stops_it() {
    let rig = rig(true, None).await;
    let mut client = desktop(&rig).await;
    let idle = client.call("phone.pairing", ask()).await;
    assert_eq!(pairing(&idle)["available"], true);
    assert_eq!(pairing(&idle)["enabled"], false);
    assert!(pairing(&idle)["url"].is_null());

    let on = client.call("phone.enable", ask()).await;
    let on = pairing(&on).clone();
    assert_eq!(on["enabled"], true);
    assert_eq!(on["mode"], "lan");
    assert_eq!(on["addresses"], json!(["127.0.0.1"]));
    assert_eq!(on["fingerprint"].as_str().unwrap().split(':').count(), 32);
    let url = on["url"].as_str().unwrap();
    let port: u16 = url
        .strip_prefix("https://127.0.0.1:")
        .and_then(|rest| rest.split_once('/'))
        .and_then(|(port, _)| port.parse().ok())
        .expect("https://<ip>:<port>/#key=<key>");
    assert_eq!(key_of(url).len(), 64);
    let told = client.notification("phone.changed").await;
    assert_eq!(told["params"], json!({ "enabled": true }));
    assert!(
        !told.to_string().contains(key_of(url)),
        "no key in the note"
    );
    // The same answer again: one listener, the same address.
    let again = client.call("phone.enable", ask()).await;
    assert_eq!(pairing(&again)["url"], on["url"]);
    // The key and the port are kept for the next time.
    assert_eq!(
        std::fs::read_to_string(rig.data.path().join("phone-access-key")).unwrap(),
        key_of(url)
    );
    let saved = std::fs::read_to_string(rig.data.path().join("phone.json")).unwrap();
    assert!(saved.contains(&port.to_string()));

    let off = client.call("phone.disable", ask()).await;
    assert_eq!(pairing(&off)["enabled"], false);
    assert!(pairing(&off)["url"].is_null());
    assert_eq!(
        client.notification("phone.changed").await["params"],
        json!({ "enabled": false })
    );
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
}

#[tokio::test]
async fn the_lan_listener_refuses_plain_http() {
    let rig = rig(true, None).await;
    let mut client = desktop(&rig).await;
    let on = client.call("phone.enable", ask()).await;
    let port = url_port(pairing(&on));
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n");
    tcp.write_all(request.as_bytes()).await.unwrap();
    let mut all = Vec::new();
    let _ =
        tokio::time::timeout(std::time::Duration::from_secs(5), tcp.read_to_end(&mut all)).await;
    assert!(
        !all.starts_with(b"HTTP/"),
        "clear text must get no HTTP answer"
    );
}

fn url_port(pairing: &Value) -> u16 {
    let url = pairing["url"].as_str().unwrap();
    let rest = url.strip_prefix("https://127.0.0.1:").unwrap();
    rest.split_once('/').unwrap().0.parse().unwrap()
}

#[tokio::test]
async fn a_phone_signs_in_with_the_key_and_its_session_ends_at_disable() {
    let rig = rig(true, None).await;
    let mut client = desktop(&rig).await;
    let on = client.call("phone.enable", ask()).await;
    let on = pairing(&on).clone();
    let port = url_port(&on);
    let key = key_of(on["url"].as_str().unwrap()).to_owned();

    // The shell is served; a wrong key is refused; the launch token is not the phone's key.
    let (status, body) = https(
        &rig,
        port,
        &format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"),
    )
    .await;
    assert_eq!((status, body.contains("phone shell")), (200, true));
    assert_eq!(sign_in(&rig, port, &"a".repeat(64)).await.0, 401);
    assert_eq!(sign_in(&rig, port, TOKEN).await.0, 401);
    let (status, body) = sign_in(&rig, port, &key).await;
    assert_eq!(status, 200, "{body}");
    let session = serde_json::from_str::<Value>(&body).unwrap()["session"]
        .as_str()
        .unwrap()
        .to_owned();

    // A socket with the session opens; the phone's own window may read the pairing.
    let mut stream = tls_to(port, cert_der(&rig)).await;
    let upgrade = format!(
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\
         Origin: https://127.0.0.1:{port}\r\nSec-WebSocket-Protocol: papote.v1, token.{session}\r\n\r\n",
        crate::remote_harness::ws_key()
    );
    stream.write_all(upgrade.as_bytes()).await.unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0u8; 1];
        assert_eq!(stream.read(&mut byte).await.unwrap(), 1);
        head.push(byte[0]);
    }
    assert!(
        head.starts_with(b"HTTP/1.1 101"),
        "{}",
        String::from_utf8_lossy(&head)
    );
    let mut ws = WebSocketStream::from_raw_socket(stream, Role::Client, None).await;
    let call = |id: u64, method: &str| json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": { "api": 1 } });
    ws.send(Message::Text(call(1, "hello").to_string().into()))
        .await
        .unwrap();
    ws.next().await.unwrap().unwrap();
    let mut request = call(2, "phone.pairing");
    request["params"] = ask();
    ws.send(Message::Text(request.to_string().into()))
        .await
        .unwrap();
    let Message::Text(reply) = ws.next().await.unwrap().unwrap() else {
        panic!("not text");
    };
    let reply: Value = serde_json::from_str(reply.as_str()).unwrap();
    assert_eq!(pairing(&reply)["url"], on["url"], "{reply}");

    // Disabled, its session ends and its socket closes.
    client.call("phone.disable", ask()).await;
    let end = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            match ws.next().await {
                None | Some(Err(_) | Ok(Message::Close(_))) => break,
                Some(Ok(_)) => {}
            }
        }
    })
    .await;
    assert!(end.is_ok(), "the phone's socket closed");
}

#[tokio::test]
async fn a_remote_backend_pairs_with_its_own_origin_and_key_and_starts_nothing() {
    let rig = rig(true, Some("https://papote.example.org")).await;
    let mut client = desktop(&rig).await;
    for method in ["phone.pairing", "phone.enable", "phone.disable"] {
        let reply = client.call(method, ask()).await;
        let result = pairing(&reply);
        assert_eq!(result["mode"], "remote", "{method}");
        assert_eq!(result["available"], true);
        assert_eq!(result["enabled"], true);
        let url = result["url"].as_str().unwrap();
        assert_eq!(url, format!("https://papote.example.org/#key={TOKEN}"));
        assert!(result["fingerprint"].is_null() && result["addresses"].is_null());
    }
    assert!(!rig.data.path().join("phone.json").exists());
}

#[tokio::test]
async fn without_a_setup_the_methods_say_so() {
    let mut stores =
        papote_server::Stores::sqlite(Arc::new(SqliteStore::open_in_memory().unwrap()));
    stores.experimental = common::experimental_on();
    let (_plugin_dir, catalog) = plugins();
    let server = common::start_stores_added(stores, catalog, None).await;
    let mut client = Client::connect(server.port).await;
    client.hello().await;
    let reply = client.call("phone.pairing", ask()).await;
    assert_eq!(reply["result"]["available"], false);
    assert!(
        reply["result"]["reason"]
            .as_str()
            .unwrap()
            .contains("phone access is not set up")
    );
    let mut extra = ask();
    extra["extra"] = json!(1);
    let bad = client.call("phone.pairing", extra).await;
    assert_eq!(bad["error"]["code"], -32602);
    let missing = client.call("phone.pairing", json!({})).await;
    assert_eq!(missing["error"]["code"], -32602);
}

#[tokio::test]
async fn a_plugin_without_the_pairing_grant_is_refused_and_nothing_starts() {
    let rig = rig(true, None).await;
    let mut client = desktop(&rig).await;
    let unknown_workspace = json!({ "workspace": "elsewhere", "plugin": "pairer" });
    let callers = [
        asked_by("plain"),
        asked_by("nobody"),
        json!({ "workspace": "default", "plugin": "" }),
        unknown_workspace,
    ];
    for method in ["phone.pairing", "phone.enable", "phone.disable"] {
        for params in &callers {
            let refused = client.call(method, params.clone()).await;
            assert!(refused["result"].is_null(), "{method} {refused}");
            assert!(refused["error"]["code"].is_i64(), "{method} {refused}");
        }
        let plain = client.call(method, asked_by("plain")).await;
        assert_eq!(plain["error"]["code"], -32002, "{method} {plain}");
        assert!(
            plain["error"]["message"]
                .as_str()
                .unwrap()
                .contains("pairing")
        );
    }
    assert!(!rig.data.path().join("phone-access-key").exists());
    // The plugin that holds it is still served.
    let held = client.call("phone.pairing", ask()).await;
    assert_eq!(pairing(&held)["enabled"], false);
}
