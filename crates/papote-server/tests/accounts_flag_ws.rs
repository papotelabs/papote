//! Connected accounts behind their experimental switch (Settings › Experimental,
//! `connectedAccounts`, off by default), and a sign-in that never comes back: cancelled by the
//! person, ended by the switch turned off, and refused while the secret store is locked.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::accounts_ws::{Provider, accounts_until, papote, provider};
use crate::common;

use common::*;
use papote_core::accounts::ProviderId;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::sync::Arc;

const PASSWORD: &str = "correct horse battery";

fn set_flag(on: bool) -> Value {
    json!({ "flag": "connectedAccounts", "enabled": on })
}

fn reason(reply: &Value, code: i64) -> Value {
    assert_eq!(reply["error"]["code"], code, "{reply}");
    reply["error"]["data"].clone()
}

#[tokio::test]
async fn the_methods_wait_for_the_switch_and_a_sign_in_ends_without_the_browser() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = Provider::start(|_| (404, json!({}))).await;
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let secrets = Arc::new(MemorySecretStore::new(false));
    let server = papote(tmp.path(), store, secrets, &fake.base).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;

    // Off: every method is refused before its params are read.
    c.call("experimental.set", set_flag(false)).await;
    for (method, params) in [
        ("accounts.list", json!({})),
        ("accounts.connect", json!({ "provider": "microsoft" })),
        ("accounts.setClient", json!({ "nonsense": true })),
    ] {
        let off = c.call(method, params).await;
        assert_eq!(reason(&off, -32008), json!({ "flag": "connectedAccounts" }));
    }
    let flags = c.call("experimental.set", set_flag(true)).await;
    assert_eq!(flags["result"]["connectedAccounts"], true, "{flags}");

    // A locked store refuses a connect at once: its tokens could not be saved.
    let client = json!({ "provider": "microsoft", "clientId": "client-ms" });
    let no_store = c.call("accounts.setClient", client.clone()).await;
    assert_eq!(no_store["result"]["needsOwnClient"], false, "{no_store}");
    let connect = json!({ "provider": "microsoft" });
    let locked = c.call("accounts.connect", connect.clone()).await;
    assert_eq!(reason(&locked, -32002), json!({ "reason": "locked" }));
    let made = c
        .call("secrets.setPassword", json!({ "password": PASSWORD }))
        .await;
    assert_eq!(made["result"]["locked"], false, "{made}");
    c.resub("accounts").await;

    // **Cancel**: the sign-in ends, saving nothing, and the provider says why.
    let reply = c.call("accounts.connect", connect.clone()).await;
    assert!(reply["result"]["address"].is_string(), "{reply}");
    accounts_until(&mut c, |p, _| {
        provider(p, "microsoft")["connecting"] == true
    })
    .await;
    let cancel = c
        .call("accounts.cancelConnect", json!({ "provider": "microsoft" }))
        .await;
    assert_eq!(cancel["result"], json!({}), "{cancel}");
    let (providers, accounts) = accounts_until(&mut c, |p, _| {
        provider(p, "microsoft")["lastConnect"].is_object()
    })
    .await;
    let ms = provider(&providers, "microsoft");
    assert_eq!(ms["connecting"], false, "{ms}");
    assert_eq!(
        ms["lastConnect"],
        json!({ "connected": false, "account": null, "missingScopes": [],
            "refusal": "failed", "words": "the sign-in was cancelled" })
    );
    assert_eq!(
        accounts,
        json!([]),
        "a first connect that fails leaves no row"
    );

    // The switch turned off ends a sign-in waiting for the browser.
    c.call("accounts.connect", connect.clone()).await;
    let ms_id = ProviderId::parse("microsoft").unwrap();
    assert!(server.app.accounts.desk.is_running(&ms_id));
    c.call("experimental.set", set_flag(false)).await;
    assert!(!server.app.accounts.desk.is_running(&ms_id));
    let off = c.call("accounts.connect", connect.clone()).await;
    reason(&off, -32008);
    assert!(fake.seen().is_empty(), "no sign-in reached the provider");

    // Locked again: still listed, never connected.
    c.call("experimental.set", set_flag(true)).await;
    c.call("secrets.lock", json!({})).await;
    let locked = c.call("accounts.connect", connect).await;
    assert_eq!(reason(&locked, -32002), json!({ "reason": "locked" }));
    let list = c.call("accounts.list", json!({})).await;
    let ms = provider(&list["result"]["providers"], "microsoft");
    assert_eq!(ms["clientId"], "client-ms", "{list}");
    assert_eq!(ms["connecting"], false);
}
