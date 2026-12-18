//! The service as the plugin host reaches it: an account found by provider and key, the scopes
//! the plugin was granted checked against the account's, a token never wider than the grant
//! (narrowed, or refused while a provider that cannot narrow holds more), a 401 marking the
//! token stale, and a signed-out account missing.

use super::world::{World, tokens, world};
use crate::accounts::narrow::{beyond_grant, grant_scopes, narrowed_scopes};
use crate::accounts::{Account, AccountError, provider};
use crate::fakes::block_on;
use crate::plugin::accounts::{AccountReference, AccountRefusal, PluginAccountSource};
use std::sync::atomic::Ordering;

const HOUR: i64 = 3_600_000;
const READ: &str = "https://www.googleapis.com/auth/gmail.readonly";

fn google(w: &World) -> Account {
    w.own_client("google");
    let mut t = tokens(w, "at-old-123", Some("rt-old-123"), HOUR);
    t.scopes.push(READ.into());
    w.connect("google", &["gmail.readonly"], "sub-1", "Me@Gmail.com", t)
}

fn me() -> AccountReference {
    AccountReference::parse("account:google/me@gmail.com").unwrap()
}

fn scopes(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn a_plugin_gets_a_token_narrowed_to_its_grant_never_the_accounts() {
    let w = world();
    google(&w);
    let source: &dyn PluginAccountSource = w.service.as_ref();
    // Granted `email` only: the account's mail scope is not in its token.
    let email = block_on(source.token(&me(), &scopes(&["email"]))).unwrap();
    assert_eq!(email.value.expose(), "narrow-1");
    let mail = block_on(source.token(&me(), &scopes(&["gmail.readonly", "email"]))).unwrap();
    assert_eq!(mail.value.expose(), "narrow-2");
    assert_eq!(
        w.oauth.narrowed(),
        [scopes(&["email"]), scopes(&["email", READ])]
    );
    // Cached per scope set.
    let again = block_on(source.token(&me(), &scopes(&["email"]))).unwrap();
    assert_eq!(again, email);
    assert_eq!(w.oauth.narrowed().len(), 2);
    assert_eq!(
        w.oauth.refreshed(),
        0,
        "the account's own token is never renewed for it"
    );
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
fn a_narrowing_keeps_a_rotated_refresh_token_and_refuses_a_wider_answer() {
    let w = world();
    let account = google(&w);
    let source: &dyn PluginAccountSource = w.service.as_ref();
    let mut rotated = tokens(&w, "at-narrow-1", Some("rt-rotated-2"), HOUR);
    rotated.scopes = scopes(&["email"]);
    w.oauth.push_narrow(Ok(rotated));
    let token = block_on(source.token(&me(), &scopes(&["email"]))).unwrap();
    assert_eq!(token.value.expose(), "at-narrow-1");
    let blob = w.secrets.tokens(&account.id).unwrap();
    assert_eq!(
        blob.refresh_token.unwrap().expose(),
        "rt-rotated-2",
        "saved"
    );
    assert_eq!(
        blob.access_token.expose(),
        "at-old-123",
        "the account's own stays"
    );
    // A provider that answers more than asked: the token is not used.
    let mut wider = tokens(&w, "at-wide-3", Some("rt-rotated-2"), HOUR);
    wider.scopes = scopes(&["openid", READ]);
    w.oauth.push_narrow(Ok(wider));
    let refused = block_on(source.token(&me(), &scopes(&["openid"]))).unwrap_err();
    assert_eq!(refused.code(), "unavailable");
    assert!(refused.to_string().contains("gmail.readonly"), "{refused}");
    // The provider refusing the narrowing turns the account to needs sign-in, as a renewal.
    w.oauth
        .push_narrow(Err(AccountError::NeedsSignIn("invalid_grant".into())));
    let spent = block_on(source.token(&me(), &scopes(&["openid"]))).unwrap_err();
    assert_eq!(spent.code(), "needs-sign-in");
}

#[test]
fn a_meta_account_holding_more_than_the_grant_is_asked_again() {
    let w = world();
    w.own_client("meta");
    let mut t = tokens(&w, "at-meta-123", None, 30 * 24 * HOUR);
    t.scopes = scopes(&["public_profile", "email", "pages_show_list"]);
    w.connect("meta", &["pages_show_list"], "42", "me@example.com", t);
    let meta = AccountReference::parse("account:meta/me@example.com").unwrap();
    let source: &dyn PluginAccountSource = w.service.as_ref();
    // Granted less than the one token carries: refused, so the person is asked again.
    let refused = block_on(source.token(&meta, &scopes(&["public_profile", "email"])));
    assert_eq!(
        refused,
        Err(AccountRefusal::BeyondGrant {
            target: "meta/me@example.com".into(),
            scopes: scopes(&["pages_show_list"]),
        })
    );
    assert_eq!(refused.unwrap_err().code(), "account-not-granted");
    // The grant the card asks for is sized by the account's scopes, and is then served.
    let entry = provider("meta").unwrap();
    let account_scopes = scopes(&["public_profile", "email", "pages_show_list"]);
    let asked = grant_scopes(entry, &scopes(&["email"]), &account_scopes);
    assert_eq!(
        asked,
        scopes(&["email", "public_profile", "pages_show_list"])
    );
    assert!(beyond_grant(entry, &account_scopes, &asked).is_empty());
    let token = block_on(source.token(&meta, &asked)).unwrap();
    assert_eq!(token.value.expose(), "at-meta-123");
    assert!(w.oauth.narrowed().is_empty(), "Meta cannot narrow");
    // A provider that narrows asks nothing beyond what was asked.
    let google = provider("google").unwrap();
    let held = scopes(&["openid", "email", READ]);
    assert_eq!(
        grant_scopes(google, &scopes(&["email"]), &held),
        scopes(&["email"])
    );
    assert_eq!(
        narrowed_scopes(google, &[]),
        scopes(&["email", "openid", "profile"])
    );
}

#[test]
fn a_rejected_token_is_narrowed_again_at_most_once_per_interval() {
    let w = world();
    google(&w);
    let source: &dyn PluginAccountSource = w.service.as_ref();
    let first = block_on(source.token(&me(), &[])).unwrap();
    block_on(source.rejected(&me(), &first.value));
    let next = block_on(source.token(&me(), &[])).unwrap();
    assert_eq!(next.value.expose(), "narrow-2");
    // Rejected again at once: dropped, the token stays.
    block_on(source.rejected(&me(), &next.value));
    let same = block_on(source.token(&me(), &[])).unwrap();
    assert_eq!(same, next);
    assert_eq!(w.oauth.narrowed().len(), 2);
    w.clock.advance(30_000);
    block_on(source.rejected(&me(), &next.value));
    let third = block_on(source.token(&me(), &[])).unwrap();
    assert_eq!(third.value.expose(), "narrow-3");
}

#[test]
fn a_locked_store_or_a_sign_out_refuses_with_its_code() {
    let w = world();
    let account = google(&w);
    let source: &dyn PluginAccountSource = w.service.as_ref();
    let narrowed = block_on(source.token(&me(), &[])).unwrap();
    assert_eq!(narrowed.value.expose(), "narrow-1");
    // Locked: not even the narrowed token kept in memory is served.
    w.secrets.locked.store(true, Ordering::SeqCst);
    let locked = block_on(source.token(&me(), &[])).unwrap_err();
    assert_eq!(locked.code(), "store-locked");
    w.secrets.locked.store(false, Ordering::SeqCst);
    block_on(w.service.sign_out(&account.id, false)).unwrap();
    let gone = block_on(source.token(&me(), &[])).unwrap_err();
    assert_eq!(gone.code(), "account-missing");
}
