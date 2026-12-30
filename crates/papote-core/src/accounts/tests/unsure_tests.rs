//! A token or client secret the store saved but could not flush
//! ([`MemorySecretStore::set_unsure`]): each flow goes on to its end as after a success, so
//! nothing is left half made, and the doubt is told to the person or logged, never "failed".

use super::world::{World, identity, provider, tokens, world_over};
use crate::accounts::{
    AccountError, AccountSecret, AccountStore, ConnectRequest, Connected, SecretChange,
};
use crate::fakes::block_on;
use crate::ids::AccountId;
use crate::oauth::OAuthTokens;
use crate::secret_store::fake::MemorySecretStore;
use crate::secret_store::{SecretStore, SecretText};
use crate::time::Timestamp;
use std::sync::Arc;

const HOUR: i64 = 3_600_000;

fn unsure_world() -> (World, Arc<MemorySecretStore>) {
    let store = Arc::new(MemorySecretStore::new(true));
    (world_over(store.clone()), store)
}

/// `id`'s tokens as the store holds them.
fn stored_tokens(store: &MemorySecretStore, id: &AccountId) -> Option<OAuthTokens> {
    let key = AccountSecret::Tokens(id.clone()).key();
    let blob = block_on(store.get(&key)).unwrap();
    blob.and_then(|b| OAuthTokens::from_secret(&b))
}

/// A Google account connected while the store was sure, its token expiring in `expires_in`.
fn connected(w: &World, expires_in: i64) -> AccountId {
    w.own_client("google");
    let t = tokens(w, "at-old-123", Some("rt-old-123"), expires_in);
    w.connect("google", &[], "sub-1", "me@gmail.com", t).id
}

#[test]
fn a_first_connect_saved_but_unsure_writes_its_row_and_says_so() {
    let (w, store) = unsure_world();
    w.own_client("google");
    store.set_unsure(true);
    let request = ConnectRequest {
        provider: provider("google"),
        scopes: Vec::new(),
        account: None,
    };
    let redirect = "http://127.0.0.1:5000/callback";
    let (_, pending) = block_on(w.service.prepare_connect(&request, redirect)).unwrap();
    let connected = Connected {
        tokens: tokens(&w, "at-new-123", Some("rt-new-123"), HOUR),
        identity: identity("sub-1", "me@gmail.com"),
    };
    // The asserts compare and never print a token, an outcome or a flow's error (CodeQL
    // `cleartext-logging`).
    let outcome = block_on(w.service.save_connected(&pending, connected)).unwrap();
    let id = outcome.account.id.clone();
    assert!(block_on(w.store.account(&id)).unwrap().is_some(), "the row");
    let kept = stored_tokens(&store, &id).unwrap();
    assert!(
        kept.access_token.expose() == "at-new-123",
        "the tokens are kept"
    );
    let doubt = outcome.unsure.is_some_and(|d| d.contains("power cut"));
    assert!(doubt, "the doubt is kept");
}

#[test]
fn a_sign_out_saved_but_unsure_removes_the_row_and_serves_no_token() {
    let (w, store) = unsure_world();
    let id = connected(&w, HOUR);
    block_on(w.service.access_token(&id)).unwrap();
    store.set_unsure(true);
    let out = block_on(w.service.sign_out(&id, false)).unwrap();
    assert!(
        !out.revoked && out.words.is_none(),
        "signed out, no refusal"
    );
    assert!(stored_tokens(&store, &id).is_none(), "the tokens are gone");
    assert!(block_on(w.store.account(&id)).unwrap().is_none(), "the row");
    let served = block_on(w.service.access_token(&id));
    assert!(
        matches!(served, Err(AccountError::NotFound(_))),
        "the cached token is no longer handed out"
    );
}

#[test]
fn a_renewal_saved_but_unsure_serves_the_new_token_and_updates_the_row() {
    let (w, store) = unsure_world();
    let id = connected(&w, 30_000);
    w.oauth
        .push_refresh(Ok(tokens(&w, "at-new-456", Some("rt-new-456"), HOUR)));
    store.set_unsure(true);
    let token = block_on(w.service.access_token(&id)).unwrap();
    assert!(
        token.value.expose() == "at-new-456",
        "the new token is served"
    );
    let row = block_on(w.store.account(&id)).unwrap().unwrap();
    let kept = stored_tokens(&store, &id).unwrap();
    let rotated = kept
        .refresh_token
        .is_some_and(|r| r.expose() == "rt-new-456");
    assert!(rotated, "the rotated refresh token is kept");
    assert_eq!(row.expires_at, kept.expires_at, "the row follows");
    assert!(row.expires_at > Some(Timestamp(row.connected_at.0 + HOUR / 2)));
    assert!(
        row.refreshed_at > Some(row.connected_at),
        "renewed after it was connected"
    );
}

#[test]
fn an_own_client_saved_but_unsure_is_written_and_said() {
    let (w, store) = unsure_world();
    store.set_unsure(true);
    let secret = SecretChange::Set(SecretText::new("client-secret-1"));
    let set = block_on(
        w.service
            .set_own_client(&provider("google"), "client-1", secret),
    );
    let clients = block_on(w.store.own_clients()).unwrap();
    assert!(
        clients
            .iter()
            .any(|c| c.client_id == "client-1" && c.has_secret),
        "the row is written"
    );
    let unsure = matches!(&set, Err(e) if e.was_saved());
    assert!(
        unsure,
        "the client is saved but not sure to survive a power cut"
    );

    let cleared = block_on(w.service.clear_own_client(&provider("google")));
    assert!(block_on(w.store.own_clients()).unwrap().is_empty());
    let unsure = matches!(&cleared, Err(e) if e.was_saved());
    assert!(
        unsure,
        "the client is cleared but not sure to survive a power cut"
    );
}
