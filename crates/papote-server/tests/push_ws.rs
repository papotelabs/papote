//! Web Push end to end: a remote backend sends a new bell entry to a browser's subscription at
//! a fake push service on this machine, which reads it with the browser's keys; a sign-out and
//! a sign-out everywhere take the subscriptions with them; the local sidecar has no push; the
//! service worker and the manifest are served fresh.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common::{self, Client};
use crate::remote_harness::{Opts, Rig, Stream};
use aws_lc_rs::agreement;
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use papote_core::notification::{NewNotification, NotificationKind};
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

const LOCAL: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
const WAIT: Duration = Duration::from_secs(10);
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// A push the fake service took: its head, lower-cased, and its body.
struct Got {
    head: String,
    body: Vec<u8>,
}

/// A fake push service answering 201 to every push; what it took comes on the receiver.
async fn push_service() -> (u16, mpsc::UnboundedReceiver<Got>) {
    let listener = TcpListener::bind((LOCAL, 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut all = Vec::new();
                let mut buf = [0u8; 4096];
                let (head, body) = loop {
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    all.extend_from_slice(&buf[..n]);
                    let Some(end) = all.windows(4).position(|w| w == b"\r\n\r\n") else {
                        continue;
                    };
                    let head = String::from_utf8_lossy(&all[..end]).to_lowercase();
                    let length = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if all.len() >= end + 4 + length {
                        break (head, all[end + 4..end + 4 + length].to_vec());
                    }
                };
                let answer =
                    "HTTP/1.1 201 Created\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";
                let _ = socket.write_all(answer.as_bytes()).await;
                let _ = tx.send(Got { head, body });
            });
        }
    });
    (port, rx)
}

/// A browser's push keys.
struct Browser {
    private: agreement::PrivateKey,
    public: Vec<u8>,
    auth: [u8; 16],
}

impl Browser {
    fn new() -> Self {
        let private = agreement::PrivateKey::generate(&agreement::ECDH_P256).unwrap();
        let public = private.compute_public_key().unwrap().as_ref().to_vec();
        let auth: [u8; 16] = aws_lc_rs::rand::generate(&aws_lc_rs::rand::SystemRandom::new())
            .unwrap()
            .expose();
        Self {
            private,
            public,
            auth,
        }
    }

    fn subscribe(&self, endpoint: &str) -> Value {
        json!({
            "endpoint": endpoint,
            "p256dh": B64.encode(&self.public),
            "auth": B64.encode(self.auth),
            "prefs": { "kinds": ["needs-you", "notify"], "showText": true, "nightly": false, "timeZone": "Europe/Paris" },
        })
    }
}

type Ws = WebSocketStream<Stream>;

async fn open(rig: &Rig, session: &str) -> Ws {
    let protocols = ["papote.v1, token.", session].concat();
    let origin = rig.origin();
    let bytes = rig.upgrade_bytes(Some(&rig.host), Some(&origin), Some(&protocols), "");
    let (reply, stream) = rig.handshake(&bytes).await;
    assert_eq!(reply.status, 101, "{}", reply.head);
    let mut ws = WebSocketStream::from_raw_socket(stream, Role::Client, None).await;
    call(&mut ws, "hello", json!({ "api": 1 })).await;
    ws
}

