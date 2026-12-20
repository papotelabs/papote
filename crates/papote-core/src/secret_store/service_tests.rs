//! The core's rules on the secret store, over the in-memory store.

use super::fake::MemorySecretStore;
use super::service::{LOCKED_NOTICE_EVERY_MS, SecretService, SecretsError};
use super::{KeyMode, SecretStoreError, SecretText};
use crate::fakes::{FakeClock, RecordingSink, block_on};
use crate::ids::WorkspaceSlug;
use crate::plugin::added::Found;
use crate::plugin::fake::FakePlugins;
use crate::plugin::manifest::parse;
use crate::plugin::names::PluginId;
use crate::plugin::secrets::{SecretReadError, SecretSource};
use crate::view::Topic;
use serde_json::json;
use std::sync::Arc;

struct World {
    service: SecretService,
    plugins: Arc<FakePlugins>,
    sink: Arc<RecordingSink>,
    clock: Arc<FakeClock>,
}

fn world(vault: bool) -> World {
    let plugins = Arc::new(FakePlugins::default());
    let manifest = json!({
        "id": "github", "name": "GitHub", "version": "1.0.0", "api": 1,
        "permissions": { "secrets": [
            { "id": "token", "label": "Token", "description": "To call the API." },
            { "id": "app-key", "label": "App key", "description": "For the app." }
        ] }
    });
    plugins.set_found(Found {
        valid: vec![parse(&manifest.to_string()).unwrap()],
        refused: Default::default(),
    });
    let sink = Arc::new(RecordingSink::default());
    let clock = Arc::new(FakeClock::default());
    let service = SecretService::new(
        Arc::new(MemorySecretStore::new(vault)),
        plugins.clone(),
        sink.clone(),
        clock.clone(),
    );
    World {
        service,
        plugins,
        sink,
        clock,
    }
}

fn ws() -> WorkspaceSlug {
    WorkspaceSlug::parse("dev").unwrap()
}

fn gh() -> PluginId {
    PluginId::parse("github").unwrap()
}

#[test]
fn only_declared_secrets_are_set_and_only_names_are_published() {
    block_on(only_declared_secrets_are_set_and_only_names_are_published_async());
}

async fn only_declared_secrets_are_set_and_only_names_are_published_async() {
    let w = world(true);
    let value = SecretText::new("ghp_s3cret_value");
    let page = w.service.set("github", "token", &value).await.unwrap();
    let set: Vec<_> = page
        .secrets
        .iter()
        .map(|s| (s.id.as_str(), s.set))
        .collect();
    assert_eq!(set, vec![("token", Some(true)), ("app-key", Some(false))]);
    assert_eq!(
        w.service.read(&ws(), &gh(), "token").await,
        Ok(Some("ghp_s3cret_value".into()))
    );
    // Not declared, another plugin, an empty value: refused.
    assert!(matches!(
        w.service.set("github", "other", &value).await,
        Err(SecretsError::Invalid(_))
    ));
    assert!(matches!(
        w.service.set("gitlab", "token", &value).await,
        Err(SecretsError::UnknownPlugin(_))
    ));
    assert!(matches!(
        w.service.set("github", "token", &SecretText::new("")).await,
        Err(SecretsError::Invalid(_))
    ));
    let snapshot = w.service.snapshot().await;
    assert_eq!(snapshot.set.get("github"), Some(&vec!["token".to_owned()]));
    // The topic carries names, never the value.
    let ops = w.sink.ops();
    assert!(ops.iter().all(|(t, _)| *t == Topic::Secrets));
    assert!(!ops.is_empty());
    let published =
        serde_json::to_string(&ops.iter().map(|(_, op)| op).collect::<Vec<_>>()).unwrap();
    assert!(!published.contains("ghp_s3cret_value"), "{published}");

    let page = w.service.clear("github", "token").await.unwrap();
    assert_eq!(page.secrets[0].set, Some(false));
    assert_eq!(w.service.read(&ws(), &gh(), "token").await, Ok(None));
    // The host was told of the set and the clear, by name; the refused sets told nothing.
    assert_eq!(
        w.plugins.secrets_changed(),
        vec![
            (gh(), "token".to_owned(), true),
            (gh(), "token".to_owned(), false)
        ]
    );
}

#[test]
fn a_locked_store_answers_locked_and_tells_the_person_once_a_minute() {
    block_on(a_locked_store_answers_locked_and_tells_the_person_once_a_minute_async());
}

