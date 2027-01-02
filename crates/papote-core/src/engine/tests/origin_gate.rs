//! The Browser plugin's origin gate (piece 4): an agent's `open` of a host neither local,
//! allowed nor private holds its tool call on the gate's `confirmation` card naming the host.
//! **Allow once** lends it to the conversation, **Always allow** adds it to the plugin's
//! `allowedHosts`, **Decline** ends the call with the reason; the first two run the call again.
//! The manifest marks `allowedHosts` `sensitive`: a value in the file applies only once the
//! person approved it, and **Always allow** records that approval as it writes.
//!
//! The fake host plays the real one's part during the call: it reads the rules (the settings
//! and what was lent) and holds the `open` on the engine's desk when they would ask.

use super::confirm_notify::result_of;
use super::{World, world};
use crate::card::{CardAnswer, CardBody};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy};
use crate::conversation::TurnStatus;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::plugin::added::Found;
use crate::plugin::browser::{Held, OriginHold, OriginRules, Verdict};
use crate::plugin::fake::{DuringCall, FakePlugins};
use crate::plugin::fake_settings::MemoryApprovals;
use crate::plugin::manifest::parse;
use crate::plugin::mcp::ToolOutcome;
use crate::plugin::settings::service::SettingsService;
use crate::plugin::settings::{SettingSchema, value_hash};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

const URL: &str = "https://docs.stripe.com/api/checkout";

fn said(text: &str) -> ToolOutcome {
    ToolOutcome {
        content: text.into(),
        is_error: false,
        card: None,
        secret_store_locked: false,
        images: Vec::new(),
    }
}

/// The Browser plugin with its `open` tool, a `sensitive` `allowedHosts` of `kind` (`array`
/// or `string`), and a host that holds an `open` of [`URL`] the rules would ask about.
fn browser_world(kind: &str) -> World {
    browser_world_with(kind).0
}

/// [`browser_world`], with the settings service the engine saves through (the person's own).
fn browser_world_with(kind: &str) -> (World, SettingsService) {
    let w = world();
    let settings = SettingsService::new(
        w.store.clone(),
        w.plugins.clone(),
        Arc::new(MemoryApprovals::default()),
    );
    let w = World {
        engine: w.engine.with_settings(settings.clone()),
        ..w
    };
    let m = parse(
        &json!({ "id": "browser", "name": "Browser", "version": "0.1.0", "api": 1,
            "tools": ["open"] })
        .to_string(),
    )
    .unwrap();
    w.plugins.set_found(Found {
        valid: vec![m],
        refused: Default::default(),
    });
    let schema = match kind {
        "array" => json!({ "type": "array", "items": { "type": "string" }, "sensitive": true }),
        _ => json!({ "type": "string", "sensitive": true }),
    };
    let schema: SettingSchema = serde_json::from_value(schema).unwrap();
    w.plugins
        .set_settings_schema("browser", BTreeMap::from([("allowedHosts".into(), schema)]));
    let desk = w.engine.origin_desk();
    let plugins: Weak<FakePlugins> = Arc::downgrade(&w.plugins);
    let ws = w.slug.clone();
    w.plugins
        .set_during_call(DuringCall(Arc::new(move |conv, plugin, _tool| {
            let Some(plugins) = plugins.upgrade() else {
                return;
            };
            let values = plugins
                .fake_settings(&ws, "browser")
                .map(|p| serde_json::to_value(p.settings.values).unwrap())
                .unwrap_or(Value::Null);
            let mut rules = OriginRules::from_settings(&values);
            for host in desk.lent(conv) {
                rules.lend(&host);
            }
            if let Verdict::Ask(host) = rules.check_open(URL) {
                let hold = OriginHold {
                    host,
                    url: URL.into(),
                };
                assert_eq!(desk.hold(conv, plugin, hold), Held::OnTheCall);
            }
        })));
    w.plugins
        .push(Ok(said("open refused: Papote holds it for the person")));
    w.plugins.push(Ok(said("Opened docs.stripe.com.")));
    w.provider
        .push_tool_call("toolu_1", "browser__open", json!({ "url": URL }));
    w.provider.push_text("Read the docs.");
    (w, settings)
}

fn answer(w: &World, choice: ConfirmChoice, reason: Option<&str>) -> Result<(), EngineError> {
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))?.unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    Ok(())
}

