//! `account.*`: the grant read from the record, the host checked again, a 401 marking the
//! token stale, only granted accounts listed, a native read logged without its token, and
//! `account.ensure` asked through the desk during an agent's tool call only.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::callers::Caller;
use crate::catalog::Catalog;
use crate::host::{Host, Timeouts};
use async_trait::async_trait;
use papote_core::accounts::{AccessToken, Account, AccountKey, AccountStatus, ProviderId};
use papote_core::fakes::RecordingSink;
use papote_core::ids::{AccountId, ConversationId};
use papote_core::oauth::ClientRef;
use papote_core::permission_items::Item;
use papote_core::plugin::PluginHost;
use papote_core::plugin::grant_desk::{GrantAnswer, GrantDesk};
use papote_core::plugin::grant_items::GrantOrigin;
use papote_core::time::Timestamp;
use std::sync::atomic::{AtomicBool, Ordering};

const TOKEN: &str = "test-token-not-a-secret";
const SERVING: u64 = 7;

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn account(n: u8, key: &str, scopes: &[&str]) -> Account {
    Account {
        id: AccountId::parse(&format!("ac_01JD3X9A2K000000000000000{n}")).unwrap(),
        provider: ProviderId::parse("google").unwrap(),
        key: AccountKey::parse(key).unwrap(),
        label: format!("{key} (label)"),
        subject: format!("s{n}"),
        scopes: scopes.iter().map(|s| (*s).to_owned()).collect(),
        scopes_wanted: Vec::new(),
        status: AccountStatus::Ready,
        status_words: None,
        expires_at: None,
        connected_at: Timestamp(0),
        refreshed_at: None,
        client: ClientRef::Own,
    }
}

/// The person's accounts, each giving [`TOKEN`]; the reports of a rejected token kept.
#[derive(Default)]
struct Accounts {
    rows: Mutex<Vec<Account>>,
    rejected: Mutex<Vec<(String, String)>>,
    /// Connected accounts turned off while set.
    off: AtomicBool,
}

#[async_trait]
impl PluginAccountSource for Accounts {
    async fn available(&self) -> Result<(), AccountRefusal> {
        if self.off.load(Ordering::SeqCst) {
            return Err(AccountRefusal::Unavailable("accounts are off".into()));
        }
        Ok(())
    }

    async fn accounts(&self) -> Result<Vec<Account>, AccountRefusal> {
        Ok(self.rows.lock().unwrap().clone())
    }

    async fn token(
        &self,
        reference: &AccountReference,
        scopes: &[String],
    ) -> Result<AccessToken, AccountRefusal> {
        let rows = self.rows.lock().unwrap();
        let Some(row) = rows.iter().find(|a| a.key.as_str() == reference.key()) else {
            return Err(AccountRefusal::Missing(reference.target().into()));
        };
        let missing: Vec<String> = scopes
            .iter()
            .filter(|s| !row.scopes.contains(s))
            .cloned()
            .collect();
        if !missing.is_empty() {
            return Err(AccountRefusal::MissingScopes {
                target: reference.target().into(),
                scopes: missing,
            });
        }
        Ok(AccessToken {
            value: SecretText::new(TOKEN),
            expires_at: Some(Timestamp(9)),
        })
    }

    async fn rejected(&self, reference: &AccountReference, sent: &SecretText) {
        let seen = (reference.target().to_owned(), sent.expose().to_owned());
        self.rejected.lock().unwrap().push(seen);
    }
}

struct Setup {
    host: Host,
    accounts: Arc<Accounts>,
    desk: Arc<GrantDesk>,
    callers: Callers,
    logged: Arc<Mutex<Vec<Activity>>>,
    _dir: tempfile::TempDir,
}

