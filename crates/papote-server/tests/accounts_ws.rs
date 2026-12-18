//! Settings › Connected accounts over the socket (design: Connected accounts › 4, 7): the
//! person's own client entered, a Google account connected through the browser's callback
//! against a fake provider on loopback, listed on the topic `accounts` with the plugins granted
//! it, its cached token forgotten by the store's lock, then signed out and revoked, its grants
//! gone. No token ever reaches the shell. The provider is a small HTTP/1.1 server on
//! `127.0.0.1` that records what it was sent; the catalogue's addresses are sent to it.

// Test helpers panic on a broken setup: that is a failing test, as an unwrap in a #[test] is.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use common::*;
use papote_core::accounts::AccountError;
use papote_core::ids::{AccountId, WorkspaceSlug};
use papote_core::permission_items::Item;
use papote_core::plugin::grant_items::GrantOrigin;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_core::secret_store::{SecretKey, SecretStore};
use papote_plugin_host::Catalog;
use papote_store_sqlite::SqliteStore;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Made-up values, never real ones.
const ACCESS: &str = "at-google-not-real";
const REFRESH: &str = "rt-google-not-real";
const CLIENT_SECRET: &str = "cs-not-real-123";
const PASSWORD: &str = "correct horse battery";
const READ: &str = "https://www.googleapis.com/auth/gmail.readonly";

/// One request the fake provider received: its verb, path and body.
#[derive(Debug, Clone)]
pub struct Seen {
    pub verb: String,
    pub path: String,
    pub body: String,
}

impl Seen {
    /// A field of its form body, as sent (the tests' values need no decoding).
    pub fn form(&self, name: &str) -> Option<String> {
        self.body.split('&').find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            (k == name).then(|| v.to_owned())
        })
    }
}

type Handler = dyn Fn(&Seen) -> (u16, Value) + Send + Sync;

/// A fake provider on `127.0.0.1`: its base address and what it was sent.
pub struct Provider {
    pub base: String,
    pub seen: Arc<Mutex<Vec<Seen>>>,
}

impl Provider {
    pub async fn start(handler: impl Fn(&Seen) -> (u16, Value) + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen: Arc<Mutex<Vec<Seen>>> = Arc::default();
        let handler: Arc<Handler> = Arc::new(handler);
        let log = seen.clone();
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                tokio::spawn(serve(stream, handler.clone(), log.clone()));
            }
        });
        Self {
            base: format!("http://127.0.0.1:{port}"),
            seen,
        }
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

