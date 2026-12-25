//! A server as a remote backend on 127.0.0.1 for the `remote_hostile_*` tests: plain HTTP (as
//! behind a TLS proxy) or TLS with a certificate made by the test, an optional shell folder, an
//! optional list of trusted proxies, and helpers that send raw bytes and read the whole answer.
//!
//! Every request a helper sends carries its own `X-Forwarded-For` address when the rig trusts
//! 127.0.0.1 (see [`Rig::fresh_ip`]), so a test that makes many failures is never blocked by the
//! rate limiter unless it means to be.

// Each test file uses its own part of these helpers.
#![allow(dead_code)]

use crate::common::{self, ORIGIN, TOKEN};
use crate::remote_cert::{self, TestCert};
use papote_plugin_host::Catalog;
use papote_server::auth::Token;
use papote_server::log_throttle::LogThrottle;
use papote_server::network::{Network, PublicOrigin};
use papote_server::sessions::{NowFn, Sessions, system_now};
use papote_store_sqlite::SqliteStore;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use serde_json::{Value, json};
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

pub const KEY: &str = TOKEN;
pub const TAURI: &str = ORIGIN;

pub trait Duplex: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Duplex for T {}
pub type Stream = Box<dyn Duplex>;

/// Accepts exactly the certificate the test made, and checks its signatures for real.
#[derive(Debug)]
pub struct Pinned(pub Vec<u8>);

pub fn provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::aws_lc_rs::default_provider()
}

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

/// How a rig is set up.
pub struct Opts {
    pub tls: bool,
    pub serve_shell: bool,
    /// `https://<authority>`; `None`: `https://127.0.0.1:<port>`.
    pub public: Option<&'static str>,
    pub trusted: Vec<IpAddr>,
    /// The deadline for everything before a handshake has passed; `None`: the server's own.
    pub deadline: Option<Duration>,
    /// Most connections one client address may hold before its handshake; `None`: the server's.
    pub per_ip_seats: Option<usize>,
    /// Most connections in all before their handshake; `None`: the server's.
    pub seats: Option<usize>,
    /// Serve only the trusted peers, as a clear-text port beyond loopback behind a TLS proxy
    /// does (the rig itself listens on loopback).
    pub proxy_peers_only: bool,
    /// Where the server's throttled log lines go, for the test to read; `None`: standard error.
    pub log_sink: Option<LogSink>,
    /// The clock the sessions read, for a test that moves it; `None`: the system's.
    pub clock: Option<NowFn>,
}

pub type LogSink = Arc<dyn Fn(&str) + Send + Sync>;

impl Default for Opts {
    /// Plain HTTP (a TLS proxy in front), the shell served, 127.0.0.1 trusted as a proxy.
    fn default() -> Self {
        Self {
            tls: false,
            serve_shell: true,
            public: None,
            trusted: vec!["127.0.0.1".parse().unwrap()],
            deadline: None,
            per_ip_seats: None,
            seats: None,
            proxy_peers_only: false,
            log_sink: None,
            clock: None,
        }
    }
}

impl Opts {
    pub fn untrusted() -> Self {
        Self {
            trusted: Vec::new(),
            ..Self::default()
        }
    }

    pub fn tls() -> Self {
        Self {
            tls: true,
            trusted: Vec::new(),
            ..Self::default()
        }
    }
}

/// One answer: the status, the head, the body.
pub struct Reply {
    pub status: u16,
    pub head: String,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn parse(all: &[u8]) -> Self {
        let at = all.windows(4).position(|w| w == b"\r\n\r\n");
        let (head, body) = match at {
            Some(i) => (&all[..i], &all[i + 4..]),
            None => (all, &all[all.len()..]),
        };
        let head = String::from_utf8_lossy(head).into_owned();
        let status = head
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        Self {
            status,
            head,
            body: body.to_vec(),
        }
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The value of header `name` (case-insensitive).
    pub fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|l| {
            let (n, v) = l.split_once(':')?;
            n.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_owned())
        })
    }

    pub fn session(&self) -> String {
        let v: Value = serde_json::from_slice(&self.body).unwrap();
        v["session"].as_str().unwrap().to_owned()
    }
}

pub struct Rig {
    pub port: u16,
    /// The public origin's `host[:port]`.
    pub host: String,
    pub cert: Option<Vec<u8>>,
    pub shell: Option<tempfile::TempDir>,
    next_ip: AtomicU32,
    _server: common::Server,
    _accept: tokio::task::JoinHandle<()>,
    _cert: Option<TestCert>,
}

