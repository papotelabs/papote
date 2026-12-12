//! A connection that ends releases the plugin views it opened (`plugin.viewOpened` without
//! its `plugin.viewClosed`), so their plugins may stop idle again: when the shell closes the
//! socket cleanly, when it drops it, and when a request of it is still under way then.

use crate::common;

use common::{Client, start_on};
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The plugin host's `teller` fixture: a Node plugin whose `sleep` handler answers late.
fn teller() -> Catalog {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../papote-plugin-host/tests/fixtures/events");
    let (catalog, warnings) = Catalog::load(&[dir]);
    assert!(warnings.is_empty(), "{warnings:?}");
    catalog
}

/// Waits up to `within` for no view to be open; panics with the count otherwise.
async fn until_released(server: &common::Server, within: Duration) {
    let end = Instant::now() + within;
    while server.app.plugins.open_views() != 0 {
        assert!(
            Instant::now() < end,
            "{} views still open after the connection ended",
            server.app.plugins.open_views()
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn opened(server: &common::Server) -> Client {
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let view = json!({ "workspace": "default", "plugin": "teller" });
    let reply = c.call("plugin.viewOpened", view).await;
    assert_eq!(reply["result"], json!({}), "{reply}");
    assert_eq!(server.app.plugins.open_views(), 1);
    c
}

#[tokio::test]
async fn a_closed_connection_releases_its_views() {
    let server = start_on(Arc::new(SqliteStore::open_in_memory().unwrap()), teller()).await;
    let mut c = opened(&server).await;
    c.ws.close(None).await.unwrap();
    until_released(&server, Duration::from_secs(2)).await;

    // Dropped without a close frame, as a killed window does.
    let c = opened(&server).await;
    drop(c);
    until_released(&server, Duration::from_secs(2)).await;
}

#[tokio::test]
async fn views_are_released_at_once_even_with_a_request_under_way() {
    let server = start_on(Arc::new(SqliteStore::open_in_memory().unwrap()), teller()).await;
    let mut c = opened(&server).await;
    // A handler call that answers long after the socket is gone (within its own timeout).
    let slow = json!({ "workspace": "default", "plugin": "teller", "handler": "sleep",
        "args": { "ms": 10_000 } });
    c.send("plugin.call", slow).await;
    // Let the call reach the plugin.
    tokio::time::sleep(Duration::from_millis(300)).await;
    c.ws.close(None).await.unwrap();
    until_released(&server, Duration::from_secs(2)).await;
}

/// A view's `plugin.viewClosed` sent right after its `plugin.viewOpened`, without waiting for
/// the reply (a tab mounted and gone at once, or remounted), is handled after it: else the
/// close, which finds nothing yet, is lost, and the open that lands after it keeps the plugin
/// from its idle stop until the connection ends (the demo plugin that never stopped idle).
#[tokio::test]
async fn a_close_sent_right_after_its_open_is_never_lost() {
    let server = start_on(Arc::new(SqliteStore::open_in_memory().unwrap()), teller()).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let view = json!({ "workspace": "default", "plugin": "teller" });
    let mut sent = Vec::new();
    for _ in 0..50 {
        sent.push(c.send("plugin.viewOpened", view.clone()).await);
        sent.push(c.send("plugin.viewClosed", view.clone()).await);
    }
    for id in sent {
        let reply = c.reply(id).await;
        assert_eq!(reply["result"], json!({}), "{reply}");
    }
    assert_eq!(server.app.plugins.open_views(), 0, "views left open");
}
