//! An open connection through the proxy ends once what let it through is gone: its host taken
//! out of the plugin's grant (a revoke, a block, an **Allow once** ending with its turn), or the
//! credential itself withdrawn. Checked only at the start, a tunnel would outlive the grant.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use base64::Engine as _;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::Activity;
use papote_core::plugin::names::PluginId;
use papote_core::plugin::sandbox::{NetworkEntry, NetworkScheme};
use papote_proxy::{Proxy, Report};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A server on loopback that echoes what it reads, and keeps the connection open.
async fn echo_server() -> SocketAddr {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                while let Ok(n) = s.read(&mut buf).await {
                    if n == 0 || s.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    address
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("main").unwrap()
}

fn plugin() -> PluginId {
    PluginId::parse("git").unwrap()
}

fn entry(scheme: NetworkScheme, port: u16) -> NetworkEntry {
    NetworkEntry {
        scheme,
        host: "localhost".into(),
        port,
        except: Vec::new(),
    }
}

struct Lab {
    proxy: Proxy,
    seen: Arc<Mutex<Vec<Activity>>>,
    credential: String,
    echo: SocketAddr,
}

/// A proxy whose plugin may reach the echo server over HTTP and SOCKS5.
async fn lab() -> Lab {
    let echo = echo_server().await;
    let seen: Arc<Mutex<Vec<Activity>>> = Arc::default();
    let sink = seen.clone();
    let report: Report = Arc::new(move |a| sink.lock().unwrap().push(a));
    let proxy = Proxy::start(report).await.unwrap();
    let network = vec![
        entry(NetworkScheme::Http, echo.port()),
        entry(NetworkScheme::Tcp, echo.port()),
    ];
    let access = proxy.handle().access(&ws(), &plugin(), network).unwrap();
    Lab {
        proxy,
        seen,
        credential: access.credential,
        echo,
    }
}

/// A `CONNECT` tunnel to the echo server, checked to carry bytes.
async fn open_tunnel(lab: &Lab) -> TcpStream {
    let token =
        base64::engine::general_purpose::STANDARD.encode(format!("papote:{}", lab.credential));
    let head = format!(
        "CONNECT localhost:{} HTTP/1.1\r\nProxy-Authorization: Basic {token}\r\n\r\n",
        lab.echo.port()
    );
    let mut s = TcpStream::connect(lab.proxy.handle().address())
        .await
        .unwrap();
    s.write_all(head.as_bytes()).await.unwrap();
    let mut got = Vec::new();
    let mut byte = [0u8; 1];
    while !got.ends_with(b"\r\n\r\n") {
        assert_eq!(s.read(&mut byte).await.unwrap(), 1, "the proxy answers");
        got.push(byte[0]);
    }
    assert!(String::from_utf8_lossy(&got).contains(" 200 "), "{got:?}");
    s.write_all(b"ping").await.unwrap();
    let mut echoed = [0u8; 4];
    s.read_exact(&mut echoed).await.unwrap();
    assert_eq!(&echoed, b"ping");
    s
}

/// Whether the proxy closes `s` within a few seconds (a read answers end of stream or an error).
async fn closed(s: &mut TcpStream) -> bool {
    let mut buf = [0u8; 16];
    matches!(
        tokio::time::timeout(Duration::from_secs(5), s.read(&mut buf)).await,
        Ok(Ok(0) | Err(_))
    )
}

/// The reason the one connection reported gave for ending, once it is reported.
async fn reason(lab: &Lab) -> String {
    for _ in 0..200 {
        if let Some(seen) = lab.seen.lock().unwrap().first() {
            return seen.reason.clone().unwrap_or_default();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the connection was never reported");
}

#[tokio::test]
async fn an_open_tunnel_ends_when_its_host_leaves_the_grant() {
    let lab = lab().await;
    let mut s = open_tunnel(&lab).await;
    let credentials = lab.proxy.handle().credentials().clone();
    // Another host's change keeps it open: the copy goes on.
    let kept = vec![
        entry(NetworkScheme::Http, lab.echo.port()),
        entry(NetworkScheme::Tcp, 1),
    ];
    assert!(credentials.set_network(&ws(), &plugin(), kept));
    s.write_all(b"pong").await.unwrap();
    let mut echoed = [0u8; 4];
    s.read_exact(&mut echoed).await.unwrap();
    assert_eq!(&echoed, b"pong");
    // Its own host taken out: it ends at once.
    let without = vec![entry(NetworkScheme::Tcp, lab.echo.port())];
    assert!(credentials.set_network(&ws(), &plugin(), without));
    assert!(closed(&mut s).await, "the tunnel outlived its host's grant");
    assert!(
        reason(&lab)
            .await
            .contains("no longer in the network grant")
    );
}

#[tokio::test]
async fn an_open_tunnel_ends_when_its_credential_is_revoked() {
    let lab = lab().await;
    let mut s = open_tunnel(&lab).await;
    lab.proxy.handle().credentials().revoke(&ws(), &plugin());
    assert!(closed(&mut s).await, "the tunnel outlived its credential");
    assert!(reason(&lab).await.contains("withdrawn"));
}

#[tokio::test]
async fn an_open_tunnel_ends_when_its_credential_is_replaced_by_a_new_start() {
    let lab = lab().await;
    let mut s = open_tunnel(&lab).await;
    let network = vec![entry(NetworkScheme::Http, lab.echo.port())];
    lab.proxy
        .handle()
        .access(&ws(), &plugin(), network)
        .unwrap();
    assert!(closed(&mut s).await, "the tunnel outlived its credential");
}