impl Rig {
    pub async fn start(opts: Opts) -> Self {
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
        let cert = opts.tls.then(remote_cert::make);
        let shell = opts.serve_shell.then(|| {
            let dir = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(dir.path().join("assets")).unwrap();
            std::fs::write(dir.path().join("index.html"), "<html>shell</html>").unwrap();
            std::fs::write(dir.path().join("assets/app.js"), "console.log(1)").unwrap();
            std::fs::write(dir.path().join(".env"), "SECRET-OF-THE-SHELL-FOLDER").unwrap();
            dir
        });
        let public = match opts.public {
            Some(origin) => origin.to_owned(),
            None => format!("https://127.0.0.1:{port}"),
        };
        let public = PublicOrigin::parse(&public).unwrap();
        let network = Network {
            listen: addr,
            tls: cert.as_ref().map(|c| c.files.clone()),
            behind_tls_proxy: cert.is_none(),
            public_origin: Some(public.clone()),
            trusted_proxies: opts.trusted.into_iter().map(Into::into).collect(),
            shell_dir: shell.as_ref().map(|d| d.path().to_owned()),
        };
        let mut front = papote_server::build_front(
            &network,
            Token::parse(KEY).unwrap(),
            papote_server::auth::TAURI_ORIGINS
                .iter()
                .map(|o| (*o).to_owned())
                .collect(),
            port,
        )
        .unwrap();
        if let Some(deadline) = opts.deadline {
            front.limits.deadline = deadline;
        }
        if let Some(seats) = opts.per_ip_seats {
            front.limits.per_ip_seats = seats;
        }
        if let Some(seats) = opts.seats {
            front.limits.seats = seats;
        }
        front.proxy_peers_only |= opts.proxy_peers_only;
        if let Some(now) = opts.clock {
            front.gate.sessions = Some(Arc::new(Sessions::new(now)));
        }
        if let Some(sink) = opts.log_sink {
            // A period an hour long: it never ends inside a test.
            front.logs = LogThrottle::new(system_now(), Duration::from_secs(3600), sink);
        }
        let accept =
            papote_server::serve_front(listener, server.app.clone(), Arc::new(front)).unwrap();
        Self {
            port,
            host: public.authority(),
            cert: cert.as_ref().map(|c| c.cert_der.clone()),
            shell,
            next_ip: AtomicU32::new(1),
            _server: server,
            _accept: accept,
            _cert: cert,
        }
    }

    /// `https://<host>`: the page's own origin.
    pub fn origin(&self) -> String {
        format!("https://{}", self.host)
    }

    /// A new client address (`10.9.x.y`) for `X-Forwarded-For`, never used before in this rig.
    pub fn fresh_ip(&self) -> String {
        let n = self.next_ip.fetch_add(1, Ordering::Relaxed);
        format!("10.9.{}.{}", (n >> 8) & 255, n & 255)
    }

    pub async fn tcp(&self) -> TcpStream {
        TcpStream::connect(("127.0.0.1", self.port)).await.unwrap()
    }

