//! `papote.get_agent_defaults` and `papote.set_agent_defaults`: a change waits on the gate's
//! card, is applied once confirmed and published as the Settings page's is; a decline changes
//! nothing; a level that allows it applies it at once, one that denies it refuses it; an
//! unknown name is refused with the valid ones and shows no card.

use super::confirm_notify::result_of;
use super::request_tool::{custom, world_of};
use super::{World, world};
use crate::agent_default::AgentDefault;
use crate::card::{CardAnswer, CardBody};
use crate::choice::{ApprovalMode, ChoicePatch};
use crate::confirm::{ConfirmChoice, ConfirmSource, ConfirmWhy};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::path;
use crate::permission_items::State;
use crate::view::{PatchOp, Topic};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const SET: &str = "papote__set_agent_defaults";
const GET: &str = "papote__get_agent_defaults";

fn default(v: Value) -> AgentDefault {
    serde_json::from_value(v).unwrap()
}

/// The defaults saved in the world's workspace, by agent.
fn saved(w: &World) -> BTreeMap<String, AgentDefault> {
    block_on(w.engine.workspace_snapshot(&w.slug))
        .unwrap()
        .agent_defaults
        .into_iter()
        .filter_map(|(agent, default)| default.map(|d| (agent, d)))
        .collect()
}

fn answer(w: &World, choice: ConfirmChoice, reason: Option<&str>) {
    let card = w.pending_card();
    let answer = CardAnswer::Confirmation {
        choice,
        reason: reason.map(str::to_owned),
        typed: None,
        pick: None,
        options: None,
    };
    let run = block_on(w.engine.answer_card(&card.id, &answer))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&run)).unwrap();
}

fn never_ask(w: &World) {
    let patch = ChoicePatch {
        approval_mode: Some(ApprovalMode::Never),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
}

#[test]
fn a_change_saved_while_the_call_waits_for_the_workspace_is_kept_beside_its_own() {
    use futures_util::FutureExt;
    let w = world();
    never_ask(&w);
    w.provider.push_tool_call(
        "toolu_1",
        SET,
        json!({ "agent": "assistant", "effort": "low" }),
    );
    w.provider.push_text("Set.");
    let run = block_on(w.engine.send(&w.conv, "Make the Assistant think less.")).unwrap();

    // Another writer holds the workspace: the call waits for it before it reads.
    let held = block_on(w.engine.edit_workspace(&w.slug));
    let mut drive = Box::pin(w.engine.drive(&run));
    assert!(drive.as_mut().now_or_never().is_none(), "the call waits");
    let model = default(json!({ "provider": "fake", "model": "fake-small" }));
    block_on(crate::store::Store::set_agent_default(
        w.store.as_ref(),
        &w.slug,
        "assistant",
        Some(model),
    ))
    .unwrap();
    drop(held);
    block_on(drive).unwrap();

    let both = default(json!({ "provider": "fake", "model": "fake-small", "effort": "low" }));
    assert_eq!(
        saved(&w).get("assistant"),
        Some(&both),
        "neither change lost"
    );
}

#[test]
fn a_change_waits_for_the_card_applies_once_confirmed_and_reaches_the_workspaces_views() {
    let w = world();
    w.provider.push_tool_call(
        "toolu_1",
        SET,
        json!({ "agent": "assistant", "model": "fake-small" }),
    );
    w.provider.push_text("Set.");
    let run = w.send("Run the Assistant on the small model from now on.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert!(saved(&w).is_empty(), "nothing before the answer");
    let card = w.pending_card();
    let CardBody::Confirmation(data) = &card.body else {
        panic!("not a confirmation: {card:?}")
    };
    assert_eq!(data.source, ConfirmSource::Gate);
    assert_eq!(data.why, ConfirmWhy::ChangesWorkspace);
    assert_eq!(data.tool.as_deref(), Some("papote.set_agent_defaults"));
    assert_eq!(data.action, "Change the defaults of the agent assistant");
    assert!(
        data.details
            .contains("| model | inherited (fake-model) | fake-small |"),
        "{}",
        data.details
    );

    answer(&w, ConfirmChoice::Confirm, None);
    let d = default(json!({ "provider": "fake", "model": "fake-small" }));
    assert_eq!(saved(&w).get("assistant"), Some(&d));
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "Defaults of assistant changed: provider inherited (fake) → fake, model inherited \
             (fake-model) → fake-small. A model needs its provider: the provider is set to \
             fake. A new conversation of it now runs on fake/fake-small, the provider's \
             default effort."
                .into(),
            false
        )
    );
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    // As when Settings › Agents saves it: the page lists its rows again on this patch.
    let published = w.sink.ops().into_iter().any(|(t, op)| {
        t == Topic::Workspace(w.slug.clone())
            && op == PatchOp::set(path!["agentDefaults", "assistant"], &d)
    });
    assert!(published, "the workspace's views see the change");
    // New conversations start with it; the one that asked keeps what it runs on.
    let new = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &ChoicePatch::default()),
    )
    .unwrap();
    assert_eq!(new.model, "fake-small");
    assert_eq!(w.conversation().model, "fake-model");
}

#[test]
fn a_decline_changes_nothing() {
    let w = world();
    w.provider.push_tool_call(
        "toolu_1",
        SET,
        json!({ "agent": "assistant", "effort": "max" }),
    );
    w.provider.push_text("Left it.");
    w.send("Give the Assistant the most effort.");
    answer(&w, ConfirmChoice::Decline, Some("Not now."));
    assert!(saved(&w).is_empty());
    assert_eq!(
        result_of(&w, "toolu_1"),
        (
            "The person declined to run papote.set_agent_defaults. Reason: Not now.".into(),
            true
        )
    );
}

