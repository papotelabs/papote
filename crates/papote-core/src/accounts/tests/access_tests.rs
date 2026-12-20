//! Reading a token: cached, renewed one at a time, a rotated refresh token saved first, the
//! statuses a refusal or an expiry leaves.

use super::world::{World, tokens, world};
use crate::accounts::access::{EXPIRED, NOT_SIGNED_IN};
use crate::accounts::{AccountError, AccountNews, AccountSecret, AccountStatus};
use crate::fakes::block_on;
use crate::ids::AccountId;
use crate::oauth::ClientRef;
use crate::secret_store::SecretText;
use std::sync::atomic::Ordering;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;

fn google(w: &World, expires_in: i64) -> AccountId {
    w.own_client("google");
    let mut t = tokens(w, "at-old-123", Some("rt-old-123"), expires_in);
    t.scopes
        .push("https://www.googleapis.com/auth/gmail.readonly".into());
    w.connect("google", &["gmail.readonly"], "sub-1", "Me@Gmail.com", t)
        .id
}

#[test]
fn a_fresh_token_is_served_from_memory_without_renewal() {
    let w = world();
    let id = google(&w, HOUR);
    let first = block_on(w.service.access_token(&id)).unwrap();
    assert_eq!(first.value.expose(), "at-old-123");
    let cached = block_on(w.service.access_token(&id)).unwrap();
    assert_eq!(cached, first, "from memory");
    // Locked before the Lock emptied the cache: the cache serves nothing either.
    w.secrets.locked.store(true, Ordering::SeqCst);
    let locked = block_on(w.service.access_token(&id));
    assert_eq!(locked, Err(AccountError::Locked), "Lock serves no token");
    w.secrets.locked.store(false, Ordering::SeqCst);
    let read_again = block_on(w.service.access_token(&id)).unwrap();
    assert_eq!(
        read_again, first,
        "read from the store, the cache was emptied"
    );
    assert_eq!(w.oauth.refreshed(), 0);
    assert!(!format!("{first:?}").contains("at-old-123"));
}

#[test]
fn a_read_under_way_when_the_store_is_locked_keeps_and_serves_nothing() {
    let w = world();
    let id = google(&w, 30_000);
    w.oauth
        .push_refresh(Ok(tokens(&w, "at-new-456", Some("rt-new-456"), HOUR)));
    // The renewal yields once, as a request does: the Lock lands while it is under way.
    let read = w.service.access_token(&id);
    let lock = async { w.service.forget_tokens() };
    let (read, ()) = block_on(futures_util::future::join(read, lock));
    assert_eq!(read, Err(AccountError::Locked), "not served");
    assert_eq!(w.oauth.refreshed(), 1);
    // Not kept either: with the store locked now, nothing is served from memory.
    w.secrets.locked.store(true, Ordering::SeqCst);
    assert_eq!(
        block_on(w.service.access_token(&id)),
        Err(AccountError::Locked)
    );
    // Unlocked again, the renewal saved before the Lock is read from the store.
    w.secrets.locked.store(false, Ordering::SeqCst);
    let token = block_on(w.service.access_token(&id)).unwrap();
    assert_eq!(token.value.expose(), "at-new-456");
}

#[test]
fn a_401_forces_one_renewal_per_account_per_interval() {
    let w = world();
    let id = google(&w, HOUR);
    let sent = block_on(w.service.access_token(&id)).unwrap().value;
    assert!(w.service.mark_rejected(&id, &sent));
    w.oauth
        .push_refresh(Ok(tokens(&w, "at-new-456", Some("rt-new-456"), HOUR)));
    let renewed = block_on(w.service.access_token(&id)).unwrap().value;
    assert_eq!(renewed.expose(), "at-new-456");
    // Rejected again at once: dropped, nothing renewed.
    assert!(!w.service.mark_rejected(&id, &renewed));
    let same = block_on(w.service.access_token(&id)).unwrap();
    assert_eq!(same.value, renewed);
    assert_eq!(w.oauth.refreshed(), 1);
    // Past the interval, a 401 counts again.
    w.clock.advance(30_000);
    assert!(w.service.mark_rejected(&id, &renewed));
    w.oauth
        .push_refresh(Ok(tokens(&w, "at-third-789", Some("rt-new-456"), HOUR)));
    let third = block_on(w.service.access_token(&id)).unwrap();
    assert_eq!(third.value.expose(), "at-third-789");
    assert_eq!(w.oauth.refreshed(), 2);
}

