//! The pinned dial: a name resolving to `127.0.0.1` is refused unless the person confirmed that
//! address, and the client checks the link's address before every request.

use super::server::FakeServer;
use super::*;
use crate::auth::Auth;
use crate::fault::Fault;
use crate::transport::Transport;
use papote_core::link::McpClient;
use reqwest::header::HeaderMap;

/// A link to `url` that authenticates with nothing.
fn no_auth(url: &str) -> Auth {
    Auth::new(&local_link(url), no_secrets())
}

fn ping() -> Value {
    json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" })
}

#[tokio::test]
async fn a_name_resolving_to_loopback_is_refused_unless_confirmed() {
    let server = FakeServer::start(|s| result(s, json!({}))).await;
    let url = format!("http://localhost:{}/mcp", server.port);
    // Below the address rules of the URL, which refuse `http://` to a name not confirmed:
    // the connection itself refuses it.
    let unconfirmed = Transport::new(&url, None, &limits(), no_auth(&url)).unwrap();
    let Err(Fault::LocalAddress {
        address,
        words: why,
    }) = unconfirmed.post(&ping(), HeaderMap::new()).await
    else {
        panic!("the dial must refuse a loopback address it was not given");
    };
    assert!(
        address.is_loopback(),
        "the person may confirm it: {address}"
    );
    assert!(why.starts_with("localhost resolves to "), "{why}");
    assert!(why.ends_with("which the link does not name"), "{why}");
    assert!(server.seen().is_empty(), "nothing reached the server");
    let confirmed = Transport::new(&url, Some(loopback()), &limits(), no_auth(&url)).unwrap();
    let reply = confirmed.post(&ping(), HeaderMap::new()).await;
    let answer = reply.unwrap().response(1, &mut |_| {}).await.unwrap();
    assert_eq!(answer, json!({}));
    assert_eq!(server.seen().len(), 1, "the confirmed address is reached");
}

#[tokio::test]
async fn the_client_judges_the_address_before_every_request() {
    let server = FakeServer::start(legacy_server("2025-06-18", |s| result(s, one_tool()))).await;
    let client = client();
    let mut link = local_link(&format!("http://localhost:{}/mcp", server.port));
    client.list_tools(&link, None).await.unwrap();
    link.local_address = None;
    let e = client.list_tools(&link, None).await.unwrap_err();
    assert!(e.to_string().starts_with("http:// is allowed only"), "{e}");
    link.url = server.url.clone();
    let e = client.probe(&link).await.unwrap_err();
    assert!(
        e.to_string().contains("127.0.0.1 is on this computer"),
        "{e}"
    );
    link.local_address = Some("127.0.0.2".parse().unwrap());
    assert!(client.probe(&link).await.is_err(), "another address");
    let requests = server.seen().len();
    assert_eq!(
        requests, 4,
        "only the first list reached the server (discover, initialize, initialized, list)"
    );
}