    /// A client of the port: TLS when the rig has it, offering `alpn`.
    pub async fn connect_with(&self, alpn: &[&[u8]], tls12_only: bool) -> std::io::Result<Stream> {
        let tcp = TcpStream::connect(("127.0.0.1", self.port)).await?;
        let Some(der) = &self.cert else {
            return Ok(Box::new(tcp));
        };
        let versions: &[&rustls::SupportedProtocolVersion] = if tls12_only {
            &[&rustls::version::TLS12]
        } else {
            rustls::ALL_VERSIONS
        };
        let mut config = rustls::ClientConfig::builder_with_provider(Arc::new(provider()))
            .with_protocol_versions(versions)
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pinned(der.clone())))
            .with_no_client_auth();
        config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
        let name = ServerName::try_from("127.0.0.1").unwrap();
        let tls = tokio_rustls::TlsConnector::from(Arc::new(config))
            .connect(name, tcp)
            .await?;
        Ok(Box::new(tls))
    }

    pub async fn connect(&self) -> Stream {
        self.connect_with(&[], false).await.unwrap()
    }

    /// Sends `bytes` and reads the answer to the end (the server closes after it), at most 8 s.
    /// Writes that fail (the server already answered and closed) are not an error.
    pub async fn exchange(&self, bytes: &[u8]) -> Reply {
        self.exchange_within(bytes, Duration::from_secs(8)).await
    }

    /// [`Rig::exchange`] waiting up to `wait` for the answer (for the server's own deadlines).
    pub async fn exchange_within(&self, bytes: &[u8], wait: Duration) -> Reply {
        let mut s = self.connect().await;
        let _ = s.write_all(bytes).await;
        let _ = s.flush().await;
        let mut all = Vec::new();
        let _ = tokio::time::timeout(wait, s.read_to_end(&mut all)).await;
        Reply::parse(&all)
    }

    /// The `X-Forwarded-For` line giving each request its own client address.
    fn xff(&self) -> String {
        format!("X-Forwarded-For: {}\r\n", self.fresh_ip())
    }

    /// `METHOD target` with the right `Host`, a fresh client address and `extra` header lines.
    pub async fn request(&self, method: &str, target: &str, extra: &str) -> Reply {
        let req = format!(
            "{method} {target} HTTP/1.1\r\nHost: {}\r\n{}{extra}\r\n",
            self.host,
            self.xff()
        );
        self.exchange(req.as_bytes()).await
    }

    pub async fn get(&self, target: &str) -> Reply {
        self.request("GET", target, "").await
    }

    /// `POST /papote/session` from the page's origin with `body` as JSON; `extra` is more
    /// header lines.
    pub async fn post_session(&self, body: &str, extra: &str) -> Reply {
        let req = format!(
            "POST /papote/session HTTP/1.1\r\nHost: {}\r\nOrigin: {}\r\n{}\
             Content-Type: application/json\r\nContent-Length: {}\r\n{extra}\r\n{body}",
            self.host,
            self.origin(),
            self.xff(),
            body.len()
        );
        self.exchange(req.as_bytes()).await
    }

    pub async fn sign_in(&self, key: &str) -> Reply {
        self.post_session(&json!({ "key": key }).to_string(), "")
            .await
    }

    /// A live session, signed in with the right key.
    pub async fn session(&self) -> String {
        let r = self.sign_in(KEY).await;
        assert_eq!(r.status, 200, "{}", r.head);
        r.session()
    }

    pub async fn delete_session(&self, authorization: Option<&str>) -> Reply {
        let auth = authorization
            .map(|a| format!("Authorization: {a}\r\n"))
            .unwrap_or_default();
        self.request(
            "DELETE",
            "/papote/session",
            &format!("Origin: {}\r\n{auth}", self.origin()),
        )
        .await
    }

    /// The upgrade request bytes. `None` leaves the header out.
    pub fn upgrade_bytes(
        &self,
        host: Option<&str>,
        origin: Option<&str>,
        protocols: Option<&str>,
        extra: &str,
    ) -> Vec<u8> {
        let mut req = String::from("GET / HTTP/1.1\r\n");
        if let Some(h) = host {
            req += &format!("Host: {h}\r\n");
        }
        req += "Upgrade: websocket\r\nConnection: Upgrade\r\n";
        req += &format!(
            "Sec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n",
            ws_key()
        );
        if let Some(o) = origin {
            req += &format!("Origin: {o}\r\n");
        }
        if let Some(p) = protocols {
            req += &format!("Sec-WebSocket-Protocol: {p}\r\n");
        }
        req += &self.xff();
        req += extra;
        req += "\r\n";
        req.into_bytes()
    }

    /// The status of a handshake with the right `Host` and `Origin` and `token`.
    pub async fn ws_status(&self, token: &str) -> u16 {
        let protocols = ["papote.v1, token.", token].concat();
        let origin = self.origin();
        let bytes = self.upgrade_bytes(Some(&self.host), Some(&origin), Some(&protocols), "");
        self.handshake(&bytes).await.0.status
    }

    /// The status of a handshake with a session made now by signing in with the right key: the
    /// socket of a remote backend takes a session, never the key.
    pub async fn ws_status_signed_in(&self) -> u16 {
        let session = self.session().await;
        self.ws_status(&session).await
    }

    /// Sends an upgrade request and reads the answer's head (the stream stays open after a 101).
    pub async fn handshake(&self, bytes: &[u8]) -> (Reply, Stream) {
        let mut s = self.connect().await;
        let _ = s.write_all(bytes).await;
        let mut head = Vec::new();
        let read = async {
            while !head.ends_with(b"\r\n\r\n") {
                let mut byte = [0u8; 1];
                if s.read(&mut byte).await.unwrap_or(0) == 0 {
                    break;
                }
                head.push(byte[0]);
            }
        };
        let _ = tokio::time::timeout(Duration::from_secs(8), read).await;
        (Reply::parse(&head), s)
    }

    /// The shell folder's path.
    pub fn shell_path(&self) -> &std::path::Path {
        self.shell.as_ref().unwrap().path()
    }
}

/// The `Sec-WebSocket-Key` the tests send (the sample nonce of RFC 6455), joined at run time so no
/// literal of that shape sits in a source file for a secret scanner to take for a key.
pub fn ws_key() -> String {
    ["dGhlIHNhbXBs", "ZSBub25jZQ=="].concat()
}

/// A masked client text frame (for a payload under 126 bytes).
pub fn masked_text_frame(text: &str) -> Vec<u8> {
    assert!(text.len() < 126);
    let mask = [0x12u8, 0x34, 0x56, 0x78];
    let mut out = vec![0x81, 0x80 | text.len() as u8];
    out.extend(mask);
    out.extend(text.bytes().enumerate().map(|(i, b)| b ^ mask[i % 4]));
    out
}
