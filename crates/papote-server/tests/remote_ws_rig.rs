//! The rig of `remote_ws`: a server as a remote backend on 127.0.0.1 (TLS with a certificate made
//! by the test, or plain HTTP behind a proxy), and a client that speaks to it in raw HTTP and as
//! a WebSocket.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common::{self, ORIGIN, TOKEN};
use crate::remote_cert::{self, TestCert};
use crate::remote_harness::ws_key;
use futures_util::{SinkExt, StreamExt};
use papote_plugin_host::Catalog;
use papote_server::auth::Token;
use papote_server::network::{Network, PublicOrigin};
use papote_store_sqlite::SqliteStore;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

pub trait Duplex: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Duplex for T {}
pub type Stream = Box<dyn Duplex>;

/// Accepts exactly the certificate the test made, and checks its signatures for real.
#[derive(Debug)]
struct Pinned(Vec<u8>);

impl ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if end_entity.as_ref() == self.0 {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("not the test's certificate".into()))
        }
    }

    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let algs = &provider().signature_verification_algorithms;
        rustls::crypto::verify_tls12_signature(m, c, d, algs)
    }

    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let algs = &provider().signature_verification_algorithms;
        rustls::crypto::verify_tls13_signature(m, c, d, algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::aws_lc_rs::default_provider()
}

/// A server on 127.0.0.1 and how to reach it.
pub struct Remote {
    pub port: u16,
    pub host: String,
    cert: Option<Vec<u8>>,
    /// The app and the local listener the remote one shares its state with.
    _server: common::Server,
    _keep: Vec<Box<dyn std::any::Any>>,
}

pub struct Setup {
    pub tls: bool,
    pub serve_shell: bool,
    /// `https://<authority>` of the public origin; `None`: 127.0.0.1:<port>.
    pub public: Option<&'static str>,
    pub trusted: Vec<std::net::IpAddr>,
}

pub fn tls_setup() -> Setup {
    Setup {
        tls: true,
        serve_shell: true,
        public: None,
        trusted: Vec::new(),
    }
}

pub async fn start(setup: Setup) -> Remote {
    let server = common::start_on(
        Arc::new(SqliteStore::open_in_memory().unwrap()),
        Catalog::default(),
    )
    .await;
    let listener = papote_server::bind_addr("127.0.0.1:0".parse().unwrap())
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let port = addr.port();
    let mut keep: Vec<Box<dyn std::any::Any>> = Vec::new();
    let cert: Option<TestCert> = setup.tls.then(remote_cert::make);
    let shell = setup.serve_shell.then(|| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        std::fs::write(dir.path().join("index.html"), "<html>shell</html>").unwrap();
        std::fs::write(dir.path().join("assets/app.js"), "console.log(1)").unwrap();
        std::fs::write(dir.path().join(".env"), "SECRET").unwrap();
        dir
    });
    let public = match setup.public {
        Some(origin) => origin.to_owned(),
        None => format!("https://127.0.0.1:{port}"),
    };
    let public = PublicOrigin::parse(&public).unwrap();
    let network = Network {
        listen: addr,
        tls: cert.as_ref().map(|c| c.files.clone()),
        behind_tls_proxy: cert.is_none(),
        public_origin: Some(public.clone()),
        trusted_proxies: setup.trusted.into_iter().map(Into::into).collect(),
        shell_dir: shell.as_ref().map(|d| d.path().to_owned()),
    };
    let front = papote_server::build_front(
        &network,
        Token::parse(TOKEN).unwrap(),
        vec![ORIGIN.into()],
        port,
    )
    .unwrap();
    let accept = papote_server::serve_front(listener, server.app.clone(), Arc::new(front)).unwrap();
    keep.push(Box::new(shell));
    keep.push(Box::new(accept));
    let cert_der = cert.as_ref().map(|c| c.cert_der.clone());
    keep.push(Box::new(cert));
    Remote {
        port,
        host: public.authority(),
        cert: cert_der,
        _server: server,
        _keep: keep,
    }
}