/// Sends a request; its whole reply (other messages skipped).
async fn call(ws: &mut Ws, method: &str, params: Value) -> Value {
    let id = rand_id();
    let req = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    ws.send(Message::Text(req.to_string().into()))
        .await
        .unwrap();
    loop {
        let next = tokio::time::timeout(WAIT, ws.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        if let Message::Text(text) = next {
            let msg: Value = serde_json::from_str(text.as_str()).unwrap();
            if msg["id"] == id {
                return msg;
            }
        }
    }
}

fn rand_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(100);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

async fn push_rig() -> Rig {
    Rig::start(Opts {
        push_service: Some(LOCAL),
        ..Opts::default()
    })
    .await
}

async fn subscribe(ws: &mut Ws, browser: &Browser, endpoint: &str) -> String {
    let reply = call(ws, "push.subscribe", browser.subscribe(endpoint)).await;
    reply["result"]["id"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .to_owned()
}

/// Waits until the subscription `id` is no longer known to the server.
async fn until_unknown(ws: &mut Ws, id: &str) {
    let prefs = json!({ "kinds": [], "showText": false, "nightly": false, "timeZone": "UTC" });
    tokio::time::timeout(WAIT, async {
        loop {
            let reply = call(ws, "push.updatePrefs", json!({ "id": id, "prefs": prefs })).await;
            if reply["result"]["known"] == false {
                return;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the subscription was removed");
}

async fn delete(rig: &Rig, target: &str, session: &str) -> u16 {
    let extra = format!(
        "Origin: {}\r\nAuthorization: Bearer {session}\r\n",
        rig.origin()
    );
    rig.request("DELETE", target, &extra).await.status
}

#[tokio::test]
async fn a_bell_entry_reaches_the_browser_encrypted_and_its_sign_out_takes_the_subscription() {
    let (port, mut got) = push_service().await;
    let rig = push_rig().await;
    let (phone_session, laptop_session) = (rig.session().await, rig.session().await);
    let mut phone = open(&rig, &phone_session).await;
    let mut laptop = open(&rig, &laptop_session).await;
    let status = call(&mut phone, "push.status", Value::Null).await;
    assert_eq!(status["result"]["available"], true, "{status}");
    let public = status["result"]["publicKey"].as_str().unwrap().to_owned();
    let browser = Browser::new();
    let endpoint = format!("http://127.0.0.1:{port}/push/phone");
    let id = subscribe(&mut phone, &browser, &endpoint).await;
    assert!(id.starts_with("ps_"));

    let mut new = NewNotification::new(NotificationKind::NeedsYou, "Approve the deploy");
    new.body = Some("Deploy to production".into());
    let entry = rig.app().notifications.raise(new).await.unwrap();
    let push = tokio::time::timeout(WAIT, got.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(push.head.starts_with("post /push/phone http/1.1"));
    for header in [
        "urgency: high",
        "content-encoding: aes128gcm",
        "content-type: application/octet-stream",
    ] {
        assert!(push.head.contains(header), "{header}");
    }
    assert!(push.head.contains("\r\nttl: "));
    let k = format!(", k={}", public.to_lowercase());
    assert!(
        push.head
            .lines()
            .any(|l| l.starts_with("authorization: vapid t=") && l.ends_with(&k))
    );
    let plain =
        papote_server::push::crypto::decrypt(&push.body, &browser.private, &browser.auth).unwrap();
    let payload: Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(payload["v"], 1);
    assert_eq!(payload["id"], json!(entry.id));
    assert_eq!(payload["kind"], "needs-you");
    assert_eq!(payload["title"], "Approve the deploy");
    assert_eq!(payload["body"], "Deploy to production");

    // The laptop subscribes too; the phone signs out: its subscription goes, the laptop's stays.
    let laptop_endpoint = format!("http://127.0.0.1:{port}/push/laptop");
    let laptop_id = subscribe(&mut laptop, &Browser::new(), &laptop_endpoint).await;
    assert_eq!(delete(&rig, "/papote/session", &phone_session).await, 204);
    until_unknown(&mut laptop, &id).await;
    let prefs =
        json!({ "kinds": ["notify"], "showText": true, "nightly": false, "timeZone": "UTC" });
    let kept = call(
        &mut laptop,
        "push.updatePrefs",
        json!({ "id": laptop_id, "prefs": prefs }),
    )
    .await;
    assert_eq!(kept["result"]["known"], true, "{kept}");
}

#[tokio::test]
async fn a_sign_out_everywhere_takes_every_subscription() {
    let (port, _got) = push_service().await;
    let rig = push_rig().await;
    let (a, b) = (rig.session().await, rig.session().await);
    let (mut wa, mut wb) = (open(&rig, &a).await, open(&rig, &b).await);
    let one = subscribe(
        &mut wa,
        &Browser::new(),
        &format!("http://127.0.0.1:{port}/push/a"),
    )
    .await;
    let two = subscribe(
        &mut wb,
        &Browser::new(),
        &format!("http://127.0.0.1:{port}/push/b"),
    )
    .await;
    assert_eq!(delete(&rig, "/papote/sessions", &a).await, 204);
    let mut after = open(&rig, &rig.session().await).await;
    until_unknown(&mut after, &one).await;
    until_unknown(&mut after, &two).await;
}

#[tokio::test]
async fn an_endpoint_elsewhere_is_refused_naming_its_host_only() {
    let rig = push_rig().await;
    let mut ws = open(&rig, &rig.session().await).await;
    let refused = call(
        &mut ws,
        "push.subscribe",
        Browser::new().subscribe("https://push.example.net/private-part"),
    )
    .await;
    assert_eq!(
        refused["error"]["data"],
        json!({ "reason": "unknown-push-service", "host": "push.example.net" })
    );
    assert!(!refused.to_string().contains("private-part"));
    // A loopback address other than the fake service's is refused too.
    let other = call(
        &mut ws,
        "push.subscribe",
        Browser::new().subscribe("http://127.0.0.2:9/x"),
    )
    .await;
    assert_eq!(other["error"]["data"]["reason"], "bad-endpoint");
}

#[tokio::test]
async fn the_local_sidecar_has_no_push() {
    let (port, _provider) = common::start().await;
    let mut client = Client::connect(port).await;
    client.hello().await;
    let status = client.call("push.status", Value::Null).await;
    assert_eq!(
        status["result"],
        json!({ "available": false, "reason": "not-remote" })
    );
    let refused = client
        .call(
            "push.subscribe",
            Browser::new().subscribe("https://fcm.googleapis.com/fcm/send/x"),
        )
        .await;
    assert_eq!(refused["error"]["data"], json!({ "reason": "not-remote" }));
}

#[tokio::test]
async fn the_worker_the_manifest_and_the_icons_are_served_with_their_types() {
    let rig = Rig::start(Opts::default()).await;
    let dir = rig.shell_path().to_owned();
    std::fs::write(
        dir.join("push-worker.js"),
        "self.addEventListener('push', () => {});",
    )
    .unwrap();
    std::fs::write(dir.join("manifest.webmanifest"), r#"{"name":"Papote"}"#).unwrap();
    std::fs::write(dir.join("icon-192.png"), [0x89, b'P', b'N', b'G']).unwrap();
    let worker = rig.get("/push-worker.js").await;
    assert_eq!(worker.status, 200, "{}", worker.head);
    assert!(
        worker
            .header("content-type")
            .unwrap()
            .starts_with("text/javascript")
    );
    assert_eq!(worker.header("cache-control").as_deref(), Some("no-cache"));
    let manifest = rig.get("/manifest.webmanifest").await;
    assert_eq!(manifest.status, 200, "{}", manifest.head);
    assert!(
        manifest
            .header("content-type")
            .unwrap()
            .starts_with("application/manifest+json")
    );
    assert_eq!(
        manifest.header("cache-control").as_deref(),
        Some("no-cache")
    );
    let icon = rig.get("/icon-192.png").await;
    assert_eq!(icon.header("content-type").as_deref(), Some("image/png"));
    // The page's policy lets its own worker and manifest load.
    let page = rig.get("/").await;
    let csp = page.header("content-security-policy").unwrap();
    assert!(csp.contains("worker-src 'self'"), "{csp}");
    assert!(
        csp.contains("default-src 'self'") && !csp.contains("manifest-src"),
        "{csp}"
    );
}
