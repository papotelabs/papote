//! A change the store saved but could not flush ([`SecretStoreError::NotDurable`]): the service
//! publishes it and tells the plugin as after a success, then reports the error. Nothing says
//! "unchanged" of it.

use super::fake::MemorySecretStore;
use super::service::{SecretService, SecretsError};
use super::{KeyMode, SecretStoreError, SecretText};
use crate::accounts::{AccountError, AccountSecret, AccountSecrets};
use crate::fakes::{FakeClock, RecordingSink, block_on};
use crate::ids::AccountId;
use crate::link::id::{LinkId, LinkSecret};
use crate::link::ports::LinkError;
use crate::link::secrets::LinkSecrets;
use crate::plugin::added::Found;
use crate::plugin::fake::FakePlugins;
use crate::plugin::manifest::parse;
use crate::plugin::names::PluginId;
use crate::view::PatchOp;
use serde_json::json;
use std::sync::Arc;

struct World {
    service: SecretService,
    store: Arc<MemorySecretStore>,
    plugins: Arc<FakePlugins>,
    sink: Arc<RecordingSink>,
}

fn world() -> World {
    let plugins = Arc::new(FakePlugins::default());
    let manifest = json!({
        "id": "github", "name": "GitHub", "version": "1.0.0", "api": 1,
        "permissions": { "secrets": [
            { "id": "token", "label": "Token", "description": "To call the API." }
        ] }
    });
    plugins.set_found(Found {
        valid: vec![parse(&manifest.to_string()).unwrap()],
        refused: Default::default(),
    });
    let store = Arc::new(MemorySecretStore::new(true));
    let sink = Arc::new(RecordingSink::default());
    let service = SecretService::new(
        store.clone(),
        plugins.clone(),
        sink.clone(),
        Arc::new(FakeClock::default()),
    );
    World {
        service,
        store,
        plugins,
        sink,
    }
}

impl World {
    /// The last `set` of the topic's names, as published.
    fn published_names(&self) -> String {
        let ops = self.sink.ops();
        let names = ops.iter().rev().find_map(|(_, op)| match op {
            PatchOp::Set { path, value } if *path == crate::path!["set"] => Some(value.to_string()),
            _ => None,
        });
        names.expect("the names were published")
    }
}

fn unsure(e: &SecretStoreError) -> bool {
    matches!(e, SecretStoreError::NotDurable(_)) && e.was_saved()
}

#[test]
fn an_unsure_value_or_removal_is_published_and_told_then_reported() {
    block_on(async {
        let w = world();
        w.store.set_unsure(true);
        let gh = PluginId::parse("github").unwrap();
        let set = w
            .service
            .set("github", "token", &SecretText::new("v-1"))
            .await;
        assert!(
            matches!(&set, Err(SecretsError::Store(e)) if unsure(e)),
            "the value is saved but not sure to survive a power cut"
        );
        assert!(
            w.published_names().contains("token"),
            "every window follows"
        );
        let told = vec![(gh.clone(), "token".to_owned(), true)];
        assert_eq!(w.plugins.secrets_changed(), told);

        let removed = w.service.remove_value("github", "token").await;
        assert!(matches!(&removed, Err(SecretsError::Store(e)) if unsure(e)));
        assert!(!w.published_names().contains("token"));
        let told = w.plugins.secrets_changed();
        assert_eq!(told.get(1), Some(&(gh, "token".to_owned(), false)));
    });
}

#[test]
fn a_removal_that_changes_nothing_is_sure_as_in_the_real_store() {
    block_on(async {
        let w = world();
        w.store.set_unsure(true);
        let none_yet = w.service.remove_value("github", "token").await;
        assert!(none_yet.is_ok(), "no store made yet");
        let value = SecretText::new("v-1");
        let set = w.service.set("github", "token", &value).await;
        assert!(set.is_err(), "a change is unsure");
        let removed = w.service.remove_value("github", "token").await;
        assert!(removed.is_err(), "a change is unsure");
        let again = w.service.remove_value("github", "token").await;
        assert!(again.is_ok(), "nothing left to remove");
    });
}

#[test]
fn an_unsure_password_or_vault_change_is_published_then_reported() {
    block_on(async {
        let w = world();
        w.store.set_unsure(true);
        let pw = SecretText::new("a long master password");
        let set = w.service.set_password(None, &pw).await;
        assert!(
            matches!(&set, Err(e) if unsure(e)),
            "the password is set, unsure"
        );
        let ops = w.sink.ops().len();
        assert!(ops > 0, "the new mode is published");
        assert_eq!(w.service.status().await.mode, KeyMode::Password);

        let moved = w.service.use_vault(Some(&pw)).await;
        assert!(
            matches!(&moved, Err(e) if unsure(e)),
            "the vault is used, unsure"
        );
        assert!(w.sink.ops().len() > ops, "published again");
    });
}

#[test]
fn an_unsure_link_or_account_secret_is_published_then_reported() {
    block_on(async {
        let w = world();
        w.store.set_unsure(true);
        let acme = LinkId::parse("acme").unwrap();
        let token = SecretText::new("tok-123456");
        let put = LinkSecrets::put(&w.service, &acme, LinkSecret::Token, Some(&token)).await;
        let unsure_words = matches!(&put, Err(LinkError::NotDurable(w)) if w.contains("power cut"));
        assert!(unsure_words, "the link's secret is saved, unsure");
        assert!(w.published_names().contains("acme.token"));

        let id = AccountId::parse("ac_01JD3X9A2K0000000000000000").unwrap();
        let blob = SecretText::new("{\"accessToken\":\"at-123456\"}");
        let tokens = AccountSecret::Tokens(id);
        let put = AccountSecrets::put(&w.service, &tokens, Some(&blob)).await;
        assert!(matches!(&put, Err(AccountError::NotDurable(w)) if w.contains("power cut")));
        assert!(put.is_err_and(|e| e.was_saved()));
        assert!(w.published_names().contains(".oauth"));
    });
}
