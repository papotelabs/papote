//! `papote.propose_plugin` for a plugin an enabled source offers and that is not installed: the
//! card that installs it first, **Add** once the shell's Marketplace install is done (with the
//! add plan the person confirmed), and the answers without a card (not compatible, offered by
//! no source, sources unread). Also: the schema takes any id, since such a plugin is not among
//! the installed ones.

use super::{World, world};
use crate::card::{CardAnswer, CardBody, CardOutcome, CardStatus};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::message::{Block, Role};
use crate::plugin::added::{AddPlan, Found};
use crate::plugin::manifest::{Manifest, parse};
use crate::plugin::offers::{FixedOffers, OfferedPlugin};
use crate::propose::{AddChoice, AddDecision, ID_DESCRIPTION, UNKNOWN_PLUGIN_ID};
use crate::store::Store;
use serde_json::{Value, json};
use std::sync::Arc;

const BUILT_IN: &str = "Papote (built in)";

fn manifest(id: &str, network: &str) -> Manifest {
    let v = json!({ "id": id, "name": "Git", "version": "1.0.0", "api": 1,
        "permissions": { "network": [network] } });
    parse(&v.to_string()).unwrap()
}

/// `files` installed; the built-in catalogue offers `files` and `git`, plus `offered`.
fn marketplace(w: &mut World, offered: &[OfferedPlugin]) {
    w.plugins.set_found(Found {
        valid: vec![manifest("files", "https://files.example.com")],
        refused: Default::default(),
    });
    let mut all = vec![
        OfferedPlugin::fake("files", "Files", "Files.", BUILT_IN),
        OfferedPlugin::fake("git", "Git", "Commit, branch and push.", BUILT_IN),
    ];
    all.extend_from_slice(offered);
    offer(w, Ok(all));
}

fn offer(w: &mut World, offered: Result<Vec<OfferedPlugin>, String>) {
    let fresh = w.restarted();
    let engine = std::mem::replace(&mut w.engine, fresh);
    w.engine = engine.with_plugin_offers(Arc::new(FixedOffers(offered)));
}

/// What the shell's Marketplace install leaves: `git` installed beside `files`.
fn install_git(w: &World) {
    w.plugins.set_found(Found {
        valid: vec![
            manifest("files", "https://files.example.com"),
            manifest("git", "https://git.example.com"),
        ],
        refused: Default::default(),
    });
}

fn propose(w: &World, id: &str) -> crate::ids::RunId {
    w.provider.push_tool_call(
        "toolu_1",
        "papote__propose_plugin",
        json!({ "id": id, "reason": "To commit." }),
    );
    w.provider.push_text("Done.");
    w.send("Commit it.")
}

fn last_result(w: &World) -> (String, bool) {
    let messages = w.messages();
    let tool = messages
        .iter()
        .rev()
        .find(|m| m.role == Role::Tool)
        .unwrap();
    match tool.blocks.last().unwrap() {
        Block::ToolResult {
            content, is_error, ..
        } => (content.clone(), *is_error),
        other => panic!("not a result: {other:?}"),
    }
}

fn added(w: &World) -> Vec<String> {
    block_on(w.store.added_plugins(&w.slug))
        .unwrap()
        .iter()
        .map(|g| g.plugin.to_string())
        .collect()
}

fn add(plan: Option<AddPlan>) -> CardAnswer {
    CardAnswer::AddPlugin {
        choice: AddChoice::Add,
        reason: None,
        plan,
        declined: Default::default(),
    }
}

#[test]
fn the_schema_takes_any_id_in_a_step() {
    let mut w = world();
    marketplace(&mut w, &[]);
    w.provider.push_text("Ok.");
    w.send("Hi");
    let request = w.provider.requests().pop().unwrap();
    let tool = request
        .tools
        .iter()
        .find(|t| t.name == "papote__propose_plugin")
        .expect("propose_plugin is offered");
    let id = &tool.input_schema["properties"]["id"];
    assert!(id.get("enum").is_none(), "{id}");
    assert_eq!(id["description"], ID_DESCRIPTION);
}

#[test]
fn a_plugin_a_source_offers_gets_a_card_that_installs_it_first() {
    let mut w = world();
    marketplace(&mut w, &[]);
    let run = propose(&w, "git");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let card = w.pending_card();
    let CardBody::AddPlugin(data) = &card.body else {
        panic!("{card:?}")
    };
    assert_eq!(
        (data.name.as_str(), data.version.as_str()),
        ("Git", "1.0.0")
    );
    assert_eq!(data.description, "Commit, branch and push.");
    let from = data.install.as_ref().expect("installed from its source");
    assert_eq!(from.source_name, BUILT_IN);
    assert_eq!(
        card.fallback,
        "Proposal to add Git 1.0.0 (installed from Papote (built in) first): To commit."
    );
    assert!(added(&w).is_empty());
}