#[test]
fn a_token_near_its_expiry_is_renewed_and_a_rotated_refresh_token_is_kept() {
    let w = world();
    let id = google(&w, 30_000);
    w.oauth
        .push_refresh(Ok(tokens(&w, "at-new-456", Some("rt-new-456"), HOUR)));
    let token = block_on(w.service.access_token(&id)).unwrap();
    assert_eq!(token.value.expose(), "at-new-456");
    let saved = w.secrets.tokens(&id).unwrap();
    assert_eq!(saved.refresh_token.unwrap().expose(), "rt-new-456");
    let row = block_on(w.service.account(&id)).unwrap();
    assert_eq!(row.expires_at, token.expires_at);
    assert!(row.refreshed_at.is_some());
    let secrets = w.oauth.refresh_secrets();
    assert_eq!(secrets, [Some(SecretText::new("client-secret-1"))]);
}

#[test]
fn two_readers_share_one_renewal() {
    let w = world();
    let id = google(&w, 30_000);
    w.oauth
        .push_refresh(Ok(tokens(&w, "at-new-456", Some("rt-new-456"), HOUR)));
    let (a, b) = block_on(futures_util::future::join(
        w.service.access_token(&id),
        w.service.access_token(&id),
    ));
    assert_eq!(w.oauth.refreshed(), 1, "one renewal for both");
    assert_eq!(a.unwrap().value.expose(), "at-new-456");
    assert_eq!(b.unwrap().value.expose(), "at-new-456");
}

#[test]
fn a_refused_renewal_needs_sign_in_and_is_not_asked_again() {
    let w = world();
    let id = google(&w, 30_000);
    w.oauth.push_refresh(Err(AccountError::NeedsSignIn(
        "invalid_grant: sign in again".into(),
    )));
    let e = block_on(w.service.access_token(&id)).unwrap_err();
    assert_eq!(e.plugin_code(), Some("needs-sign-in"));
    let row = block_on(w.service.account(&id)).unwrap();
    assert_eq!(row.status, AccountStatus::NeedsSignIn);
    assert!(w.news().iter().any(|n| matches!(n, AccountNews::Changed {
        account,
        status: Some(AccountStatus::NeedsSignIn),
        ..
    } if *account == id)));
    assert!(block_on(w.service.access_token(&id)).is_err());
    assert_eq!(w.oauth.refreshed(), 1, "nothing retries in a loop");
}

#[test]
fn a_provider_out_of_reach_lets_a_valid_token_go_until_it_expires() {
    let w = world();
    let id = google(&w, 30_000);
    w.oauth
        .push_refresh(Err(AccountError::Unavailable("cannot reach".into())));
    let kept = block_on(w.service.access_token(&id)).unwrap();
    assert_eq!(kept.value.expose(), "at-old-123");
    w.service.forget_tokens();
    w.clock.advance(60_000);
    w.oauth
        .push_refresh(Err(AccountError::Unavailable("cannot reach".into())));
    let e = block_on(w.service.access_token(&id)).unwrap_err();
    assert_eq!(e.plugin_code(), Some("unavailable"));
    let row = block_on(w.service.account(&id)).unwrap();
    assert_eq!(row.status, AccountStatus::Ready, "unchanged");
}

#[test]
fn a_rejected_token_is_renewed_at_the_next_read() {
    let w = world();
    let id = google(&w, HOUR);
    let sent = block_on(w.service.access_token(&id)).unwrap().value;
    w.service.mark_rejected(&id, &sent);
    w.oauth
        .push_refresh(Ok(tokens(&w, "at-new-456", Some("rt-new-456"), HOUR)));
    let token = block_on(w.service.access_token(&id)).unwrap();
    assert_eq!(token.value.expose(), "at-new-456");
    let again = block_on(w.service.access_token(&id)).unwrap();
    assert_eq!(again.value.expose(), "at-new-456");
    assert_eq!(
        w.oauth.refreshed(),
        1,
        "the stale mark went with the old token"
    );
}

