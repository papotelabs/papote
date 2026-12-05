//! `papote.show_secret` over the secret store: **Show** and **Copy** read the value on the
//! press, the outcome records them, and a locked store answers "locked", never "not set".

use super::confirm_notify::{failure_of, result_of};
use super::housekeeping::{OneSecret, github_added};
use super::world;
use crate::card::{CardBody, CardOutcome};
use crate::engine::RevealError;
use crate::fakes::block_on;
use crate::plugin::added::Found;
use crate::plugin::manifest::parse;
use crate::secret_store::fake::MemorySecretStore;
use crate::secret_store::service::SecretService;
use crate::secret_store::{SecretStore, SecretText};
use crate::show_secret::{LOCKED, RevealAction, SecretOutcome};
use serde_json::json;
use std::sync::Arc;

#[test]
fn show_and_copy_hand_the_value_to_the_press_only_and_record_the_outcome() {
    let w = world();
    github_added(&w, &w.slug);
    let engine = w.restarted().with_secret_source(Arc::new(OneSecret));
    w.provider.push_tool_call(
        "toolu_1",
        "papote__show_secret",
        json!({ "label": "GitHub token", "secret": "secret:github/token" }),
    );
    w.provider.push_text("Shown.");
    let run = block_on(engine.send(&w.conv, "Show me the token.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    let card = w.cards().remove(0);
    assert!(matches!(card.body, CardBody::Secret(_)));

    let shown = block_on(engine.reveal_secret(&card.id, RevealAction::Show)).unwrap();
    assert_eq!(shown.value.expose(), "ghp_SECRETVALUE");
    assert_eq!(
        (shown.plugin.as_str(), shown.id.as_str()),
        ("github", "token")
    );
    let outcome = |w: &super::World| w.cards().remove(0).outcome;
    assert_eq!(
        outcome(&w),
        Some(CardOutcome::Secret(SecretOutcome {
            shown: true,
            copied: false
        }))
    );
    block_on(engine.reveal_secret(&card.id, RevealAction::Copy)).unwrap();
    assert_eq!(
        outcome(&w),
        Some(CardOutcome::Secret(SecretOutcome {
            shown: true,
            copied: true
        }))
    );
    // The value is in no card, message, model request or patch.
    let everything = format!(
        "{} {} {:?} {:?}",
        serde_json::to_string(&w.cards()).unwrap(),
        serde_json::to_string(&w.messages()).unwrap(),
        w.provider.requests(),
        w.sink.ops()
    );
    assert!(!everything.contains("SECRETVALUE"));

    // Once the plugin is removed, the press gives nothing.
    block_on(crate::store::Store::set_added_plugins(
        &*w.store,
        &w.slug,
        vec![],
    ))
    .unwrap();
    let gone = block_on(engine.reveal_secret(&card.id, RevealAction::Show));
    assert!(matches!(gone, Err(RevealError::Unavailable(_))), "{gone:?}");
}

#[test]
fn a_locked_store_is_locked_for_the_tool_and_the_press() {
    let w = world();
    github_added(&w, &w.slug);
    let manifest = json!({ "id": "github", "name": "GitHub", "version": "1.0.0", "api": 1,
        "permissions": { "secrets": [
            { "id": "token", "label": "Token", "description": "To call the API." } ] } });
    w.plugins.set_found(Found {
        valid: vec![parse(&manifest.to_string()).unwrap()],
        refused: Default::default(),
    });
    let store = Arc::new(MemorySecretStore::new(false));
    let password = SecretText::new("correct horse");
    block_on(store.set_password(None, &password)).unwrap();
    let service = Arc::new(SecretService::new(
        store.clone(),
        w.plugins.clone(),
        w.sink.clone(),
        w.clock.clone(),
    ));
    block_on(service.set("github", "token", &SecretText::new("ghp_SECRETVALUE"))).unwrap();
    let engine = w.restarted().with_secret_source(service.clone());

    // Shown while open, then locked: the press says locked.
    w.provider.push_tool_call(
        "toolu_1",
        "papote__show_secret",
        json!({ "label": "GitHub token", "secret": "secret:github/token" }),
    );
    w.provider.push_text("Shown.");
    let run = block_on(engine.send(&w.conv, "Show me the token.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    let card = w.cards().remove(0);
    block_on(service.lock()).unwrap();
    let locked = block_on(engine.reveal_secret(&card.id, RevealAction::Show));
    assert!(matches!(locked, Err(RevealError::Locked)), "{locked:?}");
    assert_eq!(w.cards().remove(0).outcome, None);

    // The tool, while locked: "locked", no card, and the person is told.
    w.provider.push_tool_call(
        "toolu_2",
        "papote__show_secret",
        json!({ "label": "GitHub token", "secret": "secret:github/token" }),
    );
    w.provider.push_text("Locked.");
    let run = block_on(engine.send(&w.conv, "Again.")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    assert_eq!(result_of(&w, "toolu_2"), (LOCKED.into(), true));
    // Marked for the shell, which offers Unlock without reading the words.
    assert_eq!(
        failure_of(&w, "toolu_2"),
        Some(crate::message::ToolFailure::SecretStoreLocked)
    );
    assert_eq!(failure_of(&w, "toolu_1"), None);
    assert_eq!(w.cards().len(), 1);
    let notices = w.sink.notices();
    assert_eq!(notices.len(), 1);
    assert!(notices[0].secret_store_locked);
}
