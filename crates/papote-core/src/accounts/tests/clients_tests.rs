//! The providers and the person's own clients: no client ships yet, so connecting needs the
//! person's own, and the words say where to enter it.

use super::world::{provider, tokens, world};
use crate::accounts::{AccountError, AccountSecret, AccountStatus, ConnectRequest, SecretChange};
use crate::fakes::block_on;
use crate::secret_store::SecretText;
use std::sync::atomic::Ordering;

fn request(id: &str) -> ConnectRequest {
    ConnectRequest {
        provider: provider(id),
        scopes: Vec::new(),
        account: None,
    }
}

#[test]
fn every_provider_needs_the_persons_own_client_until_one_ships() {
    let w = world();
    let states = block_on(w.service.providers()).unwrap();
    let ids: Vec<&str> = states.iter().map(|s| s.provider.id).collect();
    assert_eq!(ids, ["google", "microsoft", "meta"]);
    for s in &states {
        let words = s.needs_own_client.as_deref().unwrap();
        assert!(words.contains("does not ship its own"), "{words}");
        assert!(words.contains("Settings › Connected accounts"), "{words}");
    }
    assert!(
        states[0]
            .needs_own_client
            .as_deref()
            .unwrap()
            .contains("client secret")
    );
    assert!(
        !states[1]
            .needs_own_client
            .as_deref()
            .unwrap()
            .contains("secret")
    );
    let e = block_on(
        w.service
            .prepare_connect(&request("google"), "http://127.0.0.1:1/c"),
    );
    assert!(matches!(e, Err(AccountError::NeedsOwnClient(_))));
}

#[test]
fn an_own_client_without_the_secret_its_provider_wants_is_not_enough() {
    let w = world();
    let state = block_on(w.service.set_own_client(
        &provider("google"),
        " client-1 ",
        SecretChange::Keep,
    ))
    .unwrap();
    assert_eq!(state.own_client.as_ref().unwrap().client_id, "client-1");
    assert!(
        state
            .needs_own_client
            .unwrap()
            .contains("client secret of your own")
    );
    let e = block_on(
        w.service
            .prepare_connect(&request("google"), "http://127.0.0.1:1/c"),
    );
    assert!(matches!(e, Err(AccountError::NeedsOwnClient(_))));

    let state = block_on(w.service.set_own_client(
        &provider("google"),
        "client-1",
        SecretChange::Set(SecretText::new("client-secret-1")),
    ))
    .unwrap();
    assert_eq!(state.needs_own_client, None);
    let key = AccountSecret::ClientSecret(provider("google"));
    assert_eq!(w.secrets.peek(&key).unwrap().expose(), "client-secret-1");
    let (plan, _) = block_on(
        w.service
            .prepare_connect(&request("google"), "http://127.0.0.1:1/c"),
    )
    .unwrap();
    assert_eq!(plan.client.id, "client-1");
    assert!(
        !format!("{plan:?}").contains("client-secret-1"),
        "never printed"
    );

    let ms = block_on(w.service.set_own_client(
        &provider("microsoft"),
        "ms-client",
        SecretChange::Keep,
    ))
    .unwrap();
    assert_eq!(ms.needs_own_client, None, "a public client needs no secret");
}

#[test]
fn a_bad_client_id_or_a_locked_store_is_refused() {
    let w = world();
    for bad in ["", "a b", &"x".repeat(300)] {
        let e = block_on(
            w.service
                .set_own_client(&provider("google"), bad, SecretChange::Keep),
        );
        assert!(matches!(e, Err(AccountError::Invalid(_))), "{bad:?}");
    }
    let e = block_on(
        w.service
            .set_own_client(&provider("github"), "c", SecretChange::Keep),
    );
    assert!(matches!(e, Err(AccountError::UnknownProvider(_))));
    w.secrets.locked.store(true, Ordering::SeqCst);
    let e = block_on(w.service.set_own_client(
        &provider("google"),
        "client-1",
        SecretChange::Set(SecretText::new("s-123456")),
    ));
    assert_eq!(e.unwrap_err(), AccountError::Locked);
    let e = block_on(
        w.service
            .prepare_connect(&request("microsoft"), "http://127.0.0.1:1/c"),
    );
    assert_eq!(
        e.unwrap_err(),
        AccountError::Locked,
        "a sign-in is refused at once"
    );
}

#[test]
fn clearing_the_own_client_turns_its_accounts_to_needs_sign_in() {
    let w = world();
    w.own_client("google");
    let t = tokens(&w, "at-1234567", Some("rt-1234567"), 3_600_000);
    let id = w.connect("google", &[], "sub-1", "me@gmail.com", t).id;
    let state = block_on(w.service.clear_own_client(&provider("google"))).unwrap();
    assert!(state.own_client.is_none() && state.needs_own_client.is_some());
    let key = AccountSecret::ClientSecret(provider("google"));
    assert!(w.secrets.peek(&key).is_none());
    let row = block_on(w.service.account(&id)).unwrap();
    assert_eq!(row.status, AccountStatus::NeedsSignIn);
}
