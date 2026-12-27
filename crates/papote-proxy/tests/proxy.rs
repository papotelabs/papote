//! The proxy against real sockets on loopback: the credential, the allowlist, CONNECT, a plain
//! request and SOCKS5, and the activity each reports.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use base64::Engine as _;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::sandbox::{NetworkEntry, NetworkScheme};
use papote_proxy::{Proxy, Report};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// A server on loopback that echoes what it reads, prefixed by `echo:` once.
async fn echo_server() -> SocketAddr {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut s, _) = listener.accept().await.unwrap();
            tokio::spawn(async move {
                let mut buf = [0u8; 1024];
                let _ = s.write_all(b"echo:").await;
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

struct Lab {
    proxy: Proxy,
    seen: Arc<Mutex<Vec<Activity>>>,
    credential: String,
    echo: SocketAddr,
}

async fn lab() -> Lab {
    let echo = echo_server().await;
    let seen: Arc<Mutex<Vec<Activity>>> = Arc::default();
    let sink = seen.clone();
    let report: Report = Arc::new(move |a| sink.lock().unwrap().push(a));
    let proxy = Proxy::start(report).await.unwrap();
    let network = vec![
        NetworkEntry {
            scheme: NetworkScheme::Http,
            host: "localhost".into(),
            port: echo.port(),
            except: Vec::new(),
        },
        NetworkEntry {
            scheme: NetworkScheme::Tcp,
            host: "localhost".into(),
            port: echo.port(),
            except: Vec::new(),
        },
    ];
    let access = proxy.handle().access(&ws(), &plugin(), network).unwrap();
    assert_eq!(access.address, proxy.handle().address().to_string());
    assert!(access.address.starts_with("127.0.0.1:"));
    Lab {
        proxy,
        seen,
        credential: access.credential,
        echo,
    }
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("main").unwrap()
}

fn plugin() -> PluginId {
    PluginId::parse("git").unwrap()
}

fn basic(password: &str) -> String {
    let token = base64::engine::general_purpose::STANDARD.encode(format!("papote:{password}"));
    format!("Proxy-Authorization: Basic {token}\r\n")
}

/// Sends `head` to the proxy and reads its status line.
async fn ask(lab: &Lab, head: &str) -> (TcpStream, String) {
    let mut s = TcpStream::connect(lab.proxy.handle().address())
        .await
        .unwrap();
    s.write_all(head.as_bytes()).await.unwrap();
    let mut got = Vec::new();
    let mut byte = [0u8; 1];
    while !got.ends_with(b"\r\n\r\n") {
        if s.read(&mut byte).await.unwrap() == 0 {
            break;
        }
        got.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&got).into_owned();
    (s, text.lines().next().unwrap_or_default().to_owned())
}

/// Waits until `n` activities were reported.
async fn activities(lab: &Lab, n: usize) -> Vec<Activity> {
    for _ in 0..200 {
        let seen = lab.seen.lock().unwrap().clone();
        if seen.len() >= n {
            return seen;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    lab.seen.lock().unwrap().clone()
}

#[tokio::test]
async fn a_missing_or_wrong_credential_is_refused() {
    let lab = lab().await;
    let target = format!("localhost:{}", lab.echo.port());
    let (_, status) = ask(&lab, &format!("CONNECT {target} HTTP/1.1\r\n\r\n")).await;
    assert!(status.contains("407"), "{status}");
    let wrong = basic(&"0".repeat(64));
    let (_, status) = ask(&lab, &format!("CONNECT {target} HTTP/1.1\r\n{wrong}\r\n")).await;
    assert!(status.contains("407"), "{status}");
    // Nobody's plugin: nothing to report.
    assert!(lab.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_host_not_granted_is_refused_and_reported() {
    let lab = lab().await;
    let auth = basic(&lab.credential);
    let (_, status) = ask(
        &lab,
        &format!("CONNECT example.org:443 HTTP/1.1\r\n{auth}\r\n"),
    )
    .await;
    assert!(status.contains("403"), "{status}");
    // The grant's port, another way in: a tcp:// grant is not an HTTP one, and vice versa.
    let other = format!(
        "CONNECT localhost:{} HTTP/1.1\r\n{auth}\r\n",
        lab.echo.port() ^ 1
    );
    let (_, status) = ask(&lab, &other).await;
    assert!(status.contains("403"), "{status}");
    let seen = activities(&lab, 2).await;
    assert_eq!(seen[0].target, "example.org:443");
    assert_eq!(seen[0].outcome, ActivityOutcome::Refused);
    assert_eq!(seen[0].interface, ActivityInterface::Proxy);
    assert_eq!(seen[0].plugin, plugin());
    assert_eq!(seen[0].workspace, ws());
}

#[tokio::test]
async fn an_allowed_connect_tunnels_and_counts_its_bytes() {
    let lab = lab().await;
    let auth = basic(&lab.credential);
    let target = format!("localhost:{}", lab.echo.port());
    let (mut s, status) = ask(&lab, &format!("CONNECT {target} HTTP/1.1\r\n{auth}\r\n")).await;
    assert!(status.contains("200"), "{status}");
    s.write_all(b"ping").await.unwrap();
    let mut buf = [0u8; 9];
    s.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf, b"echo:ping");
    drop(s);
    let seen = activities(&lab, 1).await;
    assert_eq!(seen[0].target, target);
    assert_eq!(seen[0].outcome, ActivityOutcome::Allowed);
    assert_eq!(seen[0].bytes, 13);
}

#[tokio::test]
async fn a_new_credential_replaces_the_old_one() {
    let lab = lab().await;
    let handle = lab.proxy.handle();
    let fresh = handle.access(&ws(), &plugin(), vec![]).unwrap();
    assert_ne!(fresh.credential, lab.credential);
    let target = format!("localhost:{}", lab.echo.port());
    let old = basic(&lab.credential);
    let (_, status) = ask(&lab, &format!("CONNECT {target} HTTP/1.1\r\n{old}\r\n")).await;
    assert!(status.contains("407"), "{status}");
    handle.credentials().revoke(&ws(), &plugin());
    let new = basic(&fresh.credential);
    let (_, status) = ask(&lab, &format!("CONNECT {target} HTTP/1.1\r\n{new}\r\n")).await;
    assert!(status.contains("407"), "revoked: {status}");
}

#[tokio::test]
async fn a_credential_follows_its_grant_when_the_grant_changes() {
    let lab = lab().await;
    let credentials = lab.proxy.handle().credentials().clone();
    let auth = basic(&lab.credential);
    let target = format!("localhost:{}", lab.echo.port());
    let connect = format!("CONNECT {target} HTTP/1.1\r\n{auth}\r\n");
    let (_, status) = ask(&lab, &connect).await;
    assert!(status.contains("200"), "{status}");

    // The host is revoked: the credential in the programs' hands stops reaching it at once.
    assert!(credentials.set_network(&ws(), &plugin(), vec![]));
    let (_, status) = ask(&lab, &connect).await;
    assert!(status.contains("403"), "{status}");

    // Granted again (Always allow): it works without a new credential.
    let again = vec![NetworkEntry {
        scheme: NetworkScheme::Http,
        host: "localhost".into(),
        port: lab.echo.port(),
        except: Vec::new(),
    }];
    assert!(credentials.set_network(&ws(), &plugin(), again));
    let (_, status) = ask(&lab, &connect).await;
    assert!(status.contains("200"), "{status}");

    // A plugin with no credential in force has nothing to update.
    let other = PluginId::parse("files").unwrap();
    assert!(!credentials.set_network(&ws(), &other, vec![]));
}

#[tokio::test]
async fn a_plain_request_is_forwarded_in_origin_form() {
    let lab = lab().await;
    let auth = basic(&lab.credential);
    let port = lab.echo.port();
    let head = format!(
        "POST http://localhost:{port}/x?q=1 HTTP/1.1\r\nHost: localhost\r\n{auth}\
         Content-Length: 2\r\n\r\nhi"
    );
    let mut s = TcpStream::connect(lab.proxy.handle().address())
        .await
        .unwrap();
    s.write_all(head.as_bytes()).await.unwrap();
    let mut got = String::new();
    // The echo server never closes on its own: read what it echoed, then stop.
    let mut buf = [0u8; 4096];
    while !got.contains("\r\n\r\nhi") {
        let n = s.read(&mut buf).await.unwrap();
        assert!(n > 0, "closed early: {got}");
        got.push_str(&String::from_utf8_lossy(&buf[..n]));
    }
    assert!(got.starts_with("echo:POST /x?q=1 HTTP/1.1\r\n"), "{got}");
    assert!(!got.contains("Proxy-Authorization"), "{got}");
    assert!(got.contains("Connection: close"), "{got}");
    // An https:// URL is not proxied in clear.
    let (_, status) = ask(
        &lab,
        &format!("GET https://localhost:{port}/ HTTP/1.1\r\n{auth}\r\n"),
    )
    .await;
    assert!(status.contains("400"), "{status}");
}

#[tokio::test]
async fn a_plain_request_gets_the_granted_host_and_is_logged_without_its_path() {
    let lab = lab().await;
    // A server that answers with the request head it got, then closes: the request ends.
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        let mut got = Vec::new();
        let mut byte = [0u8; 1];
        while !got.ends_with(b"\r\n\r\n") && s.read(&mut byte).await.unwrap() > 0 {
            got.push(byte[0]);
        }
        s.write_all(&got).await.unwrap();
    });
    let network = vec![NetworkEntry {
        scheme: NetworkScheme::Http,
        host: "localhost".into(),
        port,
        except: Vec::new(),
    }];
    let access = lab
        .proxy
        .handle()
        .access(&ws(), &plugin(), network)
        .unwrap();
    let auth = basic(&access.credential);
    let head = format!(
        "GET http://localhost:{port}/secret/path?q=1 HTTP/1.1\r\nHost: other.example\r\n{auth}\r\n"
    );
    let mut s = TcpStream::connect(lab.proxy.handle().address())
        .await
        .unwrap();
    s.write_all(head.as_bytes()).await.unwrap();
    let mut got = String::new();
    s.read_to_string(&mut got).await.unwrap();
    assert!(
        got.contains(&format!("Host: localhost:{port}\r\n")),
        "{got}"
    );
    assert!(!got.contains("other.example"), "{got}");
    let seen = activities(&lab, 1).await;
    assert_eq!(seen[0].target, format!("http://localhost:{port}"));
}

#[tokio::test]
async fn a_duplicate_content_length_or_a_lone_lf_is_refused() {
    let lab = lab().await;
    let auth = basic(&lab.credential);
    let port = lab.echo.port();
    let twice = format!(
        "POST http://localhost:{port}/ HTTP/1.1\r\n{auth}Content-Length: 2\r\n\
         Content-Length: 2\r\n\r\nhi"
    );
    let (_, status) = ask(&lab, &twice).await;
    assert!(status.contains("400"), "{status}");
    let lone_lf = format!("GET http://localhost:{port}/ HTTP/1.1\nX: y\r\n{auth}\r\n");
    let (_, status) = ask(&lab, &lone_lf).await;
    assert!(status.contains("400"), "{status}");
    assert!(lab.seen.lock().unwrap().is_empty(), "nothing was forwarded");
}

/// A SOCKS5 CONNECT with `password` to `localhost:port`; returns the reply code (or the
/// sub-negotiation failure as 0xff) and the stream.
async fn socks(lab: &Lab, password: &str, port: u16) -> (u8, TcpStream) {
    let mut s = TcpStream::connect(lab.proxy.handle().address())
        .await
        .unwrap();
    s.write_all(&[5, 1, 2]).await.unwrap();
    let mut two = [0u8; 2];
    s.read_exact(&mut two).await.unwrap();
    assert_eq!(two, [5, 2]);
    let mut auth = vec![1, 6];
    auth.extend_from_slice(b"papote");
    auth.push(u8::try_from(password.len()).unwrap());
    auth.extend_from_slice(password.as_bytes());
    s.write_all(&auth).await.unwrap();
    s.read_exact(&mut two).await.unwrap();
    if two[1] != 0 {
        return (0xff, s);
    }
    let mut request = vec![5, 1, 0, 3, 9];
    request.extend_from_slice(b"localhost");
    request.extend_from_slice(&port.to_be_bytes());
    s.write_all(&request).await.unwrap();
    let mut reply = [0u8; 10];
    s.read_exact(&mut reply).await.unwrap();
    (reply[1], s)
}

#[tokio::test]
async fn socks5_refuses_a_credential_sent_under_another_version() {
    let lab = lab().await;
    let mut s = TcpStream::connect(lab.proxy.handle().address())
        .await
        .unwrap();
    s.write_all(&[5, 1, 2]).await.unwrap();
    let mut two = [0u8; 2];
    s.read_exact(&mut two).await.unwrap();
    assert_eq!(two, [5, 2]);
    // The right password, but version 5 where RFC 1929 says 1.
    let mut auth = vec![5, 6];
    auth.extend_from_slice(b"papote");
    auth.push(u8::try_from(lab.credential.len()).unwrap());
    auth.extend_from_slice(lab.credential.as_bytes());
    s.write_all(&auth).await.unwrap();
    s.read_exact(&mut two).await.unwrap();
    assert_eq!(two, [1, 1], "the sub-negotiation fails");
}

#[tokio::test]
async fn socks5_needs_the_credential_and_a_tcp_grant() {
    let lab = lab().await;
    let port = lab.echo.port();
    let (code, _) = socks(&lab, "wrong", port).await;
    assert_eq!(code, 0xff);
    let (code, _) = socks(&lab, &lab.credential, port ^ 1).await;
    assert_eq!(code, 2, "not allowed by the grant");
    let (code, mut s) = socks(&lab, &lab.credential, port).await;
    assert_eq!(code, 0);
    s.write_all(b"db").await.unwrap();
    let mut buf = [0u8; 7];
    s.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf, b"echo:db");
    drop(s);
    let seen = activities(&lab, 2).await;
    assert_eq!(seen[0].outcome, ActivityOutcome::Refused);
    assert_eq!(seen[1].outcome, ActivityOutcome::Allowed);
    assert_eq!(seen[1].target, format!("localhost:{port}"));
}

/// A granted *name* that resolves to an internal address is refused, though the grant allows
/// it by name: only `localhost` or the address itself may lead inside. A subdomain of
/// `localhost` is such a name: not `localhost` to the grant, while resolvers that follow
/// RFC 6761 (Windows, systemd-resolved) answer loopback for it, with no DNS server asked.
#[tokio::test]
async fn a_granted_name_resolving_to_an_internal_address_is_refused() {
    let echo = echo_server().await;
    let seen: Arc<Mutex<Vec<Activity>>> = Arc::default();
    let sink = seen.clone();
    let report: Report = Arc::new(move |a| sink.lock().unwrap().push(a));
    let proxy = Proxy::start(report).await.unwrap();
    let network = vec![NetworkEntry {
        scheme: NetworkScheme::Http,
        host: NAME.into(),
        port: echo.port(),
        except: Vec::new(),
    }];
    let access = proxy.handle().access(&ws(), &plugin(), network).unwrap();
    let Ok(resolved) = tokio::net::lookup_host((NAME, echo.port())).await else {
        eprintln!("this resolver does not answer {NAME} (RFC 6761): nothing to check here");
        return;
    };
    let resolved: Vec<SocketAddr> = resolved.collect();
    assert!(
        resolved.iter().all(|a| a.ip().is_loopback()),
        "{NAME} resolves to loopback: {resolved:?}"
    );
    let lab = Lab {
        proxy,
        seen,
        credential: access.credential,
        echo,
    };
    let auth = basic(&lab.credential);
    let target = format!("{NAME}:{}", echo.port());
    let (_, status) = ask(&lab, &format!("CONNECT {target} HTTP/1.1\r\n{auth}\r\n")).await;
    assert!(status.contains("403"), "{status}");
    let seen = activities(&lab, 1).await;
    assert_eq!(seen[0].target, target);
    assert_eq!(seen[0].outcome, ActivityOutcome::Refused);
    let why = seen[0].reason.clone().unwrap_or_default();
    assert!(why.contains("loopback"), "{why}");
}

/// A `*.` entry lets through a host under its domain and refuses a sibling domain and a name
/// that only contains the domain. Admission is seen with a name under `localhost`: past the
/// allowlist, the private-address rule refuses it with "loopback", not "not in the grant".
#[tokio::test]
async fn a_wildcard_entry_admits_hosts_under_its_domain_and_refuses_lookalikes() {
    let echo = echo_server().await;
    let seen: Arc<Mutex<Vec<Activity>>> = Arc::default();
    let sink = seen.clone();
    let report: Report = Arc::new(move |a| sink.lock().unwrap().push(a));
    let proxy = Proxy::start(report).await.unwrap();
    let wildcard = |host: &str, port: u16| NetworkEntry {
        scheme: NetworkScheme::Https,
        host: host.into(),
        port,
        except: Vec::new(),
    };
    let network = vec![
        wildcard("*.githubusercontent.com", 443),
        wildcard("*.localhost", echo.port()),
    ];
    let access = proxy.handle().access(&ws(), &plugin(), network).unwrap();
    let lab = Lab {
        proxy,
        seen,
        credential: access.credential,
        echo,
    };
    let auth = basic(&lab.credential);
    let refused = [
        "evilgithubusercontent.com:443",
        "githubusercontent.com.evil.net:443",
        "githubusercontent.com:443",
        "x.actions.githubusercontent.com:8443",
    ];
    for target in refused {
        let (_, status) = ask(&lab, &format!("CONNECT {target} HTTP/1.1\r\n{auth}\r\n")).await;
        assert!(status.contains("403"), "{target}: {status}");
    }
    let seen = activities(&lab, refused.len()).await;
    for (activity, target) in seen.iter().zip(refused) {
        assert_eq!(activity.target, target);
        let why = activity.reason.clone().unwrap_or_default();
        assert!(
            why.contains("is not in the network grant"),
            "{target}: {why}"
        );
    }
    if tokio::net::lookup_host((NAME, echo.port())).await.is_err() {
        eprintln!("this resolver does not answer {NAME} (RFC 6761): admission not checked");
        return;
    }
    let target = format!("{NAME}:{}", echo.port());
    let (_, status) = ask(&lab, &format!("CONNECT {target} HTTP/1.1\r\n{auth}\r\n")).await;
    assert!(status.contains("403"), "{status}");
    let seen = activities(&lab, refused.len() + 1).await;
    let last = &seen[refused.len()];
    assert_eq!(last.target, target);
    let why = last.reason.clone().unwrap_or_default();
    assert!(
        why.contains("loopback"),
        "admitted, then refused by address: {why}"
    );
}

/// A name under `localhost`, which is not `localhost` to a grant.
const NAME: &str = "papote-test.localhost";
