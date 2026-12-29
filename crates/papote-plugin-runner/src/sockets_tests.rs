//! The socket check: the grant, the private-address rule, and the question to the core.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::broker::tests::broker;
use papote_core::plugin::live_grant::LiveGrant;
use papote_core::plugin::sandbox::NetworkEntry;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

fn tcp(host: &str, port: u16) -> NetworkEntry {
    NetworkEntry {
        scheme: NetworkScheme::Tcp,
        host: host.into(),
        port,
        except: Vec::new(),
    }
}

#[tokio::test]
async fn only_a_granted_tcp_address_is_connected_to() {
    let (b, captured) = broker(vec![]);
    b.set_network(vec![
        tcp("localhost", 5432),
        NetworkEntry {
            scheme: NetworkScheme::Https,
            host: "localhost".into(),
            port: 443,
            except: Vec::new(),
        },
    ]);
    assert!(any_granted(&b));
    assert!(name_granted(&b, "localhost"));
    let at = |port: u16| SocketAddr::from(([127, 0, 0, 1], port));
    assert!(decide(&b, at(5432), SocketAddrUse::TcpConnect).await);
    assert!(!decide(&b, at(5433), SocketAddrUse::TcpConnect).await);
    assert!(
        !decide(&b, at(443), SocketAddrUse::TcpConnect).await,
        "https is not tcp"
    );
    assert!(!decide(&b, at(5432), SocketAddrUse::TcpBind).await);
    assert!(
        !decide(
            &b,
            SocketAddr::from(([10, 0, 0, 1], 5432)),
            SocketAddrUse::TcpConnect
        )
        .await
    );
    let lines = captured.lines();
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert!(lines[0].contains(r#""outcome":"allowed""#));
    assert!(
        lines[1..]
            .iter()
            .all(|l| l.contains(r#""outcome":"refused""#))
    );
}

/// An entry with port `0` (any port, `tcp://localhost:*`) covers every port of its host.
#[tokio::test]
async fn an_any_port_entry_matches_every_port() {
    let (b, _captured) = broker(vec![]);
    b.set_network(vec![tcp("127.0.0.1", ANY_PORT)]);
    for port in [1, 5432, 65535] {
        let at = SocketAddr::from(([127, 0, 0, 1], port));
        assert!(decide(&b, at, SocketAddrUse::TcpConnect).await, "{port}");
    }
    let elsewhere = SocketAddr::from(([127, 0, 0, 2], 5432));
    assert!(!decide(&b, elsewhere, SocketAddrUse::TcpConnect).await);
}

/// A granted name is reached only after it was looked up: a connection straight to its
/// address (shared with other names) is not covered, and a name no entry holds is not resolved.
#[tokio::test]
async fn a_granted_name_is_reached_only_after_its_lookup() {
    let (b, _captured) = broker(vec![]);
    b.set_network(vec![tcp("localhost", 5432)]);
    let at = SocketAddr::from(([127, 0, 0, 1], 5432));
    assert!(
        !decide(&b, at, SocketAddrUse::TcpConnect).await,
        "no lookup of the granted name yet"
    );
    assert!(!name_granted(&b, "shared-with-localhost.example"));
    assert!(!b.looked_up.has("shared-with-localhost.example"));
    assert!(
        !decide(&b, at, SocketAddrUse::TcpConnect).await,
        "another name's lookup does not count"
    );
    assert!(name_granted(&b, "localhost"));
    assert!(decide(&b, at, SocketAddrUse::TcpConnect).await);
}

/// With no `tcp://` grant at all, a connection is asked of the core, as a host of `wasi:http`
/// is; once the person allows it (the core widens the live grant, then answers), it goes on.
#[tokio::test]
async fn an_address_no_grant_covers_is_asked_and_allowed_at_once() {
    let (b, captured) = broker(vec![]);
    let (mut to_runner, from_core) = tokio::io::duplex(1 << 16);
    let live = b.clone();
    let _rx = b
        .core
        .route(BufReader::new(from_core).lines(), move |g| live.set_live(g));
    let at = SocketAddr::from(([127, 0, 0, 1], 5432));
    let asking = b.clone();
    let decided = tokio::spawn(async move { decide(&asking, at, SocketAddrUse::TcpConnect).await });

    let mut question = Value::Null;
    for _ in 0..500 {
        let asked = captured
            .lines()
            .into_iter()
            .find(|l| l.contains("grant.ask"));
        if let Some(line) = asked {
            question = serde_json::from_str(&line).unwrap();
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(
        question["params"]["params"]["item"], "network:tcp://127.0.0.1:5432",
        "{question}"
    );
    let widened = LiveGrant {
        network: vec![tcp("127.0.0.1", 5432)],
        ..LiveGrant::default()
    };
    let update = json!({ "jsonrpc": "2.0", "method": "grant.update", "params": widened });
    let answer = json!({ "jsonrpc": "2.0", "id": question["id"],
        "result": { "answer": "granted" } });
    to_runner
        .write_all(format!("{update}\n{answer}\n").as_bytes())
        .await
        .unwrap();
    assert!(decided.await.unwrap(), "{:?}", captured.lines());
    assert!(
        captured
            .lines()
            .iter()
            .any(|l| l.contains(r#""outcome":"allowed""#))
    );
}

/// The core's refusal is the plugin's answer: no `notGranted` report, so no card of its own.
#[tokio::test]
async fn an_address_refused_by_the_person_raises_no_card() {
    let (b, captured) = broker(vec![]);
    let (mut to_runner, from_core) = tokio::io::duplex(1 << 16);
    let _rx = b.core.route(BufReader::new(from_core).lines(), |_| {});
    let asking = b.clone();
    let at = SocketAddr::from(([127, 0, 0, 1], 5432));
    let decided = tokio::spawn(async move { decide(&asking, at, SocketAddrUse::TcpConnect).await });
    let mut id = Value::Null;
    for _ in 0..500 {
        if let Some(line) = captured
            .lines()
            .into_iter()
            .find(|l| l.contains("grant.ask"))
        {
            id = serde_json::from_str::<Value>(&line).unwrap()["id"].clone();
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let answer = json!({ "jsonrpc": "2.0", "id": id,
        "result": { "answer": "refused", "message": "declined by the person" } });
    to_runner
        .write_all(format!("{answer}\n").as_bytes())
        .await
        .unwrap();
    assert!(!decided.await.unwrap());
    let lines = captured.lines();
    assert!(
        lines.iter().any(|l| l.contains("declined by the person")),
        "{lines:?}"
    );
    assert!(!lines.iter().any(|l| l.contains("notGranted")), "{lines:?}");
}