/// The plugin `mail` added to `dev`, its manifest requesting `account:google` with
/// `gmail.readonly`, granted `google/me@gmail.com` with it and blocked from
/// `google/work@x.com`.
fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("plugins/mail");
    std::fs::create_dir_all(&folder).unwrap();
    let manifest = json!({ "id": "mail", "name": "Mail", "version": "1.0.0", "api": 1,
        "permissions": [{ "item": "account:google", "scopes": ["gmail.readonly"],
                          "why": "Reads your mail" }] });
    std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
    let (catalog, warnings) = Catalog::load(&[dir.path().join("plugins")]);
    assert!(warnings.is_empty(), "{warnings:?}");
    let host = Host::with_timeouts(
        catalog,
        Arc::new(RecordingSink::default()),
        "0.0.0-test",
        Timeouts::default(),
    );
    let mut grant = PluginGrant::of(&host.found().valid[0], Timestamp(0));
    let me = Item::parse("account:google/me@gmail.com").unwrap();
    grant
        .grant_account(me, vec!["gmail.readonly".into()], GrantOrigin::Person)
        .unwrap();
    grant.block_item(Item::parse("account:google/work@x.com").unwrap());
    host.set_added(&ws(), vec![grant]);
    let accounts = Arc::new(Accounts::default());
    *accounts.rows.lock().unwrap() = vec![
        account(1, "me@gmail.com", &["gmail.readonly"]),
        account(2, "work@x.com", &["gmail.readonly"]),
    ];
    host.set_accounts(accounts.clone());
    let desk = Arc::new(GrantDesk::default());
    host.set_grant_desk(desk.clone());
    Setup {
        host,
        accounts,
        desk,
        callers: Callers::default(),
        logged: Arc::default(),
        _dir: dir,
    }
}

impl Setup {
    fn access(&self, native: bool) -> AccountAccess {
        let logged = self.logged.clone();
        let log: LogActivity = Arc::new(move |a| logged.lock().unwrap().push(a));
        let plugin = PluginId::parse("mail").unwrap();
        self.host
            .inner
            .account_access(&ws(), &plugin, &self.callers, native.then_some(log))
    }
}

async fn ask(access: &AccountAccess, method: &str, params: Value) -> Answer {
    answer(access.clone(), method.into(), params).await
}

fn code_of(answer: &Answer) -> String {
    match answer {
        Err((REFUSED, words)) => papote_core::plugin::accounts::refusal_code(words)
            .unwrap_or_else(|| panic!("no code: {words}"))
            .to_owned(),
        other => panic!("not refused: {other:?}"),
    }
}

#[tokio::test]
async fn a_runner_gets_the_token_only_for_a_granted_account_sent_to_its_api_host() {
    let s = setup();
    let runner = s.access(false);
    let token = |account: &str, host: Option<&str>| json!({ "account": account, "host": host });
    let got = ask(
        &runner,
        ACCOUNT_TOKEN,
        token("google/me@gmail.com", Some("gmail.googleapis.com")),
    )
    .await
    .unwrap();
    assert_eq!(got["token"], TOKEN);
    assert_eq!(got["expiresAt"], 9);
    for (params, code) in [
        // The host is checked again here, whatever the runner checked.
        (
            token("google/me@gmail.com", Some("evil.example")),
            "host-not-allowed",
        ),
        (token("google/me@gmail.com", None), "host-not-allowed"),
        (
            token("google/me@gmail.com", Some("graph.microsoft.com")),
            "host-not-allowed",
        ),
        // Not granted, or blocked by the person.
        (
            token("google/other@gmail.com", Some("gmail.googleapis.com")),
            "account-not-granted",
        ),
        (
            token("google/work@x.com", Some("gmail.googleapis.com")),
            "account-not-granted",
        ),
        (
            token("google", Some("gmail.googleapis.com")),
            "account-missing",
        ),
    ] {
        let refused = ask(&runner, ACCOUNT_TOKEN, params.clone()).await;
        assert_eq!(code_of(&refused), code, "{params}");
    }
    // The account lacks a scope the grant records: the person reconnects it.
    s.accounts.rows.lock().unwrap()[0].scopes.clear();
    let lacking = ask(
        &runner,
        ACCOUNT_TOKEN,
        token("google/me@gmail.com", Some("gmail.googleapis.com")),
    )
    .await;
    assert_eq!(code_of(&lacking), "missing-scopes: gmail.readonly");
    // Signed out: missing.
    s.accounts.rows.lock().unwrap().clear();
    let gone = ask(
        &runner,
        ACCOUNT_TOKEN,
        token("google/me@gmail.com", Some("gmail.googleapis.com")),
    )
    .await;
    assert_eq!(code_of(&gone), "account-missing");
    assert!(
        s.logged.lock().unwrap().is_empty(),
        "a runner logs its own requests"
    );
}