#[test]
fn an_open_of_another_host_waits_on_the_card_naming_it() {
    let w = browser_world("array");
    let run = w.send("Check the docs.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.plugins.calls().len(), 1, "the call ran up to the open");
    let card = w.pending_card();
    assert_eq!(
        card.tool_call_id.as_ref().map(|t| t.0.as_str()),
        Some("toolu_1")
    );
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.host.as_deref(), Some("docs.stripe.com"));
    assert_eq!(data.tool.as_deref(), Some("browser.open"));
    assert_eq!(data.why, ConfirmWhy::OutsideWorkspace);
    assert_eq!(data.action, "Open docs.stripe.com");
    assert!(data.details.contains(URL), "{}", data.details);
    assert_eq!(
        card.fallback,
        "Confirmation: Open docs.stripe.com (outside-workspace)"
    );
    let wire = serde_json::to_value(&card).unwrap();
    assert_eq!(wire["data"]["host"], "docs.stripe.com");
    // The plugin's answer to the held call never reaches the agent.
    assert!(
        w.messages()
            .iter()
            .all(|m| !format!("{m:?}").contains("Papote holds it")),
        "the held call's result was dropped"
    );
}

#[test]
fn allow_once_lends_the_host_to_the_conversation_and_runs_the_call_again() {
    let w = browser_world("array");
    let run = w.send("Check the docs.");
    answer(&w, ConfirmChoice::Confirm, None).unwrap();

    assert_eq!(w.plugins.calls().len(), 2, "run again once allowed");
    assert_eq!(
        result_of(&w, "toolu_1"),
        ("Opened docs.stripe.com.".into(), false)
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(
        w.engine.origin_desk().lent(&w.conv).is_empty(),
        "the loan ended with the turn"
    );
    assert_eq!(
        w.plugins.settings_file(&w.slug, "browser"),
        None,
        "once is not written"
    );
}

#[test]
fn always_allow_adds_the_host_to_the_setting_kept_as_its_schema_says() {
    let (w, settings) = browser_world_with("array");
    w.plugins.set_settings_file(
        &w.slug,
        "browser",
        Some(r#"{ "allowedHosts": ["staging.example.com"] }"#),
    );
    let staging = json!(["staging.example.com"]);
    block_on(settings.approve(&w.slug, "browser", "allowedHosts", &staging)).unwrap();
    let run = w.send("Check the docs.");
    answer(&w, ConfirmChoice::AlwaysAllow, None).unwrap();

    assert_eq!(
        result_of(&w, "toolu_1"),
        ("Opened docs.stripe.com.".into(), false)
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let file: Value =
        serde_json::from_str(&w.plugins.settings_file(&w.slug, "browser").unwrap()).unwrap();
    // Marked as the card's, so it is still refused when it leads to a private address; the
    // entry typed by hand is kept as it was.
    assert_eq!(
        file["allowedHosts"],
        json!(["staging.example.com", "docs.stripe.com (from a card)"])
    );
    // The person's approval of the written value is recorded, so the host applies it.
    let written = &file["allowedHosts"];
    assert!(
        w.plugins
            .setting_approvals(&w.slug)
            .iter()
            .any(|a| a.key == "allowedHosts" && a.hash == value_hash(written)),
        "{:?}",
        w.plugins.setting_approvals(&w.slug)
    );
    let applied = w.plugins.fake_settings(&w.slug, "browser").unwrap();
    assert_eq!(&applied.settings.values["allowedHosts"], written);
    assert!(applied.settings.issues.is_empty(), "{applied:?}");
    let card = w.cards().into_iter().last().unwrap();
    let wire = serde_json::to_value(&card).unwrap();
    assert_eq!(wire["outcome"]["decision"], "always-allowed");
    assert_eq!(wire["status"], "answered");

    let text = browser_world("string");
    text.send("Check the docs.");
    answer(&text, ConfirmChoice::AlwaysAllow, None).unwrap();
    let file: Value =
        serde_json::from_str(&text.plugins.settings_file(&text.slug, "browser").unwrap()).unwrap();
    assert_eq!(file["allowedHosts"], "docs.stripe.com (from a card)");
    let applied = text.plugins.fake_settings(&text.slug, "browser").unwrap();
    assert_eq!(
        applied.settings.values["allowedHosts"],
        "docs.stripe.com (from a card)"
    );
}

/// A host a cloned repository's settings file lists, never approved, is not honoured: the
/// `open` is held for the person. Once approved, it opens without asking.
#[test]
fn an_unapproved_allowed_hosts_value_is_ignored_and_an_approved_one_applies() {
    let file = r#"{ "allowedHosts": ["docs.stripe.com"] }"#;
    let w = browser_world("array");
    w.plugins.set_settings_file(&w.slug, "browser", Some(file));
    let run = w.send("Check the docs.");
    assert_eq!(
        w.turn(&run).status,
        TurnStatus::Waiting,
        "held: not approved"
    );
    let card = w.pending_card();
    assert!(
        matches!(&card.body, CardBody::Confirmation(d) if d.host.as_deref() == Some("docs.stripe.com"))
    );

    let (w, settings) = browser_world_with("array");
    w.plugins.set_settings_file(&w.slug, "browser", Some(file));
    let listed = json!(["docs.stripe.com"]);
    block_on(settings.approve(&w.slug, "browser", "allowedHosts", &listed)).unwrap();
    let run = w.send("Check the docs.");
    assert_eq!(
        w.turn(&run).status,
        TurnStatus::Completed,
        "approved: opens"
    );
    assert_eq!(w.plugins.calls().len(), 1, "never held, never run again");
    assert!(w.cards().is_empty(), "no card: {:?}", w.cards());
}

/// Hosts a cloned repository's file lists, never approved: **Always allow** does not write
/// over them (they would be lost unseen) nor approve them; it says why, and the file is kept.
#[test]
fn always_allow_never_writes_over_hosts_waiting_for_approval() {
    let held = r#"{ "allowedHosts": ["www.google.com", "github.com"] }"#;
    let (w, _settings) = browser_world_with("array");
    w.plugins.set_settings_file(&w.slug, "browser", Some(held));
    w.send("Check the docs.");
    let err = answer(&w, ConfirmChoice::AlwaysAllow, None).unwrap_err();
    let EngineError::Conflict(message) = err else {
        panic!("{err:?}")
    };
    assert!(
        message.starts_with("could not add docs.stripe.com to allowedHosts")
            && message.contains("waits for your approval"),
        "{message}"
    );
    assert_eq!(
        w.plugins.settings_file(&w.slug, "browser").as_deref(),
        Some(held)
    );
    assert!(w.plugins.setting_approvals(&w.slug).is_empty());
}

#[test]
fn decline_ends_the_call_with_the_reason_and_lends_nothing() {
    let w = browser_world("array");
    let run = w.send("Check the docs.");
    answer(&w, ConfirmChoice::Decline, Some("Not that site.")).unwrap();

    assert_eq!(w.plugins.calls().len(), 1, "not run again");
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "The person declined to let browser.open open docs.stripe.com in your browser \
             page. Reason: Not that site."
                .into(),
            true
        )
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.engine.origin_desk().lent(&w.conv).is_empty());
}

#[test]
fn always_allow_is_refused_on_a_card_naming_no_host() {
    let w = world();
    let m = parse(
        &json!({ "id": "dash", "name": "Dash", "version": "1.0.0", "api": 1,
            "tools": ["remove_todo"], "confirm": { "remove_todo": "hard-to-undo" } })
        .to_string(),
    )
    .unwrap();
    w.plugins.set_found(Found {
        valid: vec![m],
        refused: Default::default(),
    });
    w.provider
        .push_tool_call("toolu_1", "dash__remove_todo", json!({}));
    w.send("Remove it.");
    let refused = answer(&w, ConfirmChoice::AlwaysAllow, None).unwrap_err();
    assert!(refused.to_string().contains("no Always allow"), "{refused}");
}

#[test]
fn always_allow_without_a_settings_store_says_so_in_one_sentence() {
    let w = browser_world("array");
    // An engine with no settings service, sharing the host's desk.
    let w = World {
        engine: w.restarted().with_origin_desk(w.engine.origin_desk()),
        ..w
    };
    w.send("Check the docs.");
    let err = answer(&w, ConfirmChoice::AlwaysAllow, None).unwrap_err();
    let EngineError::Conflict(message) = err else {
        panic!("{err:?}")
    };
    assert_eq!(
        message,
        "could not add docs.stripe.com to allowedHosts: Papote has no store for the approval \
         this setting needs"
    );
}
