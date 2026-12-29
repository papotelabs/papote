//! Accounts through the gateway: adding a plugin grants no account, an account is granted with
//! exactly its scopes, and a sign-out takes it out of every workspace.

// A broken test setup panics: that is a failing test.
#![allow(clippy::unwrap_used)]

use super::tests::{Setup, dev, setup_with};
use super::*;
use crate::accounts::{AccountError, AccountGrants, AccountKey, ProviderId};
use crate::conversation::{Workspace, WorkspaceSettings};
use crate::fakes::block_on;
use crate::permission_items::{Item, Size};
use crate::plugin::grant_items::GrantOrigin;
use crate::store::ChangeSet;
use crate::time::{Sleep, Timer};
use serde_json::json;
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

fn mail() -> serde_json::Value {
    json!({ "id": "mail", "name": "Mail", "version": "1.0.0", "api": 1,
        "permissions": [
            { "item": "account:google", "scopes": ["gmail.readonly", "gmail.send"],
              "why": "Reads your mail and sends the replies you approve" },
            { "item": "account:microsoft", "scopes": ["Mail.Read"], "optional": true },
            "network:https://mail.example.com"
        ] })
}

fn ops() -> WorkspaceSlug {
    WorkspaceSlug::parse("ops").unwrap()
}

/// `mail` added to `dev` and `ops`.
fn added_mail() -> Setup {
    let s = setup_with(vec![mail()]);
    let ws = Workspace {
        slug: ops(),
        name: "Ops".into(),
        settings: WorkspaceSettings::default(),
        folder: None,
        avatar: None,
    };
    let changes = ChangeSet {
        workspaces: vec![ws],
        ..Default::default()
    };
    block_on(s.store.commit(changes)).unwrap();
    for ws in [dev(), ops()] {
        let mut plan = block_on(s.gateway.add_plan(&ws, "mail")).unwrap();
        // Unticking the optional account changes nothing: no account is granted at add.
        plan.plugins[0].declined = vec!["account:microsoft".into()];
        block_on(s.gateway.add(&ws, "mail", &plan)).unwrap();
    }
    s
}

fn grant_in(s: &Setup, ws: &WorkspaceSlug) -> PluginGrant {
    let list = block_on(s.store.added_plugins(ws)).unwrap();
    list.into_iter()
        .find(|g| g.plugin.as_str() == "mail")
        .unwrap()
}

fn me() -> Item {
    Item::parse("account:google/me@gmail.com").unwrap()
}

fn scopes() -> Vec<String> {
    vec!["gmail.readonly".into(), "gmail.send".into()]
}

#[test]
fn the_add_card_shows_the_scopes_and_adding_grants_no_account() {
    let s = setup_with(vec![mail()]);
    let plan = block_on(s.gateway.add_plan(&dev(), "mail")).unwrap();
    let google = &plan.plugins[0].requests[0];
    assert_eq!(google.item, "account:google");
    assert_eq!(google.scopes, scopes());
    assert_eq!(google.size, Size::Large);
    assert_eq!(
        google.words,
        "Uses one of your Google accounts to: read your email; send email as you"
    );
    let s = added_mail();
    let granted: Vec<String> = grant_in(&s, &dev())
        .granted_items()
        .iter()
        .map(Item::to_string)
        .collect();
    assert_eq!(granted, ["network:https://mail.example.com"]);
}

#[test]
fn an_account_is_granted_with_its_scopes_and_only_through_allow_account() {
    let s = added_mail();
    let refused = block_on(
        s.gateway
            .allow_item(&dev(), "mail", &me(), GrantOrigin::Person),
    );
    assert!(matches!(
        refused,
        Err(GatewayError::Plugin(PluginError::Invalid(_)))
    ));
    let allowed =
        block_on(
            s.gateway
                .allow_account(&dev(), "mail", &me(), &scopes(), GrantOrigin::Person),
        );
    assert_eq!(allowed, Ok(true));
    let again =
        block_on(
            s.gateway
                .allow_account(&dev(), "mail", &me(), &scopes(), GrantOrigin::Person),
        );
    assert_eq!(again, Ok(false));
    let grant = grant_in(&s, &dev());
    assert_eq!(grant.account_scopes(&me()), scopes());
    assert_eq!(
        s.plugins.added(&dev()).last(),
        Some(&grant),
        "the host is told"
    );
    let request = Item::parse("account:google").unwrap();
    let not_one =
        block_on(
            s.gateway
                .allow_account(&dev(), "mail", &request, &scopes(), GrantOrigin::Person),
        );
    assert!(not_one.is_err());
}