#[tokio::test]
async fn a_401_marks_the_token_served_to_this_process_stale() {
    let s = setup();
    let runner = s.access(false);
    let me = json!({ "account": "google/me@gmail.com" });
    // Nothing served yet: nothing to mark.
    ask(&runner, ACCOUNT_REJECTED, me.clone()).await.unwrap();
    assert!(s.accounts.rejected.lock().unwrap().is_empty());
    let params = json!({ "account": "google/me@gmail.com", "host": "gmail.googleapis.com" });
    ask(&runner, ACCOUNT_TOKEN, params).await.unwrap();
    ask(&runner, ACCOUNT_REJECTED, me).await.unwrap();
    assert_eq!(
        *s.accounts.rejected.lock().unwrap(),
        [("google/me@gmail.com".to_owned(), TOKEN.to_owned())]
    );
    // A native backend holds its token: it reports nothing this way.
    let native = s.access(true);
    let refused = ask(
        &native,
        ACCOUNT_REJECTED,
        json!({ "account": "google/me@gmail.com" }),
    )
    .await;
    assert!(matches!(refused, Err((NO_METHOD, _))));
}

#[tokio::test]
async fn only_the_granted_accounts_are_listed() {
    let s = setup();
    let listed = ask(&s.access(false), ACCOUNT_LIST, json!({}))
        .await
        .unwrap();
    assert_eq!(
        listed,
        json!({ "accounts": [{ "account": "google/me@gmail.com", "provider": "google",
            "label": "me@gmail.com (label)", "scopes": ["gmail.readonly"], "status": "ready" }] })
    );
    s.accounts.rows.lock().unwrap().clear();
    let gone = ask(&s.access(true), ACCOUNT_LIST, json!({})).await.unwrap();
    assert_eq!(gone["accounts"][0]["status"], "missing");
}

#[tokio::test]
async fn a_native_read_is_logged_without_its_token() {
    let s = setup();
    let native = s.access(true);
    let got = ask(
        &native,
        ACCOUNT_TOKEN,
        json!({ "account": "google/me@gmail.com" }),
    )
    .await
    .unwrap();
    assert_eq!(got["token"], TOKEN);
    let refused = ask(
        &native,
        ACCOUNT_TOKEN,
        json!({ "account": "google/work@x.com" }),
    )
    .await;
    assert_eq!(code_of(&refused), "account-not-granted");
    let logged = s.logged.lock().unwrap().clone();
    assert_eq!(logged.len(), 2, "one row per read");
    assert_eq!(logged[0].target, "account:google/me@gmail.com");
    assert_eq!(logged[0].outcome, ActivityOutcome::Allowed);
    assert_eq!(logged[1].outcome, ActivityOutcome::Refused);
    let shown = format!("{logged:?}");
    assert!(!shown.contains(TOKEN), "{shown}");
}

fn ensure(params: Value) -> Value {
    json!({ "serving": SERVING, "params": params })
}

#[tokio::test]
async fn ensure_answers_a_granted_account_and_refuses_what_the_manifest_does_not_ask() {
    let s = setup();
    let runner = s.access(false);
    let got = ask(
        &runner,
        ACCOUNT_ENSURE,
        ensure(json!({ "provider": "google",
        "scopes": ["gmail.readonly"] })),
    )
    .await
    .unwrap();
    assert_eq!(got, json!({ "account": "google/me@gmail.com" }));
    for params in [
        json!({ "provider": "google", "scopes": ["gmail.send"] }),
        json!({ "provider": "microsoft" }),
        json!({ "provider": "github" }),
        json!({ "provider": "google", "extra": 1 }),
    ] {
        let refused = ask(&runner, ACCOUNT_ENSURE, ensure(params.clone())).await;
        assert!(
            matches!(refused, Err((INVALID_PARAMS, _))),
            "{params}: {refused:?}"
        );
    }
    // The person blocked this one: no card.
    let blocked = ask(
        &runner,
        ACCOUNT_ENSURE,
        ensure(json!({ "provider": "google",
        "account": "work@x.com" })),
    )
    .await;
    assert_eq!(code_of(&blocked), "account-not-granted");
}

