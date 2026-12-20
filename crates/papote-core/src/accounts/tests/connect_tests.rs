//! A connect through the desk: the listener, the plan, the browser coming back, the account
//! saved (or not), one sign-in per provider.

use super::world::{World, identity, provider, tokens, world};
use crate::accounts::connect::CANCELLED;
use crate::accounts::fake::FAKE_CONNECT_ADDRESS;
use crate::accounts::{
    AccountError, AccountNews, AccountSecret, AccountStatus, ConnectDesk, ConnectRequest, Connected,
};
use crate::fakes::block_on;
use crate::ids::AccountId;
use crate::link::fake_sign_in::FakeOAuthSignIn;
use crate::oauth::{BoxedFuture, ClientRef, SignInEnd};
use std::sync::{Arc, Mutex};

struct Desk {
    w: World,
    listener: Arc<FakeOAuthSignIn>,
    desk: ConnectDesk,
    waits: Arc<Mutex<Vec<BoxedFuture<()>>>>,
}

fn desk() -> Desk {
    let w = world();
    let listener = Arc::new(FakeOAuthSignIn::default());
    let waits: Arc<Mutex<Vec<BoxedFuture<()>>>> = Arc::default();
    let kept = waits.clone();
    let desk = ConnectDesk::new(
        listener.clone(),
        w.oauth.clone(),
        w.service.clone(),
        Arc::new(move |f| kept.lock().unwrap_or_else(|p| p.into_inner()).push(f)),
    );
    Desk {
        w,
        listener,
        desk,
        waits,
    }
}

impl Desk {
    /// Runs the waits spawned so far.
    fn settle(&self) {
        let waits: Vec<_> = std::mem::take(&mut *self.waits.lock().unwrap());
        for wait in waits {
            block_on(wait);
        }
    }

    fn connect(&self, scopes: &[&str], account: Option<AccountId>) -> Result<String, AccountError> {
        block_on(self.desk.connect(ConnectRequest {
            provider: provider("google"),
            scopes: scopes.iter().map(|s| (*s).to_owned()).collect(),
            account,
        }))
    }

    fn come_back(&self, n: usize) {
        self.listener
            .redirect(n)
            .unwrap()
            .come_back("code=c-1&state=s");
        self.settle();
    }
}

fn granted(w: &World, scopes: &[&str]) -> Connected {
    let mut t = tokens(w, "at-1234567", Some("rt-1234567"), 3_600_000);
    t.scopes = scopes.iter().map(|s| (*s).to_owned()).collect();
    Connected {
        tokens: t,
        identity: identity("sub-1", "Me@Gmail.com"),
    }
}

const READ: &str = "https://www.googleapis.com/auth/gmail.readonly";
const SEND: &str = "https://www.googleapis.com/auth/gmail.send";

#[test]
fn without_a_client_nothing_is_left_open() {
    let d = desk();
    let e = d.connect(&[], None).unwrap_err();
    assert!(matches!(e, AccountError::NeedsOwnClient(_)), "{e}");
    assert!(d.listener.redirect(0).unwrap().cancelled());
    assert!(!d.desk.is_running(&provider("google")));
}