/// Answers each request of one connection until it closes.
async fn serve(mut stream: TcpStream, handler: Arc<Handler>, seen: Arc<Mutex<Vec<Seen>>>) {
    let mut buf = Vec::new();
    loop {
        let Some(end) = find(&buf, b"\r\n\r\n") else {
            let mut chunk = [0u8; 4096];
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
            continue;
        };
        let head = String::from_utf8_lossy(&buf[..end]).to_string();
        let length: usize = head
            .lines()
            .find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.eq_ignore_ascii_case("content-length")
                    .then(|| v.trim().parse().unwrap())
            })
            .unwrap_or(0);
        while buf.len() < end + 4 + length {
            let mut chunk = [0u8; 4096];
            match stream.read(&mut chunk).await {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
        let body = String::from_utf8_lossy(&buf[end + 4..end + 4 + length]).to_string();
        buf.drain(..end + 4 + length);
        let mut words = head.lines().next().unwrap_or_default().split(' ');
        let request = Seen {
            verb: words.next().unwrap_or_default().to_owned(),
            path: words.next().unwrap_or_default().to_owned(),
            body,
        };
        seen.lock().unwrap().push(request.clone());
        let (status, answer) = handler(&request);
        let answer = answer.to_string();
        let reply = format!(
            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{answer}",
            answer.len()
        );
        if stream.write_all(reply.as_bytes()).await.is_err() {
            return;
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Google as the catalogue reaches it, rebased onto the fake provider.
fn google(seen: &Seen) -> (u16, Value) {
    match (seen.verb.as_str(), seen.path.as_str()) {
        ("POST", "/token") => (
            200,
            json!({ "access_token": ACCESS, "token_type": "Bearer", "expires_in": 3600,
                "refresh_token": REFRESH, "scope": format!("openid email profile {READ}") }),
        ),
        ("GET", "/v1/userinfo") => (
            200,
            json!({ "sub": "1234", "email": "Me@Gmail.com", "email_verified": true, "name": "Me" }),
        ),
        ("POST", "/revoke") => (200, json!({})),
        _ => (404, json!({})),
    }
}

/// The value of `name` in `address`'s query, as written there.
pub fn param<'a>(address: &'a str, name: &str) -> &'a str {
    let query = address.split_once('?').unwrap().1;
    query
        .split('&')
        .find_map(|pair| pair.strip_prefix(&format!("{name}=")))
        .unwrap_or_else(|| panic!("no {name} in {address}"))
}

/// The browser coming back to the loopback listener of `address` with `code`; answers the page
/// the browser is shown.
pub async fn come_back(address: &str, code: &str) -> String {
    let redirect = param(address, "redirect_uri")
        .replace("%3A", ":")
        .replace("%2F", "/");
    let host = redirect
        .strip_prefix("http://")
        .unwrap()
        .split('/')
        .next()
        .unwrap()
        .to_owned();
    let state = param(address, "state");
    let mut stream = TcpStream::connect(&host).await.unwrap();
    let request = format!(
        "GET /callback?code={code}&state={state} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut page = String::new();
    tokio::time::timeout(Duration::from_secs(10), stream.read_to_string(&mut page))
        .await
        .expect("the listener answered")
        .unwrap();
    page
}

/// The providers and accounts of the next `accounts` patch for which `done` holds; every patch
/// looked at is checked to hold no token.
pub async fn accounts_until(
    c: &mut Client,
    done: impl Fn(&Value, &Value) -> bool,
) -> (Value, Value) {
    loop {
        let p = c.patch().await;
        if p["topic"] != "accounts" {
            continue;
        }
        no_token(&p);
        let (providers, accounts) = (&p["ops"][0], &p["ops"][1]);
        assert_eq!(providers["path"], json!(["providers"]), "{p}");
        assert_eq!(accounts["path"], json!(["accounts"]), "{p}");
        if done(&providers["value"], &accounts["value"]) {
            return (providers["value"].clone(), accounts["value"].clone());
        }
    }
}

/// `value` as text holds no token, code or client secret.
pub fn no_token(value: &Value) {
    let text = value.to_string();
    for secret in [ACCESS, REFRESH, CLIENT_SECRET, "c-1"] {
        assert!(!text.contains(secret), "a secret reached the shell");
    }
}

pub fn provider<'a>(providers: &'a Value, id: &str) -> &'a Value {
    providers
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap_or_else(|| panic!("no provider {id} listed"))
}

fn refused(reply: &Value, code: i64) -> &Value {
    assert_eq!(reply["error"]["code"], code, "{reply}");
    &reply["error"]
}