#[tokio::test]
async fn ensure_asks_through_the_desk_only_during_an_agents_tool_call() {
    let s = setup();
    s.accounts
        .rows
        .lock()
        .unwrap()
        .push(account(3, "new@gmail.com", &["gmail.readonly"]));
    let runner = s.access(false);
    let new = json!({ "provider": "google", "account": "new@gmail.com" });
    // No caller: refused, nobody asked.
    let alone = ask(&runner, ACCOUNT_ENSURE, ensure(new.clone())).await;
    assert_eq!(code_of(&alone), "account-not-granted");
    let conversation = ConversationId::parse("c_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
    let _call = s
        .callers
        .enter(SERVING, Caller::Tool(conversation.clone(), None));
    let plugin = PluginId::parse("mail").unwrap();
    let pump = s.desk.pump(&conversation, &plugin);
    let asking = tokio::spawn({
        let runner = runner.clone();
        async move { ask(&runner, ACCOUNT_ENSURE, ensure(new)).await }
    });
    let question = pump.next().await;
    assert_eq!(question.ask.act.to_string(), "account:google/new@gmail.com");
    assert!(s.callers.is_held(SERVING), "the call's clock stops");
    question.answer(GrantAnswer::Granted);
    assert_eq!(
        asking.await.unwrap().unwrap(),
        json!({ "account": "google/new@gmail.com" })
    );
    // Several connected and none named: the plugin is told to name one, no account named.
    let several = ask(
        &runner,
        ACCOUNT_ENSURE,
        ensure(json!({ "provider": "google",
        "scopes": [] })),
    )
    .await;
    assert!(
        several.is_ok(),
        "the granted one answers first: {several:?}"
    );
}

#[tokio::test]
async fn none_or_several_connected_are_one_refusal_that_tells_nothing() {
    let s = setup();
    // A grant without any account: the provider's connected ones decide.
    let empty = PluginGrant::of(&s.host.found().valid[0], Timestamp(0));
    s.host.set_added(&ws(), vec![empty]);
    let runner = s.access(false);
    let unnamed = || ensure(json!({ "provider": "google" }));
    let several = ask(&runner, ACCOUNT_ENSURE, unnamed()).await;
    s.accounts.rows.lock().unwrap().clear();
    let none = ask(&runner, ACCOUNT_ENSURE, unnamed()).await;
    assert_eq!(code_of(&none), "account-not-granted");
    assert_eq!(none, several, "the same words: how many is not told");
    let Err((_, words)) = none else {
        unreachable!()
    };
    assert!(!words.contains("@"), "no account named: {words}");
}

#[tokio::test]
async fn a_host_the_person_blocked_gets_no_token() {
    let s = setup();
    let mut grant = PluginGrant::of(&s.host.found().valid[0], Timestamp(0));
    let me = Item::parse("account:google/me@gmail.com").unwrap();
    grant
        .grant_account(me, vec!["gmail.readonly".into()], GrantOrigin::Person)
        .unwrap();
    grant.block_item(Item::parse("network:https://gmail.googleapis.com").unwrap());
    s.host.set_added(&ws(), vec![grant]);
    let runner = s.access(false);
    let token = |host: &str| json!({ "account": "google/me@gmail.com", "host": host });
    let blocked = ask(&runner, ACCOUNT_TOKEN, token("gmail.googleapis.com")).await;
    assert_eq!(code_of(&blocked), "host-not-allowed");
    let Err((_, words)) = &blocked else {
        unreachable!()
    };
    assert!(words.contains("blocked"), "{words}");
    // Another of the provider's hosts, not blocked, still gets it.
    let other = ask(&runner, ACCOUNT_TOKEN, token("www.googleapis.com"))
        .await
        .unwrap();
    assert_eq!(other["token"], TOKEN);
}

#[tokio::test]
async fn accounts_turned_off_answer_every_request_unavailable() {
    let s = setup();
    s.accounts.off.store(true, Ordering::SeqCst);
    let runner = s.access(false);
    for (method, params) in [
        (
            ACCOUNT_TOKEN,
            json!({ "account": "google/me@gmail.com", "host": "gmail.googleapis.com" }),
        ),
        (ACCOUNT_LIST, json!({})),
        (
            ACCOUNT_ENSURE,
            ensure(json!({ "provider": "google", "scopes": ["gmail.readonly"] })),
        ),
        (
            ACCOUNT_REJECTED,
            json!({ "account": "google/me@gmail.com" }),
        ),
    ] {
        let refused = ask(&runner, method, params).await;
        assert_eq!(code_of(&refused), "unavailable", "{method}");
    }
    s.accounts.off.store(false, Ordering::SeqCst);
    assert!(ask(&runner, ACCOUNT_LIST, json!({})).await.is_ok());
}