impl Remote {
    pub fn origin(&self) -> String {
        format!("https://{}", self.host)
    }

    pub async fn connect(&self) -> Stream {
        let tcp = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        let Some(der) = &self.cert else {
            return Box::new(tcp);
        };
        let config = rustls::ClientConfig::builder_with_provider(Arc::new(provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pinned(der.clone())))
            .with_no_client_auth();
        let name = ServerName::try_from("127.0.0.1").unwrap();
        let tls = tokio_rustls::TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await
            .unwrap();
        Box::new(tls)
    }

    /// Sends a request; the answer's status, head and body (the server closes after it).
    pub async fn http(&self, request: &str) -> (u16, String, String) {
        let mut s = self.connect().await;
        s.write_all(request.as_bytes()).await.unwrap();
        let mut all = Vec::new();
        let _ =
            tokio::time::timeout(std::time::Duration::from_secs(5), s.read_to_end(&mut all)).await;
        let text = String::from_utf8_lossy(&all).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let status = head
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        (status, head.to_owned(), body.to_owned())
    }

    pub async fn get(&self, path: &str) -> (u16, String, String) {
        let req = format!("GET {path} HTTP/1.1\r\nHost: {}\r\n\r\n", self.host);
        self.http(&req).await
    }

    pub async fn post_session(
        &self,
        origin: &str,
        content_type: &str,
        body: &str,
        extra: &str,
    ) -> (u16, String, String) {
        let req = format!(
            "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {origin}\r\nContent-Type: {content_type}\r\n\
             Content-Length: {}\r\n{extra}\r\n{body}",
            self.host,
            body.len()
        );
        self.http(&req).await
    }

    pub async fn sign_in(&self, key: &str) -> (u16, String, String) {
        let body = json!({ "key": key }).to_string();
        self.post_session(&self.origin(), "application/json", &body, "")
            .await
    }

    /// The upgrade request, with the given `Host`, `Origin` and token.
    pub async fn upgrade(
        &self,
        host: &str,
        origin: &str,
        token: &str,
        extra: &str,
    ) -> (Stream, String) {
        let mut s = self.connect().await;
        let req = format!(
            "GET / HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\
             Origin: {origin}\r\nSec-WebSocket-Protocol: papote.v1, token.{token}\r\n{extra}\r\n",
            ws_key()
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0u8; 1];
            if s.read(&mut byte).await.unwrap_or(0) == 0 {
                break;
            }
            head.push(byte[0]);
        }
        (s, String::from_utf8_lossy(&head).into_owned())
    }

    /// The status of the handshake.
    pub async fn ws_status(&self, host: &str, origin: &str, token: &str) -> u16 {
        let (_, head) = self.upgrade(host, origin, token, "").await;
        head.split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    }

    /// An open WebSocket, `hello` answered.
    pub async fn open(&self, token: &str) -> WebSocketStream<Stream> {
        let (s, head) = self.upgrade(&self.host, &self.origin(), token, "").await;
        assert!(head.starts_with("HTTP/1.1 101"), "{head}");
        assert!(
            head.to_lowercase()
                .contains("sec-websocket-protocol: papote.v1")
        );
        assert!(!head.contains(token), "the token is never echoed");
        let mut ws = WebSocketStream::from_raw_socket(s, Role::Client, None).await;
        say_hello(&mut ws).await;
        ws
    }
}

pub async fn say_hello(ws: &mut WebSocketStream<Stream>) {
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "hello", "params": { "api": 1 } });
    ws.send(Message::Text(hello.to_string().into()))
        .await
        .unwrap();
    let reply = tokio::time::timeout(std::time::Duration::from_secs(5), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let Message::Text(text) = reply else {
        panic!("not text");
    };
    let reply: Value = serde_json::from_str(text.as_str()).unwrap();
    assert_eq!(reply["result"]["api"], 1, "{reply}");
}

pub fn session_of(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap();
    assert_eq!(v["expiresIn"], 12 * 60 * 60);
    let s = v["session"].as_str().unwrap().to_owned();
    assert!(
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    s
}