/// A server whose plugin `mailer` (a manifest without a backend) is added to `default`, its
/// secrets in `secrets`, its providers rebased onto `base`, connected accounts on.
pub async fn papote(
    dir: &std::path::Path,
    store: Arc<SqliteStore>,
    secrets: Arc<MemorySecretStore>,
    base: &str,
) -> Server {
    let plugin = dir.join("plugins/mailer");
    std::fs::create_dir_all(&plugin).unwrap();
    let m = json!({ "id": "mailer", "name": "Mailer", "version": "1.0.0", "api": 1 });
    std::fs::write(plugin.join("plugin.json"), m.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut stores = papote_server::Stores::sqlite(store);
    stores.secrets = secrets;
    stores.account_oauth = Arc::new(papote_accounts::ProviderOAuth::for_tests(base));
    let server = start_stores_added(stores, catalog, None).await;
    let flag = papote_core::experimental::ExperimentalFlag::ConnectedAccounts;
    server.app.experimental.set(flag, true).await.unwrap();
    server
}

#[tokio::test]
async fn an_account_is_connected_listed_and_signed_out_over_the_socket() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = Provider::start(google).await;
    let secrets = Arc::new(MemorySecretStore::new(false));
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = papote(tmp.path(), store.clone(), secrets.clone(), &fake.base).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let made = c
        .call("secrets.setPassword", json!({ "password": PASSWORD }))
        .await;
    assert_eq!(made["result"]["locked"], false, "{made}");
    let topic = c.resub("accounts").await;
    let snapshot = &topic["snapshot"];
    assert_eq!(snapshot["accounts"], json!([]), "{topic}");
    let g = provider(&snapshot["providers"], "google");
    assert_eq!(g["needsOwnClient"], true);
    assert_eq!(g["needsClientSecret"], true);
    assert!(
        g["scopes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["short"] == "gmail.readonly"
                && s["words"] == "read your email"
                && s["size"] == "large")
    );

    // Papote ships no Google client yet: the person's own comes first.
    let early = c
        .call("accounts.connect", json!({ "provider": "google" }))
        .await;
    assert_eq!(refused(&early, -32002)["data"]["reason"], "needsOwnClient");
    assert!(fake.seen().is_empty());
    let id_only = json!({ "provider": "google", "clientId": "client-1" });
    let set = c.call("accounts.setClient", id_only).await;
    assert_eq!(set["result"]["clientId"], "client-1", "{set}");
    assert_eq!(
        set["result"]["needsOwnClient"], true,
        "Google wants the secret too"
    );
    let both = json!({ "provider": "google", "clientId": "client-1",
        "clientSecret": CLIENT_SECRET });
    let set = c.call("accounts.setClient", both).await;
    no_token(&set);
    assert_eq!(set["result"]["clientSecretSet"], true, "{set}");
    assert_eq!(set["result"]["needsOwnClient"], false);
    let bad = c
        .call(
            "accounts.setClient",
            json!({ "provider": "google", "clientId": "a b" }),
        )
        .await;
    refused(&bad, -32602);
    let unknown = c
        .call("accounts.connect", json!({ "provider": "acme" }))
        .await;
    refused(&unknown, -32602);

    // **Connect**: the address at once, the account once the browser comes back.
    let connect = json!({ "provider": "google", "scopes": ["gmail.readonly"] });
    let reply = c.call("accounts.connect", connect).await;
    let address = reply["result"]["address"].as_str().unwrap().to_owned();
    assert!(
        address.starts_with(&format!("{}/o/oauth2/v2/auth?", fake.base)),
        "{address}"
    );
    assert_eq!(param(&address, "client_id"), "client-1");
    no_token(&reply);
    accounts_until(&mut c, |p, _| provider(p, "google")["connecting"] == true).await;
    let page = come_back(&address, "c-1").await;
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    let (providers, accounts) = accounts_until(&mut c, |_, a| a[0]["status"] == "ready").await;
    let g = provider(&providers, "google");
    assert_eq!(g["connecting"], false);
    assert_eq!(g["lastConnect"]["connected"], true, "{g}");
    assert_eq!(g["lastConnect"]["missingScopes"], json!([]));
    let account = &accounts[0];
    assert_eq!(account["key"], "me@gmail.com", "the account's key");
    assert_eq!(
        account["label"], "Me@Gmail.com",
        "the label follows the email as written"
    );
    assert_eq!(account["ownClient"], true);
    assert!(account["scopes"].as_array().unwrap().contains(&json!(READ)));
    let id = account["id"].as_str().unwrap().to_owned();
    let token = fake.seen()[0].clone();
    assert_eq!(token.form("client_secret").as_deref(), Some(CLIENT_SECRET));

    // A plugin granted the account is listed with it.
    let ws = WorkspaceSlug::parse("default").unwrap();
    let item = Item::parse("account:google/me@gmail.com").unwrap();
    let scopes = vec!["gmail.readonly".to_owned()];
    let granted =
        server
            .app
            .plugins
            .allow_account(&ws, "mailer", &item, &scopes, GrantOrigin::Person);
    assert!(granted.await.unwrap());
    let name = workspace_name(&store, &ws).await;
    let mailer = json!([{ "workspace": "default", "workspaceName": name, "plugin": "mailer",
        "pluginName": "Mailer", "scopes": ["gmail.readonly"] }]);
    // The grant alone publishes the topic: **Used by** follows without a call.
    accounts_until(&mut c, |_, a| a[0]["usedBy"] == mailer).await;
    let uses = c.call("accounts.grants", json!({ "account": id })).await;
    assert_eq!(uses["result"], mailer, "{uses}");
    let list = c.call("accounts.list", json!({})).await;
    no_token(&list);
    assert_eq!(list["result"]["accounts"][0]["usedBy"], mailer, "{list}");

    // Lock forgets the token served: a locked store serves none.
    let account_id = AccountId::parse(&id).unwrap();
    let service = server.app.accounts.service.clone();
    assert!(service.access_token(&account_id).await.is_ok());
    let locked = c.call("secrets.lock", json!({})).await;
    assert_eq!(locked["result"]["locked"], true, "{locked}");
    let none = service.access_token(&account_id).await;
    assert_eq!(none.err(), Some(AccountError::Locked));
    let out = json!({ "account": id, "revoke": true });
    let while_locked = c.call("accounts.signOut", out.clone()).await;
    assert_eq!(refused(&while_locked, -32002)["data"]["reason"], "locked");
    let listed = c.call("accounts.list", json!({})).await;
    assert_eq!(
        listed["result"]["accounts"][0]["id"], id,
        "listed while locked"
    );
    c.call("secrets.unlock", json!({ "password": PASSWORD }))
        .await;
    assert!(service.access_token(&account_id).await.is_ok());

    // **Sign out**: revoked at the provider, the grants gone, the tokens gone.
    let signed_out = c.call("accounts.signOut", out).await;
    assert_eq!(
        signed_out["result"],
        json!({ "revoked": true, "words": null, "grantsRemoved": 1 }),
        "{signed_out}"
    );
    let revoke = fake
        .seen()
        .into_iter()
        .find(|s| s.path == "/revoke")
        .unwrap();
    assert_eq!(revoke.form("token").as_deref(), Some(REFRESH));
    accounts_until(&mut c, |_, a| a == &json!([])).await;
    let gone = c.call("accounts.grants", json!({ "account": id })).await;
    assert_eq!(refused(&gone, -32001)["data"]["reason"], "unknown-account");
    let key = SecretKey::parse(&format!("secret:account/{id}.oauth")).unwrap();
    assert_eq!(secrets.get(&key).await.unwrap(), None);
    let added = papote_core::store::Store::added_plugins(store.as_ref(), &ws)
        .await
        .unwrap();
    assert!(added.iter().all(|g| g.account_grants().is_empty()));
}

