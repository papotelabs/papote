//! An OAuth link's tokens the store saved but could not flush
//! ([`MemorySecretStore::set_unsure`]): a sign-in and a renewal go on as after a success, the
//! tokens kept used, and the doubt goes to the log.

use super::oauth_world::*;
use super::*;
use papote_core::fakes::{FakeClock, RecordingSink};
use papote_core::link::oauth::{read_tokens, save_tokens};
use papote_core::plugin::fake::FakePlugins;
use papote_core::secret_store::fake::MemorySecretStore;
use papote_core::secret_store::service::SecretService;

const REDIRECT: &str = "http://127.0.0.1:5999/callback";

/// The client of the OAuth tests over the real secret service, into `store`.
fn client_over(store: Arc<MemorySecretStore>) -> (HttpMcpClient, Arc<SecretService>) {
    let secrets = Arc::new(SecretService::new(
        store,
        Arc::new(FakePlugins::default()),
        Arc::new(RecordingSink::default()),
        Arc::new(FakeClock::default()),
    ));
    let client = HttpMcpClient::for_oauth_tests(limits(), secrets.clone());
    (client, secrets)
}

#[tokio::test]
async fn a_sign_in_saved_but_unsure_keeps_its_tokens_and_ends_signed_in() {
    let server = World::default().start().await;
    let store = Arc::new(MemorySecretStore::new(true));
    let (client, secrets) = client_over(store.clone());
    let link = oauth_link(&server);
    let challenge = challenge_of(&client, &link).await;
    let request = client
        .begin_sign_in(&link, &challenge, REDIRECT)
        .await
        .unwrap();
    store.set_unsure(true);
    let base = format!("http://127.0.0.1:{}", server.port);
    let query = format!("code=c-1&state={}&iss={base}", request.state);
    let finished = client.finish_sign_in(&link, &request, &query).await;
    // Compared, never printed: a token or the flow's error is not formatted into the output.
    assert!(finished.is_ok(), "the sign-in ends signed in");
    let kept = read_tokens(secrets.as_ref(), &link.id).await.unwrap();
    let kept = kept.is_some_and(|t| t.access_token.expose() == "at-1");
    assert!(kept, "its tokens are kept");
}

#[tokio::test]
async fn a_renewal_saved_but_unsure_is_used() {
    let world = World {
        mcp: Arc::new(|s| accept_token(s, "at-2")),
        token: Arc::new(|_| tokens("at-2", Some("rt-2"), Some(3600))),
        ..World::default()
    };
    let server = world.start().await;
    let store = Arc::new(MemorySecretStore::new(true));
    let (client, secrets) = client_over(store.clone());
    let link = oauth_link(&server);
    // Already expired: the renewal is the only way to a token.
    let old = tokens_of(&link, &server, "at-1", Some("rt-1"), Some(-1_000));
    save_tokens(secrets.as_ref(), &link.id, &old).await.unwrap();
    store.set_unsure(true);
    let listed = list(&client, &link).await;
    // Compared, never printed: a token or the flow's error is not formatted into the output.
    assert!(listed.is_ok(), "the renewed token is used");
    let last = server.seen().pop().unwrap();
    let sent = last.header("authorization") == Some("Bearer at-2");
    assert!(sent, "the call carries the renewed token");
    let kept = read_tokens(secrets.as_ref(), &link.id).await.unwrap();
    let kept = kept.is_some_and(|t| t.refresh_token.is_some_and(|r| r.expose() == "rt-2"));
    assert!(kept, "the rotated refresh token is kept");
}