#[test]
fn a_rotated_token_that_cannot_be_saved_is_not_used() {
    let w = world();
    let id = google(&w, 30_000);
    w.oauth
        .push_refresh(Ok(tokens(&w, "at-new-456", Some("rt-new-456"), HOUR)));
    w.secrets.fail_puts.store(true, Ordering::SeqCst);
    let e = block_on(w.service.access_token(&id));
    assert_eq!(e, Err(AccountError::Locked));
    w.secrets.fail_puts.store(false, Ordering::SeqCst);
    let saved = w.secrets.tokens(&id).unwrap();
    assert_eq!(saved.access_token.expose(), "at-old-123");
}

#[test]
fn no_sign_in_left_or_none_to_renew_with_needs_sign_in() {
    let w = world();
    let id = google(&w, HOUR);
    block_on(w.secrets_put_none(&id));
    let e = block_on(w.service.access_token(&id)).unwrap_err();
    assert_eq!(e, AccountError::NeedsSignIn(NOT_SIGNED_IN.into()));

    let w = world();
    w.own_client("google");
    let t = tokens(&w, "at-old-123", None, 10_000);
    let id = w.connect("google", &[], "sub-1", "me@gmail.com", t).id;
    w.clock.advance(20_000);
    let e = block_on(w.service.access_token(&id)).unwrap_err();
    assert_eq!(e, AccountError::NeedsSignIn(EXPIRED.into()));
    assert_eq!(w.oauth.refreshed(), 0);
}

#[test]
fn a_cleared_client_secret_needs_sign_in_at_the_next_renewal() {
    let w = world();
    let id = google(&w, 30_000);
    let key = AccountSecret::ClientSecret(super::world::provider("google"));
    block_on(crate::accounts::AccountSecrets::put(
        w.secrets.as_ref(),
        &key,
        None,
    ))
    .unwrap();
    let e = block_on(w.service.access_token(&id)).unwrap_err();
    assert!(e.to_string().contains("client secret"), "{e}");
    assert_eq!(w.oauth.refreshed(), 0);
    let row = block_on(w.service.account(&id)).unwrap();
    assert_eq!(
        (row.status, row.client),
        (AccountStatus::NeedsSignIn, ClientRef::Own)
    );
}

#[test]
fn a_meta_token_is_never_renewed_and_says_when_it_expires() {
    let w = world();
    w.own_client("meta");
    let t = tokens(&w, "at-meta-123", None, 10 * DAY);
    let id = w.connect("meta", &[], "42", "me@example.com", t).id;
    let row = block_on(w.service.account(&id)).unwrap();
    assert_eq!(row.status, AccountStatus::Ready);
    w.clock.advance(4 * DAY);
    let row = block_on(w.service.account(&id)).unwrap();
    assert_eq!(row.status, AccountStatus::ExpiresSoon);
    assert!(row.status_words.unwrap().contains("6 days"));
    assert!(block_on(w.service.access_token(&id)).is_ok());
    w.service.forget_tokens();
    w.clock.advance(7 * DAY);
    let listed = block_on(w.service.accounts()).unwrap();
    assert_eq!(listed[0].status, AccountStatus::NeedsSignIn);
    let e = block_on(w.service.access_token(&id)).unwrap_err();
    assert_eq!(e, AccountError::NeedsSignIn(EXPIRED.into()));
    assert_eq!(w.oauth.refreshed(), 0);
}

#[test]
fn an_account_signed_out_is_missing() {
    let w = world();
    let ghost = AccountId::parse("ac_01JD3X9A2K0000000000000000").unwrap();
    let e = block_on(w.service.access_token(&ghost)).unwrap_err();
    assert_eq!(e.plugin_code(), Some("account-missing"));
}

impl World {
    async fn secrets_put_none(&self, id: &AccountId) {
        let key = AccountSecret::Tokens(id.clone());
        crate::accounts::AccountSecrets::put(self.secrets.as_ref(), &key, None)
            .await
            .unwrap();
        self.service.forget_tokens();
    }
}