#[test]
fn an_unknown_name_is_refused_with_the_valid_ones_and_shows_no_card() {
    let w = world();
    for (id, input) in [
        ("t1", json!({ "agent": "git.engineer", "effort": "low" })),
        ("t2", json!({ "agent": "assistant", "provider": "openai" })),
        ("t3", json!({ "agent": "assistant", "model": "gpt-9" })),
        (
            "t4",
            json!({ "agent": "assistant", "provider": "fake", "model": "gpt-9" }),
        ),
        ("t5", json!({ "agent": "assistant" })),
    ] {
        w.provider.push_tool_call(id, SET, input);
    }
    w.provider.push_text("Cannot.");
    let run = w.send("Change the defaults.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert_eq!(
        result_of(&w, "t1"),
        (
            "unknown agent \"git.engineer\"; the agents of this workspace: assistant, \
             papote.agent-writer, papote.settings, papote.workspace-configurator"
                .into(),
            true
        )
    );
    assert_eq!(
        result_of(&w, "t2"),
        (
            "unknown provider \"openai\"; the providers here: fake".into(),
            true
        )
    );
    assert_eq!(
        result_of(&w, "t3"),
        (
            "unknown model \"gpt-9\"; the models here: fake/fake-model, fake/fake-small".into(),
            true
        )
    );
    assert_eq!(
        result_of(&w, "t4"),
        (
            "provider \"fake\" has no model \"gpt-9\"; its models: fake-model, fake-small".into(),
            true
        )
    );
    assert!(result_of(&w, "t5").0.starts_with("invalid params: "));
    assert!(saved(&w).is_empty());
}

#[test]
fn never_ask_applies_at_once_reads_it_back_and_keeps_the_approval_mode() {
    let w = world();
    never_ask(&w);
    // The person's own, set on the page: a change by the tool keeps it.
    let mode = default(json!({ "approvalMode": "ask-every" }));
    block_on(
        w.engine
            .set_agent_default(&w.slug, "assistant", Some(mode.clone())),
    )
    .unwrap();
    let high = json!({ "agent": "assistant", "effort": "high" });
    w.provider.push_tool_call("t1", SET, high.clone());
    w.provider.push_tool_call("t2", SET, high);
    w.provider.push_tool_call("t3", GET, json!({}));
    w.provider
        .push_tool_call("t4", SET, json!({ "agent": "assistant", "effort": null }));
    w.provider.push_text("Done.");
    let run = w.send("More effort for the Assistant.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert!(w.cards().is_empty(), "{:?}", w.cards());
    assert_eq!(
        result_of(&w, "t1"),
        (
            "Defaults of assistant changed: effort inherited (the provider's default) → high. \
             A new conversation of it now runs on fake/fake-model, effort high. (Not asked: \
             your approval level lets this through.)"
                .into(),
            false
        )
    );
    assert_eq!(
        result_of(&w, "t2"),
        (
            "Nothing to change: the defaults of assistant are already these.".into(),
            false
        )
    );

    let (read, is_error) = result_of(&w, "t3");
    assert!(!is_error, "{read}");
    let read: Value = serde_json::from_str(&read).unwrap();
    let names: Vec<&str> = read["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "assistant",
            "papote.agent-writer",
            "papote.settings",
            "papote.workspace-configurator"
        ]
    );
    let assistant = &read["agents"][0];
    assert_eq!(
        assistant["effort"],
        json!({ "value": "high", "from": "own" })
    );
    assert_eq!(
        assistant["model"],
        json!({ "value": "fake-model", "from": "inherited" })
    );
    assert_eq!(read["providers"][0]["id"], "fake");
    assert_eq!(read["providers"][0]["models"][1]["id"], "fake-small");
    assert_eq!(read["efforts"], json!(["low", "medium", "high", "max"]));
    assert_eq!(
        read["general"],
        json!({
            "approvalLevel": {
                "value": "important-only", "name": "Only most important", "from": "inherited"
            }
        })
    );
    assert_eq!(
        assistant["approvalLevel"],
        json!({ "value": "ask-every", "name": "Ask every", "from": "own" }),
        "the person's own, shown"
    );

    // Back to inherited: what is left of the default is the person's approval mode.
    assert!(!result_of(&w, "t4").1);
    assert_eq!(saved(&w).get("assistant"), Some(&mode));
}

#[test]
fn the_level_judges_it_as_a_change_of_the_agent_defaults_setting() {
    let input = json!({ "agent": "assistant", "effort": "low" });
    // Denied by name, while every other setting may change without asking.
    let deny = custom(&[("settings.change:agentDefaults", State::Deny)]);
    let (w, _) = world_of("helper", "custom", &[deny]);
    w.provider.push_tool_call("t1", SET, input.clone());
    w.provider.push_text("Cannot.");
    let run = w.send("Less effort for the Assistant.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(
        result_of(&w, "t1"),
        (
            "refused by the agent's approval level: it may not change the agents' defaults here"
                .into(),
            true
        )
    );
    assert!(w.cards().is_empty() && saved(&w).is_empty());

    // Asked about any setting: held on the card.
    let ask = custom(&[("settings.change:*", State::Ask)]);
    let (w, _) = world_of("helper", "custom", &[ask]);
    w.provider.push_tool_call("t1", SET, input);
    w.provider.push_text("Waiting.");
    let run = w.send("Less effort for the Assistant.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    answer(&w, ConfirmChoice::Confirm, None);
    assert_eq!(
        saved(&w).get("assistant"),
        Some(&default(json!({ "effort": "low" })))
    );
}