#[test]
fn signing_out_removes_the_accounts_grants_in_every_workspace() {
    let s = added_mail();
    let other = Item::parse("account:google/other@gmail.com").unwrap();
    for ws in [dev(), ops()] {
        block_on(
            s.gateway
                .allow_account(&ws, "mail", &me(), &scopes(), GrantOrigin::Person),
        )
        .unwrap();
    }
    block_on(
        s.gateway
            .allow_account(&dev(), "mail", &other, &[], GrantOrigin::Person),
    )
    .unwrap();
    block_on(
        s.gateway
            .block_item(&ops(), "mail", &Item::parse("account:google/*").unwrap()),
    )
    .unwrap();

    let google = ProviderId::parse("google").unwrap();
    let key = AccountKey::parse("me@gmail.com").unwrap();
    let ports: &dyn AccountGrants = &s.gateway;
    assert_eq!(block_on(ports.remove_all(&google, &key)), Ok(2));
    for ws in [dev(), ops()] {
        let grant = grant_in(&s, &ws);
        assert!(
            grant.granted_account("google", "me@gmail.com").is_none(),
            "{ws}"
        );
        assert!(grant.account_scopes(&me()).is_empty());
        assert_eq!(
            s.plugins.added(&ws).last(),
            Some(&grant),
            "the host is told"
        );
    }
    assert!(
        grant_in(&s, &dev()).granted_items().contains(&other),
        "another account stays"
    );
    assert_eq!(
        grant_in(&s, &ops()).blocked_items().len(),
        1,
        "Blocked is the person's"
    );
    assert_eq!(block_on(ports.remove_all(&google, &key)), Ok(0));
}

/// Counts the times a task is woken.
#[derive(Default)]
struct Wakes(AtomicUsize);

impl Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// A timer whose time is already up.
struct Elapsed;

impl Timer for Elapsed {
    fn sleep(&self, _: Duration) -> Sleep {
        Box::pin(std::future::ready(()))
    }
}

fn google_me() -> (ProviderId, AccountKey) {
    (
        ProviderId::parse("google").unwrap(),
        AccountKey::parse("me@gmail.com").unwrap(),
    )
}

#[test]
fn a_sign_out_is_woken_by_the_release_of_a_busy_workspace_and_never_spins() {
    let s = added_mail();
    block_on(
        s.gateway
            .allow_account(&dev(), "mail", &me(), &scopes(), GrantOrigin::Person),
    )
    .unwrap();
    let held = s.gateway.hold(&dev()).unwrap();
    let (google, key) = google_me();
    let wakes = Arc::new(Wakes::default());
    let waker = Waker::from(wakes.clone());
    let mut cx = Context::from_waker(&waker);
    let mut sign_out = Box::pin(AccountGrants::remove_all(&s.gateway, &google, &key));

    assert!(sign_out.as_mut().poll(&mut cx).is_pending());
    assert_eq!(
        wakes.0.load(Ordering::SeqCst),
        0,
        "it parks, it does not spin"
    );
    drop(held);
    assert_eq!(wakes.0.load(Ordering::SeqCst), 1, "the release wakes it");
    assert_eq!(sign_out.as_mut().poll(&mut cx), Poll::Ready(Ok(1)));
}

#[test]
fn a_sign_out_that_waits_too_long_holds_nothing_and_removes_nothing() {
    let s = added_mail();
    let gateway = s.gateway.clone().with_timer(Arc::new(Elapsed));
    for ws in [dev(), ops()] {
        block_on(gateway.allow_account(&ws, "mail", &me(), &scopes(), GrantOrigin::Person))
            .unwrap();
    }
    let held = gateway.hold(&ops()).unwrap();
    let (google, key) = google_me();

    let busy = block_on(AccountGrants::reserve(&gateway));
    assert!(matches!(busy, Err(AccountError::Failed(_))));
    assert!(gateway.hold(&dev()).is_ok(), "dev's hold was let go again");
    let busy = block_on(AccountGrants::remove_all(&gateway, &google, &key));
    assert!(matches!(busy, Err(AccountError::Failed(_))), "{busy:?}");
    for ws in [dev(), ops()] {
        assert_eq!(grant_in(&s, &ws).account_scopes(&me()), scopes(), "{ws}");
    }
    drop(held);
    assert_eq!(
        block_on(AccountGrants::remove_all(&gateway, &google, &key)),
        Ok(2)
    );
}