#[test]
fn a_connect_saves_the_account_under_its_verified_email() {
    let d = desk();
    d.w.own_client("google");
    let address = d.connect(&["gmail.readonly"], None).unwrap();
    assert_eq!(address, FAKE_CONNECT_ADDRESS);
    assert!(d.desk.is_running(&provider("google")));
    assert_eq!(d.desk.connecting(), [(provider("google"), None)]);
    let plan = &d.w.oauth.plans()[0];
    assert_eq!(plan.redirect_uri, "http://127.0.0.1:50001/callback");
    assert_eq!(plan.scopes, ["openid", "email", "profile", READ]);
    assert!(
        plan.extra
            .contains(&("access_type".into(), "offline".into()))
    );
    assert!(!plan.extra.iter().any(|(k, _)| k == "login_hint"));
    assert_eq!(
        plan.client.secret.as_ref().unwrap().expose(),
        "client-secret-1"
    );

    d.w.oauth.set_finish(Ok(granted(&d.w, &["openid", READ])));
    d.come_back(0);
    assert_eq!(d.listener.told(), [Ok(())]);
    let outcome = d.desk.last_outcome(&provider("google")).unwrap().unwrap();
    let account = outcome.account;
    assert_eq!(account.key.as_str(), "me@gmail.com");
    assert_eq!(account.label, "Me@Gmail.com");
    assert_eq!(account.status, AccountStatus::Ready);
    assert_eq!(account.target(), "google/me@gmail.com");
    let blob = d.w.secrets.tokens(&account.id).unwrap();
    assert_eq!(blob.subject.as_deref(), Some("sub-1"));
    assert_eq!(blob.client, Some(ClientRef::Own));
    let key = AccountSecret::Tokens(account.id.clone()).key().to_string();
    assert!(key.starts_with("secret:account/ac_") && key.ends_with(".oauth"));
    let row = block_on(d.w.service.account(&account.id)).unwrap();
    assert_eq!(row, account);
    assert!(d.w.news().contains(&AccountNews::ConnectEnded {
        provider: provider("google")
    }));
    assert!(!d.desk.is_running(&provider("google")));
}

#[test]
fn scopes_not_granted_are_named_and_a_second_connect_adds_no_copy() {
    let d = desk();
    d.w.own_client("google");
    d.connect(&["gmail.readonly", "gmail.send"], None).unwrap();
    d.w.oauth.set_finish(Ok(granted(&d.w, &["openid", READ])));
    d.come_back(0);
    let first = d.desk.last_outcome(&provider("google")).unwrap().unwrap();
    assert_eq!(first.missing, ["gmail.send"]);
    assert_eq!(first.account.status, AccountStatus::MissingScopes);
    assert_eq!(first.account.scopes_wanted, [SEND]);

    d.connect(&["gmail.send"], None).unwrap();
    d.w.oauth
        .set_finish(Ok(granted(&d.w, &["openid", READ, SEND])));
    d.come_back(1);
    let second = d.desk.last_outcome(&provider("google")).unwrap().unwrap();
    assert_eq!(
        second.account.id, first.account.id,
        "the same subject, the same account"
    );
    assert_eq!(second.account.status, AccountStatus::Ready);
    assert_eq!(block_on(d.w.service.accounts()).unwrap().len(), 1);
}

#[test]
fn a_reconnect_asks_the_union_and_hints_the_account() {
    let d = desk();
    d.w.own_client("google");
    let t = tokens(&d.w, "at-1234567", Some("rt-1234567"), 3_600_000);
    let mut account = d.w.connect("google", &[], "sub-1", "me@gmail.com", t);
    account.scopes = vec!["openid".into(), READ.into()];
    block_on(crate::accounts::AccountStore::put_account(
        d.w.store.as_ref(),
        &account,
    ))
    .unwrap();
    d.connect(&["gmail.send"], Some(account.id.clone()))
        .unwrap();
    let plan = &d.w.oauth.plans()[0];
    assert_eq!(plan.scopes, ["openid", "email", "profile", SEND, READ]);
    assert!(
        plan.extra
            .contains(&("login_hint".into(), "me@gmail.com".into()))
    );
    assert_eq!(
        d.desk.connecting(),
        [(provider("google"), Some(account.id))]
    );
}

#[test]
fn a_reconnect_as_someone_else_saves_nothing() {
    let d = desk();
    d.w.own_client("google");
    let t = tokens(&d.w, "at-1234567", Some("rt-1234567"), 3_600_000);
    let account = d.w.connect("google", &[], "sub-1", "me@gmail.com", t);
    d.connect(&[], Some(account.id.clone())).unwrap();
    let mut other = granted(&d.w, &["openid"]);
    other.identity = identity("sub-2", "other@gmail.com");
    other.tokens.access_token = crate::secret_store::SecretText::new("at-other-999");
    d.w.oauth.set_finish(Ok(other));
    d.come_back(0);
    let e = d
        .desk
        .last_outcome(&provider("google"))
        .unwrap()
        .unwrap_err();
    assert_eq!(
        e,
        AccountError::WrongAccount(
            "you signed in as other@gmail.com in the browser; Papote kept me@gmail.com as it was"
                .into()
        )
    );
    let blob = d.w.secrets.tokens(&account.id).unwrap();
    assert_eq!(blob.access_token.expose(), "at-1234567", "kept as it was");
    assert_eq!(block_on(d.w.service.accounts()).unwrap(), [account]);
    assert!(d.listener.told()[0].is_err());
}

