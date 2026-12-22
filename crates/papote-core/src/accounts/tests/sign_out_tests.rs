//! Sign-out: revoked when asked (best effort), the grants removed everywhere, then the tokens
//! and the row; refused while the store is locked.

use super::world::{World, provider, tokens, world};
use crate::accounts::{Account, AccountError, AccountNews};
use crate::fakes::block_on;
use std::sync::atomic::Ordering;

fn connected(w: &World, provider_id: &str) -> Account {
    w.own_client(provider_id);
    let t = tokens(w, "at-1234567", Some("rt-1234567"), 3_600_000);
    w.connect(provider_id, &[], "sub-1", "me@example.com", t)
}

#[test]
fn a_sign_out_revokes_removes_the_grants_the_tokens_and_the_row() {
    let w = world();
    let account = connected(&w, "google");
    block_on(w.service.access_token(&account.id)).unwrap();
    let out = block_on(w.service.sign_out(&account.id, true)).unwrap();
    assert!(out.revoked && out.words.is_none());
    assert_eq!(out.grants_removed, 2);
    assert_eq!(w.oauth.revoked(), 1);
    assert_eq!(
        w.grants.removed(),
        [(provider("google"), account.key.clone())]
    );
    assert!(w.secrets.tokens(&account.id).is_none());
    assert!(block_on(w.service.accounts()).unwrap().is_empty());
    let e = block_on(w.service.access_token(&account.id)).unwrap_err();
    assert_eq!(
        e.plugin_code(),
        Some("account-missing"),
        "the cache went too"
    );
    // The processes granted it are told before its grants go, then the topic once it is gone.
    let news = w.news();
    let leaving = AccountNews::SigningOut {
        account: account.id.clone(),
        target: account.target(),
    };
    let gone = AccountNews::Changed {
        account: account.id.clone(),
        target: account.target(),
        status: None,
    };
    let at = |n: &AccountNews| news.iter().position(|x| x == n);
    match (at(&leaving), at(&gone)) {
        (Some(first), Some(then)) => assert!(first < then, "{news:?}"),
        _ => panic!("both told: {news:?}"),
    }
}

#[test]
fn a_failed_revoke_keeps_nothing_and_says_so() {
    let w = world();
    let account = connected(&w, "google");
    w.oauth
        .fail_revoke(AccountError::Failed("cannot reach the server".into()));
    let out = block_on(w.service.sign_out(&account.id, true)).unwrap();
    assert!(!out.revoked);
    let words = out.words.unwrap();
    assert!(
        words.contains("removed from Papote all the same"),
        "{words}"
    );
    assert!(words.contains("myaccount.google.com"), "{words}");
    assert!(block_on(w.service.accounts()).unwrap().is_empty());
}

#[test]
fn microsoft_has_no_revoke_and_the_person_is_shown_where() {
    let w = world();
    let account = connected(&w, "microsoft");
    let out = block_on(w.service.sign_out(&account.id, true)).unwrap();
    assert!(!out.revoked);
    assert!(out.words.unwrap().contains("account.live.com"));
    assert_eq!(w.oauth.revoked(), 0);
    let kept = connected(&w, "google");
    let out = block_on(w.service.sign_out(&kept.id, false)).unwrap();
    assert_eq!((out.revoked, out.words), (false, None));
    assert_eq!(w.oauth.revoked(), 0, "no revoke unless asked");
}

#[test]
fn a_busy_workspace_fails_the_sign_out_before_anything_is_revoked() {
    let w = world();
    let account = connected(&w, "google");
    w.grants.busy.store(true, Ordering::SeqCst);
    let e = block_on(w.service.sign_out(&account.id, true));
    assert!(matches!(e, Err(AccountError::Failed(_))), "{e:?}");
    assert_eq!(w.oauth.revoked(), 0, "the token was not revoked");
    assert!(w.secrets.tokens(&account.id).is_some());
    assert_eq!(block_on(w.service.accounts()).unwrap().len(), 1);
    assert!(w.grants.removed().is_empty());
    assert!(
        !w.news()
            .iter()
            .any(|n| matches!(n, AccountNews::SigningOut { .. })),
        "nobody was told it was leaving"
    );
    w.grants.busy.store(false, Ordering::SeqCst);
    assert!(
        block_on(w.service.sign_out(&account.id, true))
            .unwrap()
            .revoked
    );
}

#[test]
fn a_locked_store_or_failing_grants_keep_the_account() {
    let w = world();
    let account = connected(&w, "google");
    w.secrets.locked.store(true, Ordering::SeqCst);
    let e = block_on(w.service.sign_out(&account.id, true));
    assert_eq!(e, Err(AccountError::Locked));
    w.secrets.locked.store(false, Ordering::SeqCst);
    w.grants.fail.store(true, Ordering::SeqCst);
    assert!(block_on(w.service.sign_out(&account.id, false)).is_err());
    assert_eq!(block_on(w.service.accounts()).unwrap().len(), 1);
    assert!(w.secrets.tokens(&account.id).is_some());
}
