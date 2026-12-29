//! The client against fake servers on `127.0.0.1`, no network: the legacy era
//! ([`legacy_tests`]), its limits and cancel ([`limit_tests`]), the modern era and finding the
//! era ([`modern_tests`]), the pinned dial ([`dial_tests`]), authentication and the hiding of
//! secrets ([`auth_tests`]), an OAuth sign-in ([`oauth_tests`]) and its loopback listener
//! ([`listener_tests`]), and an OAuth link's requests ([`oauth_refresh_tests`]) in a fake
//! OAuth world ([`oauth_world`]).

mod auth_tests;
mod dial_tests;
mod legacy_tests;
mod limit_tests;
mod listener_tests;
mod modern_tests;
mod oauth_refresh_tests;
mod oauth_tests;
mod oauth_unsure_tests;
mod oauth_world;
mod server;

use crate::{HttpMcpClient, Limits};
use papote_core::link::fake_secrets::FakeLinkSecrets;
use papote_core::link::record::{Era, LinkAuth, LinkProtocol};
use papote_core::link::{Link, LinkId};
use serde_json::{Value, json};
use server::{Answer, Seen};
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Short times, so a test of a limit takes a moment.
fn limits() -> Limits {
    Limits {
        connect: Duration::from_secs(2),
        exchange: Duration::from_millis(400),
        ..Limits::default()
    }
}

fn client() -> HttpMcpClient {
    HttpMcpClient::with_limits(limits(), no_secrets())
}

/// A secret store holding nothing, for links that authenticate with nothing.
fn no_secrets() -> Arc<FakeLinkSecrets> {
    Arc::new(FakeLinkSecrets::default())
}

/// A link to `url` on this computer, its address confirmed.
fn local_link(url: &str) -> Link {
    let mut link = Link::new(
        LinkId::parse("lab").unwrap(),
        "Lab".into(),
        url.into(),
        LinkAuth::None,
    );
    link.local_address = Some(loopback());
    link
}

fn loopback() -> IpAddr {
    "127.0.0.1".parse().unwrap()
}

fn legacy(version: &str) -> LinkProtocol {
    LinkProtocol {
        era: Era::Legacy,
        version: version.into(),
    }
}

/// The answer to `seen`, a request, with `result`.
fn result(seen: &Seen, result: Value) -> Answer {
    Answer::Json(
        200,
        json!({ "jsonrpc": "2.0", "id": seen.body["id"], "result": result }),
        Vec::new(),
    )
}

/// The answer to `seen` as one message of an SSE stream.
fn response(seen: &Seen, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": seen.body["id"], "result": result })
}

fn text(content: &str) -> Value {
    json!({ "content": [{ "type": "text", "text": content }] })
}

/// A legacy server agreeing `version`: `server/discover`, a method it does not know, is
/// refused `400` without a session as the SDKs do, `initialize` opens session `s<n>` (counted
/// from 1), notifications are accepted, and every other request is answered by `rest`.
fn legacy_server(
    version: &'static str,
    rest: impl Fn(&Seen) -> Answer + Send + Sync + 'static,
) -> impl Fn(&Seen) -> Answer + Send + Sync + 'static {
    let sessions = Arc::new(AtomicUsize::new(0));
    move |seen| match seen.method() {
        "server/discover" => no_session(seen),
        "initialize" => {
            let n = sessions.fetch_add(1, Ordering::SeqCst) + 1;
            let init = json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": true } },
                "serverInfo": { "name": "lab-server", "version": "1" },
                "instructions": "Use search first.",
            });
            Answer::Json(
                200,
                json!({ "jsonrpc": "2.0", "id": seen.body["id"], "result": init }),
                vec![("mcp-session-id", format!("s{n}"))],
            )
        }
        // Notifications, and the client's answers to the server's own requests.
        m if m.starts_with("notifications/") || (m.is_empty() && seen.verb == "POST") => {
            Answer::Accepted
        }
        _ => rest(seen),
    }
}

/// A legacy server's refusal of a request that opens no session: `400` and a JSON-RPC error that
/// is not a modern one.
fn no_session(seen: &Seen) -> Answer {
    let error = json!({ "jsonrpc": "2.0", "id": seen.body["id"],
        "error": { "code": -32000, "message": "Bad Request: Server not initialized" } });
    Answer::Json(400, error, Vec::new())
}

/// A list of one tool, `search`.
fn one_tool() -> Value {
    json!({ "tools": [{ "name": "search", "inputSchema": { "type": "object" } }] })
}
