//! The service as the plugin host reaches it: an account found by provider and key, the scopes
//! the plugin was granted checked against the account's, a 401 marking the token stale, and a
//! signed-out account missing.

use super::world::{World, tokens, world};
use crate::accounts::Account;
use crate::fakes::block_on;
use crate::plugin::accounts::{AccountReference, AccountRefusal, PluginAccountSource};
use crate::secret_store::SecretText;
use std::sync::atomic::Ordering;

const HOUR: i64 = 3_600_000;

fn google(w: &World) -> Account {
    w.own_client("google");
    let mut t = tokens(w, "at-old-123", Some("rt-old-123"), HOUR);
    t.scopes
        .push("https://www.googleapis.com/auth/gmail.readonly".into());
    w.connect("google", &["gmail.readonly"], "sub-1", "Me@Gmail.com", t)
}

fn me() -> AccountReference {
    AccountReference::parse("account:google/me@gmail.com").unwrap()
}

fn scopes(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn a_granted_account_gives_its_token_when_it_has_the_granted_scopes() {
    let w = world();
    google(&w);
    let source: &dyn PluginAccountSource = w.service.as_ref();
    let token = block_on(source.token(&me(), &scopes(&["gmail.readonly", "email"]))).unwrap();
    assert_eq!(token.value.expose(), "at-old-123");
    let refused = block_on(source.token(&me(), &scopes(&["gmail.send", "gmail.readonly"])));
    assert_eq!(
        refused,
        Err(AccountRefusal::MissingScopes {
            target: "google/me@gmail.com".into(),
            scopes: scopes(&["gmail.send"]),
        })
    );
    let other = AccountReference::parse("account:google/other@gmail.com").unwrap();
    let missing = block_on(source.token(&other, &[])).unwrap_err();
    assert_eq!(missing.code(), "account-missing");
    assert_eq!(block_on(source.accounts()).unwrap().len(), 1);
}

#[test]
fn a_rejected_token_is_renewed_before_its_next_use() {
    let w = world();
    google(&w);
    let source: &dyn PluginAccountSource = w.service.as_ref();
    let first = block_on(source.token(&me(), &[])).unwrap();
    w.oauth
        .push_refresh(Ok(tokens(&w, "at-new-456", Some("rt-new-456"), HOUR)));
    block_on(source.rejected(&me(), &first.value));
    let next = block_on(source.token(&me(), &[])).unwrap();
    assert_eq!(next.value.expose(), "at-new-456");
    assert_eq!(w.oauth.refreshed(), 1);
    // A report of a token no longer in use renews nothing.
    block_on(source.rejected(&me(), &SecretText::new("at-old-123")));
    let again = block_on(source.token(&me(), &[])).unwrap();
    assert_eq!(again.value.expose(), "at-new-456");
    assert_eq!(w.oauth.refreshed(), 1);
}

#[test]
fn a_locked_store_or_a_sign_out_refuses_with_its_code() {
    let w = world();
    let account = google(&w);
    let source: &dyn PluginAccountSource = w.service.as_ref();
    w.secrets.locked.store(true, Ordering::SeqCst);
    w.service.forget_tokens();
    let locked = block_on(source.token(&me(), &[])).unwrap_err();
    assert_eq!(locked.code(), "store-locked");
    w.secrets.locked.store(false, Ordering::SeqCst);
    block_on(w.service.sign_out(&account.id, false)).unwrap();
    let gone = block_on(source.token(&me(), &[])).unwrap_err();
    assert_eq!(gone.code(), "account-missing");
}