#[test]
fn a_first_connect_that_fails_leaves_no_row_and_a_cancel_says_so() {
    let d = desk();
    d.w.own_client("google");
    d.connect(&[], None).unwrap();
    d.w.oauth.set_finish(Err(AccountError::Failed(
        "the token endpoint refused".into(),
    )));
    d.come_back(0);
    assert!(block_on(d.w.service.accounts()).unwrap().is_empty());
    assert_eq!(d.w.secrets.len(), 1, "only the client secret");

    d.connect(&[], None).unwrap();
    d.desk.cancel(&provider("google"));
    d.settle();
    let e = d
        .desk
        .last_outcome(&provider("google"))
        .unwrap()
        .unwrap_err();
    assert_eq!(e, AccountError::Failed(CANCELLED.into()));
}

#[test]
fn a_second_connect_replaces_the_first() {
    let d = desk();
    d.w.own_client("google");
    d.connect(&[], None).unwrap();
    d.connect(&[], None).unwrap();
    assert!(d.listener.redirect(0).unwrap().cancelled());
    assert!(d.desk.is_running(&provider("google")));
    d.listener.redirect(1).unwrap().end(SignInEnd::TimedOut);
    d.settle();
    // The replaced one ended *cancelled* and kept nothing: the outcome is the second's.
    let e = d
        .desk
        .last_outcome(&provider("google"))
        .unwrap()
        .unwrap_err();
    assert!(e.to_string().contains("5 minutes"), "{e}");
    assert!(!d.desk.is_running(&provider("google")));
}

#[test]
fn a_microsoft_address_is_the_key_but_the_subject_is_the_account() {
    let w = world();
    w.own_client("microsoft");
    let sign_in = |subject: &str, address: &str, account: Option<AccountId>| {
        let request = ConnectRequest {
            provider: provider("microsoft"),
            scopes: Vec::new(),
            account,
        };
        let callback = "http://127.0.0.1:5000/callback";
        let (_, pending) = block_on(w.service.prepare_connect(&request, callback)).unwrap();
        // As Graph's answer is read: the tenant sets the address, so it is never verified.
        let mut who = identity(subject, address);
        who.email_verified = false;
        let tokens = tokens(&w, "at-1234567", Some("rt-1234567"), 3_600_000);
        let connected = Connected {
            tokens,
            identity: who,
        };
        block_on(w.service.save_connected(&pending, connected))
    };
    let me = sign_in("oid-1", "Me@Contoso.com", None).unwrap().account;
    assert_eq!(
        me.key.as_str(),
        "me@contoso.com",
        "the address is the key shown"
    );
    // Another tenant's user claiming the same address is another account, keyed by its subject.
    let other = sign_in("oid-2", "me@contoso.com", None).unwrap().account;
    assert_ne!(other.id, me.id);
    assert_eq!(other.key.as_str(), "oid-2");
    // Reconnecting `me` signed in as that user is refused, whatever the address says.
    let e = sign_in("oid-2", "me@contoso.com", Some(me.id.clone())).unwrap_err();
    assert!(matches!(e, AccountError::WrongAccount(_)), "{e:?}");
    assert_eq!(
        block_on(w.service.account(&me.id)).unwrap().subject,
        "oid-1"
    );
    // The same subject, under a new address, is the same account and keeps its key.
    let again = sign_in("oid-1", "renamed@contoso.com", None)
        .unwrap()
        .account;
    assert_eq!((again.id, again.key), (me.id, me.key));
    assert_eq!(again.label, "renamed@contoso.com");
}
