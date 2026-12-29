use super::*;
use crate::fakes::block_on;
use crate::link::fake_sign_in::{FAKE_ADDRESS, FAKE_STATE};
use crate::link::id::LinkSecret;
use crate::link::record::LinkAuth;
use crate::link::secrets::{LinkSecrets, NOT_SIGNED_IN};
use crate::link::test_world::{World, draft, id, world};
use crate::secret_store::SecretText;

/// `acme`, an OAuth link saved by **Add** (not signed in yet), whose server lists `search`.
fn oauth_world() -> World {
    let w = world();
    w.serve(&["search"]);
    // The draft's client has no token to send: the real one answers before any request.
    w.draft_client.set_probe(
        &id("acme"),
        Err(LinkError::NeedsSignIn(NOT_SIGNED_IN.into())),
    );
    block_on(w.admin.add(&draft(LinkAuth::OAuth, None), &[], Some(&w.ws))).unwrap();
    w
}

fn saved(w: &World) -> Link {
    w.store.saved(&id("acme")).unwrap()
}

fn needs_sign_in(reason: &str) -> LinkStatus {
    LinkStatus::NeedsSignIn {
        reason: reason.into(),
    }
}

#[test]
fn an_oauth_draft_is_saved_without_tools_needing_sign_in() {
    let w = oauth_world();
    let link = saved(&w);
    assert_eq!(link.status, needs_sign_in(NOT_SIGNED_IN));
    assert!(link.tools.is_empty());
    assert_eq!(link.checked_at, None, "no server was reached");
    assert_eq!(
        block_on(w.store.on_in(&id("acme"))).unwrap(),
        std::slice::from_ref(&w.ws)
    );

    let w2 = world();
    w2.draft_client.set_probe(
        &id("acme"),
        Err(LinkError::NeedsSignIn(NOT_SIGNED_IN.into())),
    );
    let tools = ["search".to_owned()];
    let e = block_on(w2.admin.add(&draft(LinkAuth::OAuth, None), &tools, None)).unwrap_err();
    assert!(matches!(e, LinkError::InvalidField { .. }), "{e:?}");
    assert!(w2.store.saved(&id("acme")).is_none());
}

#[test]
fn a_sign_in_answers_at_once_and_the_browsers_return_connects_the_link() {
    let w = oauth_world();
    let address = block_on(w.admin.sign_in(&id("acme"))).unwrap();
    assert_eq!(address, FAKE_ADDRESS);
    let begun = w.oauth.begun();
    assert_eq!(begun.len(), 1);
    assert_eq!(begun[0].1, "http://127.0.0.1:50001/callback");
    // The state the session sent is given to the listener, which refuses any other.
    assert_eq!(
        w.oauth.redirect(0).unwrap().expected_state().as_deref(),
        Some(FAKE_STATE)
    );
    assert_eq!(
        saved(&w).status,
        needs_sign_in(NOT_SIGNED_IN),
        "unchanged while waiting"
    );

    w.oauth.redirect(0).unwrap().come_back("code=c&state=s");
    w.run_spawned();
    assert_eq!(w.oauth.finished(), ["code=c&state=s"]);
    assert_eq!(w.oauth.told(), [Ok(())]);
    let link = saved(&w);
    assert_eq!(link.status, LinkStatus::Connected);
    assert!(link.checked_at.is_some());
    let search = &link.tools[0];
    assert_eq!(search.name, "search");
    assert!(
        !search.on && !search.approved,
        "a new tool waits for the person"
    );
}

#[test]
fn a_failed_or_timed_out_sign_in_leaves_its_words_on_the_link() {
    let w = oauth_world();
    w.oauth.fail_finish(LinkError::Failed(
        "the sign-in was cancelled in the browser".into(),
    ));
    block_on(w.admin.sign_in(&id("acme"))).unwrap();
    w.oauth
        .redirect(0)
        .unwrap()
        .come_back("error=access_denied&state=s");
    w.run_spawned();
    let words = "the sign-in was cancelled in the browser";
    assert_eq!(saved(&w).status, needs_sign_in(words));
    assert_eq!(w.oauth.told(), [Err(words.to_owned())]);
    assert!(saved(&w).checked_at.is_some());

    block_on(w.admin.sign_in(&id("acme"))).unwrap();
    w.oauth.redirect(1).unwrap().end(SignInEnd::TimedOut);
    w.run_spawned();
    assert_eq!(saved(&w).status, needs_sign_in(TIMED_OUT));
}

#[test]
fn cancel_closes_the_listener_and_says_so() {
    let w = oauth_world();
    block_on(w.admin.cancel_sign_in(&id("acme"))).unwrap();
    block_on(w.admin.sign_in(&id("acme"))).unwrap();
    block_on(w.admin.cancel_sign_in(&id("acme"))).unwrap();
    assert!(w.oauth.redirect(0).unwrap().cancelled());
    w.run_spawned();
    assert_eq!(saved(&w).status, needs_sign_in(CANCELLED));
    assert_eq!(
        block_on(w.admin.cancel_sign_in(&id("nope"))),
        Err(LinkError::NotFound(id("nope")))
    );
}

