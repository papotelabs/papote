//! `papote.request_permission` for an account (design: Connected accounts › 5.3, 5.6): the
//! request `account:<provider>` resolves to the one account connected, is sized by its scopes,
//! shows the account's card with every scope in plain words, and is granted with exactly those
//! scopes; asking for more scopes asks again.

use super::confirm_notify::result_of;
use super::{World, shipped};
use crate::accounts::fake::FakeAccountStore;
use crate::accounts::{Account, AccountKey, AccountStatus, AccountStore, ProviderId};
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::ids::AccountId;
use crate::oauth::ClientRef;
use crate::permission_items::Item;
use crate::plugin::added::PluginGrant;
use crate::plugin::manifest::BackendKind;
use crate::plugin::names::PluginId;
use crate::plugin::permissions::Permissions;
use crate::store::Store;
use crate::time::Timestamp;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;

fn account(n: u8, provider: &str, key: &str) -> Account {
    Account {
        id: AccountId::parse(&format!("ac_01JD3X9A2K000000000000000{n}")).unwrap(),
        provider: ProviderId::parse(provider).unwrap(),
        key: AccountKey::parse(key).unwrap(),
        label: key.into(),
        subject: format!("s{n}"),
        scopes: Vec::new(),
        scopes_wanted: Vec::new(),
        status: AccountStatus::Ready,
        status_words: None,
        expires_at: None,
        connected_at: Timestamp(0),
        refreshed_at: None,
        client: ClientRef::Own,
    }
}

/// A world on `mode`, as Papote ships it, with `demo` added, its engine reading `accounts`
/// when given.
fn world_on(mode: ApprovalMode, accounts: Option<&[Account]>) -> World {
    let mut w = shipped();
    if let Some(list) = accounts {
        let store = Arc::new(FakeAccountStore::default());
        for a in list {
            block_on(store.put_account(a)).unwrap();
        }
        w.engine = w.engine.with_accounts(store);
    }
    block_on(w.engine.choose(
        &w.conv,
        &ChoicePatch {
            approval_mode: Some(mode),
            ..Default::default()
        },
    ))
    .unwrap();
    let demo = PluginGrant {
        plugin: PluginId::parse("demo").unwrap(),
        version: "1.0.0".into(),
        permissions: Permissions::default(),
        program_paths: BTreeMap::new(),
        program_checks: Vec::new(),
        backend: BackendKind::Wasm,
        component_sha256: Some("00".into()),
        pins_updates: true,
        added_at: Timestamp(0),
        allowed_tools: Default::default(),
        items: Default::default(),
        power: false,
        place: None,
    };
    block_on(w.store.set_added_plugins(&w.slug, vec![demo])).unwrap();
    w
}

fn stored(w: &World) -> PluginGrant {
    block_on(w.store.added_plugins(&w.slug)).unwrap().remove(0)
}

fn ask(item: &str, scopes: &[&str]) -> Value {
    json!({ "plugin": "demo", "item": item, "scopes": scopes, "reason": "to read the invoices" })
}

fn me() -> Item {
    Item::parse("account:google/me@gmail.com").unwrap()
}

fn confirm(w: &World) {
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
fn the_one_account_connected_is_shown_on_the_card_and_granted_with_its_scopes() {
    let w = world_on(
        ApprovalMode::ImportantOnly,
        Some(&[account(1, "google", "me@gmail.com")]),
    );
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        ask("account:google", &["gmail.readonly"]),
    );
    w.provider.push_text("Asked.");
    let run = w.send("Read my invoices.");

    // Reading mail is large: this level asks the person (the locked row).
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    for words in [
        "Uses your Google account `me@gmail.com`",
        "**read your email** (large)",
        "never sees your password or tokens",
        "> to read the invoices",
    ] {
        assert!(data.details.contains(words), "{words}: {}", data.details);
    }
    assert!(
        stored(&w).granted_items().is_empty(),
        "nothing before the answer"
    );

    confirm(&w);
    let grant = stored(&w);
    assert_eq!(grant.granted_items(), [me()]);
    assert_eq!(grant.account_scopes(&me()), ["gmail.readonly"]);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error, "{text}");
    assert_eq!(
        text,
        "Granted: account:google/me@gmail.com for demo, with the scopes gmail.readonly."
    );
}

#[test]
fn a_small_account_goes_through_a_level_that_allows_and_more_scopes_ask_again() {
    let w = world_on(
        ApprovalMode::ImportantOnly,
        Some(&[account(1, "google", "me@gmail.com")]),
    );
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        ask("account:google/me@gmail.com", &["email"]),
    );
    w.provider.push_tool_call(
        "toolu_2",
        "papote__request_permission",
        ask("account:google", &["email"]),
    );
    w.provider.push_tool_call(
        "toolu_3",
        "papote__request_permission",
        ask("account:google", &["email", "calendar.readonly"]),
    );
    w.provider.push_text("Asked.");
    w.send("Who am I?");

    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(!is_error && text.contains("Not asked"), "{text}");
    let (again, is_error) = result_of(&w, "toolu_2");
    assert!(is_error && again.contains("already granted"), "{again}");
    let (more, is_error) = result_of(&w, "toolu_3");
    assert!(!is_error, "{more}");
    assert_eq!(
        stored(&w).account_scopes(&me()),
        ["email", "calendar.readonly"],
        "the grant covers what was asked, all of it"
    );
}

#[test]
fn a_meta_account_is_asked_and_sized_by_the_scopes_its_one_token_holds() {
    let mut meta = account(1, "meta", "me@example.com");
    meta.scopes = ["public_profile", "email", "pages_manage_posts"]
        .map(String::from)
        .to_vec();
    let w = world_on(ApprovalMode::ImportantOnly, Some(&[meta]));
    w.provider.push_tool_call(
        "toolu_1",
        "papote__request_permission",
        ask("account:meta", &["email"]),
    );
    w.provider.push_text("Asked.");
    let run = w.send("Who am I on Facebook?");
    // Asked for `email` (small), but Meta's token can post: large, so the person is asked.
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert!(
        data.details
            .contains("**publish and delete posts on your Pages** (large)"),
        "{}",
        data.details
    );
    confirm(&w);
    let item = Item::parse("account:meta/me@example.com").unwrap();
    assert_eq!(
        stored(&w).account_scopes(&item),
        ["email", "public_profile", "pages_manage_posts"],
        "recorded as the token can do"
    );
}

#[test]
fn an_account_that_cannot_be_resolved_is_refused_with_the_next_step() {
    let cases: [(Option<&[Account]>, &str, &str); 4] = [
        (None, "account:google", "name the Google account"),
        (
            Some(&[]),
            "account:google",
            "Only the person can connect one",
        ),
        (
            Some(&[
                account(1, "google", "me@gmail.com"),
                account(2, "google", "work@x.com"),
            ]),
            "account:google",
            "account:google/me@gmail.com, account:google/work@x.com",
        ),
        (
            Some(&[account(1, "google", "me@gmail.com")]),
            "account:google/other@gmail.com",
            "no Google account other@gmail.com",
        ),
    ];
    for (accounts, item, says) in cases {
        let w = world_on(ApprovalMode::ImportantOnly, accounts);
        w.provider.push_tool_call(
            "toolu_1",
            "papote__request_permission",
            ask(item, &["email"]),
        );
        w.provider.push_text("Asked.");
        w.send("Use my account.");
        let (text, is_error) = result_of(&w, "toolu_1");
        assert!(is_error && text.contains(says), "{item}: {text}");
        assert!(stored(&w).granted_items().is_empty());
    }
}
