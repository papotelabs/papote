//! A link's secret the store saved but could not flush
//! ([`MemorySecretStore::set_unsure`]): making, changing and removing a link go on to their end
//! as after a success, so nothing is left half made, and the doubt is not lost.

use super::id::LinkSecret;
use super::ports::LinkStore;
use super::record::LinkAuth;
use super::test_world::{World, draft, id, world_over};
use crate::fakes::block_on;
use crate::secret_store::fake::MemorySecretStore;
use crate::secret_store::{SecretKey, SecretStore};
use std::sync::Arc;

fn unsure_world() -> (World, Arc<MemorySecretStore>) {
    let store = Arc::new(MemorySecretStore::new(true));
    let w = world_over(store.clone());
    w.serve(&["search"]);
    (w, store)
}

/// `acme`'s `secret` as the store holds it.
fn stored(store: &MemorySecretStore, secret: LinkSecret) -> Option<String> {
    let key = SecretKey::link(&id("acme"), secret);
    let value = block_on(store.get(&key)).unwrap();
    value.map(|v| v.expose().to_owned())
}

/// `acme` with a bearer token and its tool on in `dev`, saved while the store was sure.
fn added(w: &World) {
    let d = draft(LinkAuth::Bearer, Some("tok-123456"));
    block_on(w.admin.add(&d, &["search".to_owned()], Some(&w.ws))).unwrap();
}

#[test]
fn a_link_made_with_an_unsure_secret_is_saved_whole() {
    let (w, store) = unsure_world();
    store.set_unsure(true);
    let d = draft(LinkAuth::Bearer, Some("tok-123456"));
    let made = block_on(w.admin.add(&d, &["search".to_owned()], Some(&w.ws)));
    let view = made.unwrap();
    assert_eq!(view.on, std::slice::from_ref(&w.ws), "turned on as asked");
    assert!(block_on(w.store.link(&id("acme"))).unwrap().is_some());
    let token = stored(&store, LinkSecret::Token);
    assert!(token.as_deref() == Some("tok-123456"), "the token is kept");
}

// The asserts compare and never print a secret or a flow's error (CodeQL `cleartext-logging`).

#[test]
fn a_link_changed_with_an_unsure_secret_is_saved_whole_and_says_so() {
    let (w, store) = unsure_world();
    added(&w);
    store.set_unsure(true);
    let mut d = draft(LinkAuth::Bearer, Some("tok-654321"));
    d.name = "Acme two".into();
    let changed = block_on(w.admin.update(&d));
    let link = block_on(w.store.link(&id("acme"))).unwrap().unwrap();
    assert_eq!(link.name, "Acme two", "the record follows");
    let token = stored(&store, LinkSecret::Token);
    assert!(
        token.as_deref() == Some("tok-654321"),
        "the new token is kept"
    );
    let unsure = matches!(&changed, Err(e) if e.was_saved());
    assert!(
        unsure,
        "the change is saved but not sure to survive a power cut"
    );
}

#[test]
fn a_link_removed_with_an_unsure_store_is_gone_whole_and_says_so() {
    let (w, store) = unsure_world();
    added(&w);
    store.set_unsure(true);
    let removed = block_on(w.admin.remove(&id("acme")));
    assert!(
        stored(&store, LinkSecret::Token).is_none(),
        "the token is gone"
    );
    assert!(block_on(w.store.link(&id("acme"))).unwrap().is_none());
    assert_eq!(w.client.ended(), [id("acme")], "its session ended");
    let unsure = matches!(&removed, Err(e) if e.was_saved());
    assert!(
        unsure,
        "the removal is saved but not sure to survive a power cut"
    );
}