#[test]
fn a_second_sign_in_replaces_the_first_which_writes_nothing() {
    let w = oauth_world();
    block_on(w.admin.sign_in(&id("acme"))).unwrap();
    block_on(w.admin.sign_in(&id("acme"))).unwrap();
    assert!(w.oauth.redirect(0).unwrap().cancelled());
    assert!(!w.oauth.redirect(1).unwrap().cancelled());
    let before = w.published();
    // Only the first has ended: its wait writes nothing.
    let first = w.spawned.lock().unwrap().remove(0);
    block_on(first);
    assert_eq!(w.published(), before);
    assert_eq!(saved(&w).status, needs_sign_in(NOT_SIGNED_IN));
    w.oauth.redirect(1).unwrap().come_back("code=c&state=s");
    w.run_spawned();
    assert_eq!(saved(&w).status, LinkStatus::Connected);
}

#[test]
fn only_an_unlocked_oauth_link_signs_in() {
    let w = world();
    w.serve(&["search"]);
    let tools = ["search".to_owned()];
    block_on(
        w.admin
            .add(&draft(LinkAuth::Bearer, Some("tok-123456")), &tools, None),
    )
    .unwrap();
    let e = block_on(w.admin.sign_in(&id("acme"))).unwrap_err();
    assert!(matches!(e, LinkError::Invalid(_)), "{e:?}");
    assert_eq!(
        block_on(w.admin.sign_in(&id("nope"))),
        Err(LinkError::NotFound(id("nope")))
    );

    let w = oauth_world();
    w.secrets.set_locked(true);
    assert_eq!(
        block_on(w.admin.sign_in(&id("acme"))),
        Err(LinkError::SecretStoreLocked)
    );
    assert_eq!(w.oauth.listened(), 0, "no listener for nothing");
}

#[test]
fn a_flow_that_cannot_begin_closes_its_listener() {
    let w = oauth_world();
    let words = "this server needs a client id: ask its owner for one";
    w.oauth.set_begin(Err(LinkError::Failed(words.into())));
    assert_eq!(
        block_on(w.admin.sign_in(&id("acme"))),
        Err(LinkError::Failed(words.into()))
    );
    assert!(w.oauth.redirect(0).unwrap().cancelled());
    assert!(w.spawned.lock().unwrap().is_empty());

    w.oauth.set_begin(Ok(None));
    let probed = w.client.probed().len();
    assert_eq!(
        block_on(w.admin.sign_in(&id("acme"))),
        Err(LinkError::Failed(NOT_NEEDED.into()))
    );
    assert!(w.oauth.redirect(1).unwrap().cancelled());
    assert_eq!(w.client.probed().len(), probed + 1, "read again");

    w.oauth.fail_listen(LinkError::Failed("no port".into()));
    assert!(block_on(w.admin.sign_in(&id("acme"))).is_err());
}

#[test]
fn removing_the_link_or_changing_its_client_ends_the_sign_in_silently() {
    let w = oauth_world();
    block_on(w.admin.sign_in(&id("acme"))).unwrap();
    block_on(w.admin.remove(&id("acme"))).unwrap();
    assert!(w.oauth.redirect(0).unwrap().cancelled());
    w.run_spawned();
    assert!(w.store.saved(&id("acme")).is_none(), "not brought back");

    let w = oauth_world();
    let blob = SecretText::new("{\"accessToken\":\"x\"}");
    block_on(w.secrets.put(&id("acme"), LinkSecret::OAuth, Some(&blob))).unwrap();
    block_on(w.admin.sign_in(&id("acme"))).unwrap();
    let mut changed = draft(LinkAuth::OAuth, None);
    changed.client_id = Some("papote-typed".into());
    let view = block_on(w.admin.update(&changed)).unwrap();
    assert_eq!(view.link.client_id.as_deref(), Some("papote-typed"));
    assert!(w.oauth.redirect(0).unwrap().cancelled());
    assert_eq!(
        w.stored(LinkSecret::OAuth),
        None,
        "tokens of another client"
    );
    w.run_spawned();
    assert_ne!(saved(&w).status, needs_sign_in(CANCELLED));

    // A new name keeps the tokens.
    block_on(w.secrets.put(&id("acme"), LinkSecret::OAuth, Some(&blob))).unwrap();
    changed.name = "Acme 2".into();
    block_on(w.admin.update(&changed)).unwrap();
    assert!(w.stored(LinkSecret::OAuth).is_some());
    changed.url = "https://mcp.acme.example/v2".into();
    block_on(w.admin.update(&changed)).unwrap();
    assert_eq!(
        w.stored(LinkSecret::OAuth),
        None,
        "tokens of another resource"
    );
}