async fn a_locked_store_answers_locked_and_tells_the_person_once_a_minute_async() {
    let w = world(false);
    // No vault and no password: nothing can be saved yet.
    let refused = w
        .service
        .set("github", "token", &SecretText::new("v"))
        .await;
    assert_eq!(
        refused,
        Err(SecretsError::Store(SecretStoreError::NoPassword))
    );
    assert_eq!(
        w.service
            .set_password(None, &SecretText::new("short"))
            .await,
        Err(SecretStoreError::WeakPassword)
    );
    let status = w
        .service
        .set_password(None, &SecretText::new("correct horse"))
        .await
        .unwrap();
    assert_eq!((status.mode, status.locked), (KeyMode::Password, false));
    w.service
        .set("github", "token", &SecretText::new("v"))
        .await
        .unwrap();
    assert!(w.service.lock().await.unwrap().locked);

    let locked = w.service.read(&ws(), &gh(), "token").await;
    assert_eq!(locked, Err(SecretReadError::Locked));
    // An unset secret reads as locked too: the store cannot tell while locked.
    let unset = w.service.read(&ws(), &gh(), "app-key").await;
    assert_eq!(unset, Err(SecretReadError::Locked));
    let notices = w.sink.notices();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].secret_store_locked);
    assert_eq!(notices[0].workspace, ws());

    w.clock.advance(LOCKED_NOTICE_EVERY_MS);
    let _ = w.service.read(&ws(), &gh(), "token").await;
    assert_eq!(w.sink.notices().len(), 2);

    let page = w.service.plugin_secrets("github").await.unwrap();
    assert!(page.secrets.iter().all(|s| s.set.is_none()));
    assert!(w.service.snapshot().await.set.is_empty());

    assert_eq!(
        w.service.unlock(&SecretText::new("wrong password")).await,
        Err(SecretStoreError::WrongPassword)
    );
    assert!(
        !w.service
            .unlock(&SecretText::new("correct horse"))
            .await
            .unwrap()
            .locked
    );
    assert_eq!(
        w.service.read(&ws(), &gh(), "token").await,
        Ok(Some("v".into()))
    );
}

#[test]
fn whether_a_secret_is_set_is_known_from_the_keys_and_locked_when_locked() {
    block_on(async {
        let w = world(false);
        let password = SecretText::new("correct horse");
        w.service.set_password(None, &password).await.unwrap();
        assert_eq!(w.service.is_set(&ws(), &gh(), "token").await, Ok(false));
        w.service
            .set("github", "token", &SecretText::new("v"))
            .await
            .unwrap();
        assert_eq!(w.service.is_set(&ws(), &gh(), "token").await, Ok(true));
        assert_eq!(w.service.is_set(&ws(), &gh(), "app-key").await, Ok(false));
        w.service.lock().await.unwrap();
        assert_eq!(
            w.service.is_set(&ws(), &gh(), "token").await,
            Err(SecretReadError::Locked)
        );
        assert_eq!(w.sink.notices().len(), 1);
    });
}

#[test]
fn a_secret_the_plugin_no_longer_declares_is_not_handed_out() {
    block_on(async {
        let w = world(true);
        let value = SecretText::new("app_s3cret");
        w.service.set("github", "app-key", &value).await.unwrap();
        // An update drops `app-key`: its value stays in the store until cleared.
        let manifest = json!({
            "id": "github", "name": "GitHub", "version": "1.1.0", "api": 1,
            "permissions": { "secrets": [
                { "id": "token", "label": "Token", "description": "To call the API." }
            ] }
        });
        w.plugins.set_found(Found {
            valid: vec![parse(&manifest.to_string()).unwrap()],
            refused: Default::default(),
        });
        assert_eq!(w.service.read(&ws(), &gh(), "app-key").await, Ok(None));
        assert_eq!(w.service.is_set(&ws(), &gh(), "app-key").await, Ok(false));
        // Nor for a plugin that is not found at all.
        w.plugins.set_found(Found::default());
        assert_eq!(w.service.read(&ws(), &gh(), "app-key").await, Ok(None));
    });
}

/// Counts the changes it is told of.
#[derive(Default)]
struct Counting(std::sync::atomic::AtomicUsize);

impl super::service::SecretsWatcher for Counting {
    fn secrets_changed(&self) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[test]
fn a_watcher_is_told_of_each_saved_change_and_of_no_refused_one() {
    block_on(async {
        let counting = Arc::new(Counting::default());
        let w = world(true);
        let service = SecretService::new(
            Arc::new(MemorySecretStore::new(true)),
            w.plugins.clone(),
            w.sink.clone(),
            w.clock.clone(),
        )
        .with_watcher(counting.clone());
        let told = || counting.0.load(std::sync::atomic::Ordering::SeqCst);
        let value = SecretText::new("v");
        service.set("github", "token", &value).await.unwrap();
        assert_eq!(told(), 1, "a value saved");
        assert!(service.set("github", "other", &value).await.is_err());
        assert_eq!(told(), 1, "a refused set changed nothing");
        service.clear("github", "token").await.unwrap();
        assert_eq!(told(), 2, "a value removed");
        let pw = SecretText::new("a long master password");
        service.set_password(None, &pw).await.unwrap();
        service.lock().await.unwrap();
        service.unlock(&pw).await.unwrap();
        assert_eq!(told(), 5, "the password set, the store locked and unlocked");
    });
}