#[test]
fn an_installed_plugin_keeps_its_manifests_card() {
    let mut w = world();
    marketplace(&mut w, &[]);
    propose(&w, "files");
    let CardBody::AddPlugin(data) = &w.pending_card().body else {
        panic!("not an add-plugin card")
    };
    assert!(data.install.is_none());
    assert_eq!(data.name, "Git", "the manifest's name, not the listing's");
}

#[test]
fn add_waits_for_the_install_and_the_confirmed_plan_then_adds() {
    let mut w = world();
    marketplace(&mut w, &[]);
    let run = propose(&w, "git");
    let card = w.pending_card();

    // Not installed yet: refused, the card stays pending.
    let err = block_on(w.engine.answer_card(&card.id, &add(None))).unwrap_err();
    assert!(err.to_string().contains("not installed yet"), "{err}");
    assert_eq!(w.pending_card().id, card.id);

    install_git(&w);
    // Installed, but no plan confirmed: refused too.
    let err = block_on(w.engine.answer_card(&card.id, &add(None))).unwrap_err();
    assert!(err.to_string().contains("add plan"), "{err}");
    assert!(added(&w).is_empty());

    let plan = block_on(w.engine.plugin_gateway().add_plan(&w.slug, "git")).unwrap();
    let resumed = block_on(w.engine.answer_card(&card.id, &add(Some(plan)))).unwrap();
    assert_eq!(resumed.as_ref(), Some(&run));
    assert_eq!(added(&w), ["git"]);
    block_on(w.engine.drive(&run)).unwrap();

    let card = w.cards().into_iter().next().unwrap();
    assert_eq!(card.status, Some(CardStatus::Answered));
    let Some(CardOutcome::AddPlugin(o)) = &card.outcome else {
        panic!("{card:?}")
    };
    assert_eq!(o.decision, AddDecision::Added);
    let (text, is_error) = last_result(&w);
    assert!(text.starts_with("Added: git 1.0.0."), "{text}");
    assert!(!is_error);
}

#[test]
fn a_plan_that_grants_other_than_the_installed_manifest_fails() {
    let mut w = world();
    marketplace(&mut w, &[]);
    let run = propose(&w, "git");
    let card = w.pending_card();
    install_git(&w);
    let mut plan = block_on(w.engine.plugin_gateway().add_plan(&w.slug, "git")).unwrap();
    plan.plugins[0].permissions.network = vec!["https://all.example.com".into()];
    block_on(w.engine.answer_card(&card.id, &add(Some(plan)))).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert!(added(&w).is_empty());
    let (text, is_error) = last_result(&w);
    assert!(text.starts_with("install failed:"), "{text}");
    assert!(is_error);
}

#[test]
fn decline_needs_no_install() {
    let mut w = world();
    marketplace(&mut w, &[]);
    let run = propose(&w, "git");
    let card = w.pending_card();
    let answer = CardAnswer::AddPlugin {
        choice: AddChoice::Decline,
        reason: Some("not now".into()),
        plan: None,
        declined: Default::default(),
    };
    block_on(w.engine.answer_card(&card.id, &answer)).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(w.cards()[0].status, Some(CardStatus::Declined));
    assert_eq!(
        last_result(&w),
        ("Declined by the person: not now.".into(), false)
    );
}

#[test]
fn calls_without_a_card_for_plugins_no_source_can_install() {
    let mut old = OfferedPlugin::fake("legacy", "Legacy", "Old.", BUILT_IN);
    old.plugin.compatible = false;
    old.plugin.papote = Some("<0.1.0".into());
    let mut stale = OfferedPlugin::fake("ghost", "Ghost", "Gone.", BUILT_IN);
    stale.plugin.stale = true;
    let mut w = world();
    marketplace(&mut w, &[old, stale]);
    let cases: [(&str, Value); 3] = [
        (
            "legacy",
            json!(
                "not compatible with this Papote version: legacy 1.0.0: it needs Papote <0.1.0. Do not propose it."
            ),
        ),
        ("ghost", json!(UNKNOWN_PLUGIN_ID)),
        ("nowhere", json!(UNKNOWN_PLUGIN_ID)),
    ];
    for (id, expected) in cases {
        propose(&w, id);
        assert_eq!(last_result(&w), (expected.as_str().unwrap().into(), true));
    }
    assert!(w.cards().is_empty(), "no card for any of them");
}

#[test]
fn sources_that_cannot_be_read_say_why_the_plugin_is_unknown() {
    let mut w = world();
    marketplace(&mut w, &[]);
    offer(&mut w, Err("index unreadable".into()));
    propose(&w, "git");
    let (text, is_error) = last_result(&w);
    assert!(text.starts_with(UNKNOWN_PLUGIN_ID), "{text}");
    assert!(text.contains("index unreadable"), "{text}");
    assert!(is_error);
    assert!(w.cards().is_empty());
}
