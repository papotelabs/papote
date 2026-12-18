//! A confirmed `papote.set_global_settings`, `papote.set_security_settings` or
//! `papote.set_agent_defaults` applies what its card showed and nothing else: planned again
//! when the turn resumes, a step added or changed while the card waited (a flag another window
//! set, a secret set since, another provider resolved) is shown on a new card before anything
//! is applied, a step already satisfied is dropped without one, an area the level now denies
//! is refused, and a call id reused with other arguments does not run under the first answer.

use super::confirm_notify::result_of;
use super::request_tool::custom;
use super::{World, config, world};
use crate::agent_default::AgentDefault;
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::card::{Card, CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::ConfirmChoice;
use crate::conversation::TurnStatus;
use crate::engine::{Engine, Ports};
use crate::experimental::ExperimentalFlag;
use crate::fakes::{ScriptedProvider, block_on};
use crate::global_settings::{FakeGlobalSettings, GlobalSettings};
use crate::message::{Block, Role};
use crate::permission_items::State;
use crate::plugin::added::Found;
use crate::plugin::manifest::parse;
use crate::providers::Providers;
use crate::secret_store::SecretText;
use crate::secret_store::fake::MemorySecretStore;
use crate::secret_store::service::SecretService;
use serde_json::json;
use std::sync::Arc;

const GLOBAL: &str = "papote__set_global_settings";
const SECURITY: &str = "papote__set_security_settings";
const AGENT: &str = "papote__set_agent_defaults";

/// A world on the person's own level `custom` (*Only most important* with `rules` first), whose store
/// the test changes while a card waits.
fn custom_world(rules: &[(&str, State)]) -> (World, Arc<MemoryLevels>) {
    let mut w = world();
    let levels = Arc::new(MemoryLevels::default());
    block_on(levels.save_level(&w.scope(), &custom(rules))).unwrap();
    w.engine = w.restarted().with_levels(levels.clone());
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::new("custom").unwrap()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    (w, levels)
}

/// `w` with Papote's settings kept in memory.
fn with_settings(mut w: World) -> (World, Arc<FakeGlobalSettings>) {
    let settings = Arc::new(FakeGlobalSettings::new(w.engine.provider_set()));
    w.engine = w.engine.with_global_settings(settings.clone());
    (w, settings)
}

/// `w` with GitHub's secrets `token` and `other` declared, neither set.
fn with_secrets(mut w: World) -> (World, Arc<SecretService>) {
    let manifest = json!({ "id": "github", "name": "GitHub", "version": "1.0.0", "api": 1,
        "permissions": { "secrets": [
            { "id": "token", "label": "Token", "description": "To call the API." },
            { "id": "other", "label": "Other", "description": "Another." } ] } });
    w.plugins.set_found(Found {
        valid: vec![parse(&manifest.to_string()).unwrap()],
        refused: Default::default(),
    });
    let secrets = Arc::new(SecretService::new(
        Arc::new(MemorySecretStore::new(true)),
        w.plugins.clone(),
        w.sink.clone(),
        w.clock.clone(),
    ));
    w.engine = w.engine.with_secret_names(secrets.clone());
    (w, secrets)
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

fn details(card: &Card) -> &str {
    match &card.body {
        CardBody::Confirmation(data) => &data.details,
        other => panic!("not a confirmation: {other:?}"),
    }
}

/// Every result the model got for the call `id`, in order.
fn results_of(w: &World, id: &str) -> Vec<(String, bool)> {
    w.messages()
        .iter()
        .filter(|m| m.role == Role::Tool)
        .flat_map(|m| m.blocks.iter())
        .filter_map(|b| match b {
            Block::ToolResult {
                tool_call_id,
                content,
                is_error,
                ..
            } if tool_call_id.0 == id => Some((content.clone(), *is_error)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_flag_another_window_changed_while_the_card_waited_is_shown_on_a_new_card() {
    let (w, settings) = with_settings(world());
    let input = json!({ "experimental": { "mcpServers": false },
        "general": { "autoTitle": false } });
    w.provider.push_tool_call("toolu_1", GLOBAL, input);
    w.provider.push_text("Set.");
    let run = w.send("Stop titling, and keep MCP servers off.");
    let first = w.pending_card();
    assert!(
        !details(&first).contains("mcpServers"),
        "{}",
        details(&first)
    );

    // Another window turns MCP servers on while the card waits.
    block_on(settings.set_flag(ExperimentalFlag::McpServers, true)).unwrap();
    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let again = w.pending_card();
    assert_ne!(again.id, first.id);
    for row in [
        "| experimental.mcpServers | on | off |",
        "| general.autoTitle | on | off |",
    ] {
        assert!(details(&again).contains(row), "{row}: {}", details(&again));
    }
    assert!(
        settings.flags().mcp_servers,
        "the other window's change stands"
    );
    assert_eq!(settings.applied(), ["flag mcpServers on"]);

    confirm(&w);
    assert!(!settings.flags().mcp_servers);
    assert_eq!(
        settings.applied(),
        ["flag mcpServers on", "flag mcpServers off", "general"]
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
}

#[test]
fn a_step_satisfied_while_the_card_waited_is_dropped_without_a_new_card() {
    let (w, settings) = with_settings(world());
    let input = json!({ "experimental": { "mcpServers": true },
        "general": { "autoTitle": false } });
    w.provider.push_tool_call("toolu_1", GLOBAL, input);
    w.provider.push_text("Set.");
    let run = w.send("Turn MCP servers on and stop titling.");
    block_on(settings.set_flag(ExperimentalFlag::McpServers, true)).unwrap();
    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.cards().len(), 1, "{:?}", w.cards());
    assert_eq!(settings.applied(), ["flag mcpServers on", "general"]);
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Papote's settings changed: general.autoTitle on → off.".into(),
            false
        )
    );
}

#[test]
fn an_area_the_level_denies_once_the_card_is_answered_is_refused() {
    let (w, levels) = custom_world(&[("settings.change:general", State::Ask)]);
    let (w, settings) = with_settings(w);
    w.provider.push_tool_call(
        "toolu_1",
        GLOBAL,
        json!({ "general": { "autoTitle": false } }),
    );
    w.provider.push_text("Refused.");
    let run = w.send("Stop titling.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    // The person's level, saved again while the card waits: the plan is the card's.
    let deny = custom(&[("settings.change:general", State::Deny)]);
    block_on(levels.save_level(&w.scope(), &deny)).unwrap();
    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(settings.applied().is_empty());
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "refused by the agent's approval level: it may not change Papote's general settings"
                .into(),
            true
        )
    );
}

#[test]
fn a_call_id_reused_with_other_arguments_does_not_run_under_the_first_answer() {
    let (w, settings) = with_settings(world());
    w.provider.push_tool_call(
        "toolu_1",
        GLOBAL,
        json!({ "general": { "autoTitle": false } }),
    );
    w.provider.push_tool_call(
        "toolu_1",
        GLOBAL,
        json!({ "experimental": { "mcpServers": true } }),
    );
    w.provider.push_text("Done.");
    let run = w.send("Stop titling, then turn MCP servers on.");
    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(settings.applied(), ["general"]);
    assert!(!settings.flags().mcp_servers);
    let results = results_of(&w, "toolu_1");
    assert_eq!(results.len(), 2, "{results:?}");
    assert!(!results[0].1, "{results:?}");
    assert!(
        results[1].1 && results[1].0.contains("was already used in this turn"),
        "{results:?}"
    );
}

#[test]
fn a_secret_set_while_the_card_waited_is_not_removed_under_it() {
    let (w, levels) = custom_world(&[]);
    let (w, secrets) = with_secrets(w);
    let input = json!({
        "riskSizes": { "rows": [ { "item": "program:bash", "size": "small" } ] },
        "secrets": { "remove": [ { "plugin": "github", "id": "other" } ] }
    });
    w.provider.push_tool_call("toolu_1", SECURITY, input);
    w.provider.push_text("Set.");
    let run = w.send("Shrink bash, and drop the other GitHub secret if it is set.");
    let first = w.pending_card();
    assert!(!details(&first).contains("secret:github/other"));

    // The person types a value in Settings while the card waits.
    block_on(secrets.set("github", "other", &SecretText::new("VALUE"))).unwrap();
    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let again = w.pending_card();
    assert_ne!(again.id, first.id);
    assert!(
        details(&again).contains("secret:github/other"),
        "{}",
        details(&again)
    );
    assert!(
        details(&again).contains("program:bash"),
        "{}",
        details(&again)
    );
    assert_eq!(
        block_on(levels.risk_sizes()).unwrap(),
        None,
        "nothing applied"
    );
    let listed = block_on(secrets.plugin_secrets("github")).unwrap();
    assert_eq!(listed.secrets[1].set, Some(true));

    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(block_on(levels.risk_sizes()).unwrap().is_some());
    let listed = block_on(secrets.plugin_secrets("github")).unwrap();
    assert_eq!(listed.secrets[1].set, Some(false));
}

#[test]
fn a_security_area_the_level_denies_once_the_card_is_answered_is_refused() {
    let (w, levels) = custom_world(&[]);
    let (w, _secrets) = with_secrets(w);
    let input = json!({ "riskSizes": { "rows": [ { "item": "program:bash", "size": "small" } ] } });
    w.provider.push_tool_call("toolu_1", SECURITY, input);
    w.provider.push_text("Refused.");
    let run = w.send("Shrink bash.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let deny = custom(&[("settings.change:riskSizes", State::Deny)]);
    block_on(levels.save_level(&w.scope(), &deny)).unwrap();
    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(block_on(levels.risk_sizes()).unwrap(), None);
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(
        is_error && text.starts_with("refused by the agent's approval level"),
        "{text}"
    );
}

#[test]
fn a_line_the_card_counted_without_showing_that_changed_meanwhile_asks_again() {
    // 31 rows ask and the last allows; the call allows all 32, so the card shows 30 changes
    // and counts one more.
    let name = |n: usize| format!("tool:demo.t{n:02}");
    let rows: Vec<(String, State)> = (0..32)
        .map(|n| (name(n), if n == 31 { State::Allow } else { State::Ask }))
        .collect();
    let borrowed: Vec<(&str, State)> = rows.iter().map(|(i, s)| (i.as_str(), *s)).collect();
    let (w, levels) = custom_world(&borrowed);
    // Only most important's own `network:*` row kept, so only the 32 rows change.
    let all: Vec<_> = (0..32)
        .map(|n| json!({ "item": name(n), "state": "allow" }))
        .chain([json!({ "item": "network:*", "state": "ask" })])
        .collect();
    let input = json!({ "approvalLevels": { "levels": [ { "id": "custom", "rules": all } ] } });
    w.provider.push_tool_call("toolu_1", SECURITY, input);
    w.provider.push_text("Set.");
    let run = w.send("Allow every demo tool.");
    let first = w.pending_card();
    assert!(
        details(&first).contains("and 1 more"),
        "{}",
        details(&first)
    );

    // Meanwhile row 30 is allowed and row 31 denied: the card's text would read the same.
    let mut edited = borrowed.clone();
    edited[30].1 = State::Allow;
    edited[31].1 = State::Deny;
    block_on(levels.save_level(&w.scope(), &custom(&edited))).unwrap();
    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let again = w.pending_card();
    assert_ne!(again.id, first.id, "the hidden change is asked again");
    let saved = block_on(levels.levels(&w.scope())).unwrap();
    let custom_now = saved.iter().find(|l| l.id == "custom").unwrap();
    assert_eq!(custom_now.rules[31].state, State::Deny, "nothing applied");

    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let saved = block_on(levels.levels(&w.scope())).unwrap();
    let custom_now = saved.iter().find(|l| l.id == "custom").unwrap();
    assert!(
        custom_now.rules[..32]
            .iter()
            .all(|r| r.state == State::Allow)
    );
    assert_eq!(custom_now.rules[32].state, State::Ask, "network:* kept");
}

#[test]
fn a_model_named_alone_that_resolves_to_another_provider_is_shown_on_a_new_card() {
    let mut w = world();
    let other = Arc::new(ScriptedProvider::named("other"));
    w.engine = Engine::new(
        Ports {
            store: w.store.clone(),
            providers: Providers::new(w.provider.clone(), "fake-model")
                .with(other, "fake-small")
                .into(),
            plugins: w.plugins.clone(),
            clock: w.clock.clone(),
            ids: w.ids.clone(),
            sink: w.sink.clone(),
        },
        config(),
    )
    .with_levels(super::asking_default());
    let input = json!({ "agent": "assistant", "model": "fake-small" });
    w.provider.push_tool_call("toolu_1", AGENT, input);
    w.provider.push_text("Set.");
    let run = w.send("Run the Assistant on the small model.");
    let first = w.pending_card();
    assert!(
        details(&first).contains("| provider | inherited (fake) | fake |"),
        "{}",
        details(&first)
    );

    // The workspace's agents move to `other`, which offers the same model, while it waits.
    let general: AgentDefault = serde_json::from_value(json!({ "provider": "other" })).unwrap();
    block_on(w.engine.set_general_agent_default(&w.slug, Some(general))).unwrap();
    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let again = w.pending_card();
    assert_ne!(again.id, first.id);
    assert!(
        details(&again).contains("| provider | inherited (other) | other |"),
        "{}",
        details(&again)
    );
    let saved = |w: &World| {
        block_on(w.engine.workspace_snapshot(&w.slug))
            .unwrap()
            .agent_defaults
            .get("assistant")
            .cloned()
            .flatten()
    };
    assert_eq!(saved(&w), None, "nothing applied");

    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    let d: AgentDefault =
        serde_json::from_value(json!({ "provider": "other", "model": "fake-small" })).unwrap();
    assert_eq!(saved(&w), Some(d));
}

#[test]
fn an_agent_default_the_level_denies_once_the_card_is_answered_is_refused() {
    let (w, levels) = custom_world(&[("settings.change:agentDefaults", State::Ask)]);
    w.provider.push_tool_call(
        "toolu_1",
        AGENT,
        json!({ "agent": "assistant", "effort": "max" }),
    );
    w.provider.push_text("Refused.");
    let run = w.send("Give the Assistant the most effort.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    let deny = custom(&[("settings.change:agentDefaults", State::Deny)]);
    block_on(levels.save_level(&w.scope(), &deny)).unwrap();
    confirm(&w);
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "refused by the agent's approval level: it may not change the agents' defaults here"
                .into(),
            true
        )
    );
}
