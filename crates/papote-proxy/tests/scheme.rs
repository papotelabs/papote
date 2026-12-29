//! The entry a run's refused host is written as: a plain `GET http://host:port/` is
//! `http://host:port`, a `CONNECT host:port` (whose content the proxy cannot see) is
//! `https://host:port`, and the run's judge is asked with the same entry.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use base64::Engine as _;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::names::GrantOwner;
use papote_proxy::{HostJudge, Proxy, RefusedHosts};
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A judge that lets through exactly the entries it was given.
#[derive(Debug)]
struct Only(Vec<String>);

impl HostJudge for Only {
    fn allows(&self, entry: &str) -> bool {
        self.0.iter().any(|e| e == entry)
    }
}

/// A loopback server that says `hello` to each connection and closes.
async fn hello_server() -> SocketAddr {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf).await;
                let _ = s
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello")
                    .await;
            });
        }
    });
    address
}

struct Run {
    proxy: Proxy,
    credential: String,
    refused: RefusedHosts,
}

async fn run(allowed: Vec<String>) -> Run {
    let report: papote_proxy::Report = Arc::new(|_| {});
    let proxy = Proxy::start(report).await.unwrap();
    let workspace = WorkspaceSlug::parse("main").unwrap();
    let (credential, refused) = proxy
        .handle()
        .credentials()
        .issue_for_run(&workspace, GrantOwner::core(), Arc::new(Only(allowed)))
        .unwrap();
    Run {
        proxy,
        credential,
        refused,
    }
}

/// Sends `head` (with the credential) to the proxy and reads the whole answer.
async fn ask(run: &Run, head: &str) -> String {
    let user_pass = ["papote:", &run.credential.to_string()].concat();
    let encoded = base64::engine::general_purpose::STANDARD.encode(user_pass);
    let mut s = TcpStream::connect(run.proxy.handle().address())
        .await
        .unwrap();
    let header = ["Proxy-Authorization: Basic ", &encoded, "\r\n"].concat();
    let request = head.replace("<auth>", &header);
    s.write_all(request.as_bytes()).await.unwrap();
    let mut got = Vec::new();
    // Every answer here ends the connection, so the end of the stream is the real condition.
    s.read_to_end(&mut got).await.unwrap();
    String::from_utf8_lossy(&got).into_owned()
}

#[tokio::test]
async fn a_refused_plain_request_is_written_http_and_a_refused_connect_https() {
    let server = hello_server().await;
    let port = server.port();
    let run = run(Vec::new()).await;
    let plain = format!("GET http://127.0.0.1:{port}/ HTTP/1.1\r\nHost: 127.0.0.1\r\n<auth>\r\n");
    assert!(ask(&run, &plain).await.contains("403"));
    let tunnel = format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n<auth>\r\n");
    assert!(ask(&run, &tunnel).await.contains("403"));
    let v6 = format!("GET http://[::1]:{port}/ HTTP/1.1\r\nHost: [::1]\r\n<auth>\r\n");
    assert!(ask(&run, &v6).await.contains("403"));
    assert_eq!(
        run.refused.take(),
        [
            format!("http://127.0.0.1:{port}"),
            format!("https://127.0.0.1:{port}"),
            format!("http://[::1]:{port}"),
        ]
    );
}

#[tokio::test]
async fn a_plain_request_passes_on_the_http_entry_and_a_connect_does_not() {
    let server = hello_server().await;
    let port = server.port();
    let run = run(vec![format!("http://127.0.0.1:{port}")]).await;
    let plain = format!("GET http://127.0.0.1:{port}/ HTTP/1.1\r\nHost: 127.0.0.1\r\n<auth>\r\n");
    let got = ask(&run, &plain).await;
    assert!(got.starts_with("HTTP/1.1 200 OK"), "{got}");
    assert!(got.ends_with("hello"), "{got}");
    let tunnel = format!("CONNECT 127.0.0.1:{port} HTTP/1.1\r\n<auth>\r\n");
    assert!(ask(&run, &tunnel).await.contains("403"));
    assert_eq!(run.refused.take(), [format!("https://127.0.0.1:{port}")]);
}
