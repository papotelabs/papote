//! `papote.set_security_settings` over a secret store whose keys cannot be read: a removal
//! that was saved is reported as changed even when the read after it fails, and a failed read
//! is never taken as proof that a secret is unset (no "nothing to change", no step dropped).

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::CardAnswer;
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::plugin::added::Found;
use crate::plugin::manifest::parse;
use crate::secret_store::fake::MemorySecretStore;
use crate::secret_store::service::SecretService;
use crate::secret_store::{
    SecretKey, SecretStore, SecretStoreError, SecretStoreStatus, SecretText,
};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const SET: &str = "papote__set_security_settings";
const GET: &str = "papote__get_security_settings";

/// A store in memory whose key list fails with an I/O error: always (`broken`), or once a
/// value has been written (`after_put`). Values are read and written as usual.
struct Unlisted {
    inner: MemorySecretStore,
    broken: AtomicBool,
    after_put: bool,
}

impl Unlisted {
    fn new(after_put: bool) -> Self {
        Self {
            inner: MemorySecretStore::new(true),
            broken: AtomicBool::new(false),
            after_put,
        }
    }
}

#[async_trait]
impl SecretStore for Unlisted {
    async fn status(&self) -> SecretStoreStatus {
        self.inner.status().await
    }
    async fn get(&self, key: &SecretKey) -> Result<Option<SecretText>, SecretStoreError> {
        self.inner.get(key).await
    }
    async fn put(
        &self,
        key: &SecretKey,
        value: Option<&SecretText>,
    ) -> Result<(), SecretStoreError> {
        self.inner.put(key, value).await?;
        if self.after_put && value.is_none() {
            self.broken.store(true, Ordering::SeqCst);
        }
        Ok(())
    }
    async fn keys(&self) -> Result<Vec<SecretKey>, SecretStoreError> {
        if self.broken.load(Ordering::SeqCst) {
            return Err(SecretStoreError::Io("the disk went away".into()));
        }
        self.inner.keys().await
    }
    async fn unlock(&self, password: &SecretText) -> Result<(), SecretStoreError> {
        self.inner.unlock(password).await
    }
    async fn lock(&self) -> Result<(), SecretStoreError> {
        self.inner.lock().await
    }
    async fn set_password(
        &self,
        current: Option<&SecretText>,
        new: &SecretText,
    ) -> Result<(), SecretStoreError> {
        self.inner.set_password(current, new).await
    }
    async fn use_vault(&self, password: Option<&SecretText>) -> Result<(), SecretStoreError> {
        self.inner.use_vault(password).await
    }
}

/// A world on Only most important whose store holds GitHub's `token`, over `store`.
fn world_over(store: Arc<Unlisted>) -> (World, Arc<SecretService>) {
    let mut w = world();
    let manifest = json!({ "id": "github", "name": "GitHub", "version": "1.0.0", "api": 1,
        "permissions": { "secrets": [
            { "id": "token", "label": "Token", "description": "To call the API." } ] } });
    w.plugins.set_found(Found {
        valid: vec![parse(&manifest.to_string()).unwrap()],
        refused: Default::default(),
    });
    let secrets = Arc::new(SecretService::new(
        store,
        w.plugins.clone(),
        w.sink.clone(),
        w.clock.clone(),
    ));
    block_on(secrets.set("github", "token", &SecretText::new("ghp_SECRETVALUE"))).unwrap();
    w.engine = w.restarted().with_secret_names(secrets.clone());
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("important-only").unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    (w, secrets)
}

fn remove_token() -> Value {
    json!({ "secrets": { "remove": [ { "plugin": "github", "id": "token" } ] } })
}

/// Asks the agent to remove GitHub's token, then confirms the card and drives the turn on.
fn remove_confirmed(w: &World) {
    w.provider.push_tool_call("t1", SET, remove_token());
    w.provider.push_text("Removed.");
    let run = w.send("Drop my GitHub token.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice: ConfirmChoice::Confirm,
        reason: None,
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

#[test]
fn a_saved_removal_is_reported_changed_even_when_the_read_after_it_fails() {
    let store = Arc::new(Unlisted::new(true));
    let (w, _secrets) = world_over(store.clone());
    remove_confirmed(&w);

    // Saved: the value is gone, and the key list fails from now on.
    let key = SecretKey::plugin(&parse_id("github"), "token").unwrap();
    assert_eq!(block_on(store.inner.get(&key)).unwrap(), None);
    assert!(store.broken.load(Ordering::SeqCst));
    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with("Security settings changed, confirmed by the person. Secret"),
        "{text}"
    );
    assert!(!text.contains("not changed"), "{text}");
}

#[test]
fn a_removal_saved_but_not_flushed_is_reported_changed_with_the_doubt() {
    let store = Arc::new(Unlisted::new(false));
    let (w, _secrets) = world_over(store.clone());
    store.inner.set_unsure(true);
    remove_confirmed(&w);

    // Compared, never printed: the answer of a secrets change is not formatted into the output.
    let key = SecretKey::plugin(&parse_id("github"), "token").unwrap();
    assert!(
        block_on(store.inner.get(&key)).unwrap().is_none(),
        "removed"
    );
    let (text, is_error) = result_of(&w, "t1");
    assert!(!is_error, "the removal is no error");
    assert!(
        text.starts_with("Security settings changed, confirmed by the person. Secret"),
        "the removal is reported changed"
    );
    let doubt = text.contains("may not survive a power cut");
    assert!(doubt, "the doubt is told");
    assert!(!text.contains("not changed"), "never said unchanged");
    // Told as Settings tells it: the set before, then the removal.
    let told: Vec<bool> = w.plugins.secrets_changed().iter().map(|t| t.2).collect();
    assert_eq!(told, [true, false]);
}

#[test]
fn a_key_list_that_fails_is_no_proof_that_a_secret_is_unset() {
    let store = Arc::new(Unlisted::new(false));
    let (w, _secrets) = world_over(store.clone());
    store.broken.store(true, Ordering::SeqCst);
    w.provider.push_tool_call("t1", SET, remove_token());
    w.provider
        .push_tool_call("t2", GET, json!({ "sections": ["secrets"] }));
    w.provider.push_text("Cannot.");
    let run = w.send("Drop my GitHub token.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());

    // Refused with why, never "nothing to change"; the value stays.
    let (text, is_error) = result_of(&w, "t1");
    assert!(is_error, "{text}");
    assert_eq!(
        text,
        "which secrets hold a value cannot be read now (the secret store's file: the disk went \
         away): nothing is removed; try again once the secret store reads"
    );
    let key = SecretKey::plugin(&parse_id("github"), "token").unwrap();
    assert!(block_on(store.inner.get(&key)).unwrap().is_some());
    // The read says unknown, not unset.
    let read: Value = serde_json::from_str(&result_of(&w, "t2").0).unwrap();
    assert_eq!(
        read["secrets"]["plugins"][0]["secrets"][0]["set"],
        Value::Null
    );
    assert!(
        read["secrets"]["unread"]
            .as_str()
            .unwrap()
            .contains("the disk went away"),
        "{read}"
    );
}

fn parse_id(id: &str) -> crate::plugin::names::PluginId {
    crate::plugin::names::PluginId::parse(id).unwrap()
}