/// The display name of the workspace `ws`.
async fn workspace_name(store: &Arc<SqliteStore>, ws: &WorkspaceSlug) -> String {
    let workspace = papote_core::store::Store::workspace(store.as_ref(), ws).await;
    workspace.unwrap().unwrap().name
}

/// Connects Google's `me@gmail.com` with the person's own client through the fake provider;
/// answers the account's id once it is ready on the topic.
async fn connect_me(c: &mut Client, fake: &Provider) -> String {
    let made = c
        .call("secrets.setPassword", json!({ "password": PASSWORD }))
        .await;
    assert_eq!(made["result"]["locked"], false, "{made}");
    c.resub("accounts").await;
    let client = json!({ "provider": "google", "clientId": "client-1",
        "clientSecret": CLIENT_SECRET });
    let set = c.call("accounts.setClient", client).await;
    assert_eq!(set["result"]["needsOwnClient"], false, "{set}");
    let connect = json!({ "provider": "google", "scopes": ["gmail.readonly"] });
    let reply = c.call("accounts.connect", connect).await;
    let address = reply["result"]["address"].as_str().unwrap().to_owned();
    assert!(address.starts_with(&fake.base), "{address}");
    come_back(&address, "c-1").await;
    let (_, accounts) = accounts_until(c, |_, a| a[0]["status"] == "ready").await;
    accounts[0]["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn revoke_grant_takes_the_account_from_one_plugin_only() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = Provider::start(google).await;
    let secrets = Arc::new(MemorySecretStore::new(false));
    let store = Arc::new(SqliteStore::open_in_memory().unwrap());
    let server = papote(tmp.path(), store.clone(), secrets, &fake.base).await;
    let mut c = Client::connect(server.port).await;
    c.hello().await;
    let id = connect_me(&mut c, &fake).await;
    let ws = WorkspaceSlug::parse("default").unwrap();
    let item = Item::parse("account:google/me@gmail.com").unwrap();
    let scopes = vec!["gmail.readonly".to_owned()];
    let plugins = &server.app.plugins;
    let granted = plugins.allow_account(&ws, "mailer", &item, &scopes, GrantOrigin::Person);
    assert!(granted.await.unwrap());
    let (_, accounts) = accounts_until(&mut c, |_, a| a[0]["usedBy"] != json!([])).await;
    let used = &accounts[0]["usedBy"][0];
    assert_eq!(used["pluginName"], "Mailer", "the plugin using it");
    assert_eq!(used["workspaceName"], workspace_name(&store, &ws).await);

    // An unknown account: the shell's usual not-found.
    let ghost = json!({ "account": "ac_01JD3X9A2K0000000000000000", "plugin": "mailer",
        "workspace": "default" });
    let unknown = c.call("accounts.revokeGrant", ghost).await;
    assert_eq!(
        refused(&unknown, -32001)["data"]["reason"],
        "unknown-account"
    );
    // A workspace that does not exist is a bad parameter.
    let nowhere = json!({ "account": id, "plugin": "mailer", "workspace": "nowhere" });
    refused(&c.call("accounts.revokeGrant", nowhere).await, -32602);
    // A plugin not added there holds no grant: nothing changes.
    let other = json!({ "account": id, "plugin": "notes", "workspace": "default" });
    let none = c.call("accounts.revokeGrant", other).await;
    assert_eq!(none["result"], json!({ "removed": false }), "{none}");

    // **Revoke**: the grant goes, the account stays, the topic follows.
    let revoke = json!({ "account": id, "plugin": "mailer", "workspace": "default" });
    let done = c.call("accounts.revokeGrant", revoke.clone()).await;
    assert_eq!(done["result"], json!({ "removed": true }), "{done}");
    let (_, accounts) = accounts_until(&mut c, |_, a| a[0]["usedBy"] == json!([])).await;
    assert_eq!(accounts[0]["id"], id.as_str(), "the account stays");
    assert_eq!(accounts[0]["status"], "ready");
    let added = papote_core::store::Store::added_plugins(store.as_ref(), &ws)
        .await
        .unwrap();
    let mailer = added
        .iter()
        .find(|g| g.plugin.as_str() == "mailer")
        .unwrap();
    assert!(mailer.account_grants().is_empty(), "{mailer:?}");
    let uses = c.call("accounts.grants", json!({ "account": id })).await;
    assert_eq!(uses["result"], json!([]), "{uses}");

    // The same plugin again: it no longer holds the grant.
    let again = c.call("accounts.revokeGrant", revoke).await;
    assert_eq!(again["result"], json!({ "removed": false }), "{again}");
}
