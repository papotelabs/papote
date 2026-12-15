//! Switching agent in the chip: the new agent's model and effort come through the usual order,
//! except what the person set on the conversation themselves.

use super::World;
use super::agents::{file, start_with, with_agents};
use crate::choice::{ChoicePatch, Effort};
use crate::fakes::block_on;
use serde_json::json;

fn patch(v: serde_json::Value) -> ChoicePatch {
    serde_json::from_value(v).unwrap()
}

fn choose(w: &World, v: serde_json::Value) {
    block_on(w.engine.choose(&w.conv, &patch(v))).unwrap();
}

fn run_of(w: &World) -> (String, Option<Effort>) {
    let c = w.conversation();
    (c.model, c.effort)
}

/// A world with the file agent `small` on `fake/fake-small`, effort low, next to `reviewer`
/// (`fake/fake-model`, high), and a conversation of the Assistant.
fn world_with_small() -> World {
    let (mut w, files) = with_agents();
    files.0.lock().unwrap().push(file(
        ".papote/agents/small.md",
        "---\nname: small\ndescription: d\nmodel: fake/fake-small\neffort: low\n---\nBe small.",
    ));
    start_with(&mut w, "assistant");
    w
}

#[test]
fn switching_agent_applies_the_new_agents_model_and_effort_and_switching_back_resets_them() {
    let w = world_with_small();
    assert_eq!(run_of(&w), ("fake-model".into(), None));
    choose(&w, json!({ "agent": "small" }));
    assert_eq!(run_of(&w), ("fake-small".into(), Some(Effort::Low)));
    assert_eq!(w.conversation().agent, "small");
    choose(&w, json!({ "agent": "reviewer" }));
    assert_eq!(run_of(&w), ("fake-model".into(), Some(Effort::High)));
    choose(&w, json!({ "agent": "assistant" }));
    assert_eq!(run_of(&w), ("fake-model".into(), None));
    assert!(!w.conversation().model_chosen && !w.conversation().effort_chosen);
}

#[test]
fn a_model_the_person_set_survives_a_switch_but_the_effort_still_follows() {
    let w = world_with_small();
    choose(&w, json!({ "model": "fake-small" }));
    assert!(w.conversation().model_chosen);
    choose(&w, json!({ "agent": "reviewer" }));
    assert_eq!(run_of(&w), ("fake-small".into(), Some(Effort::High)));
}

#[test]
fn an_effort_the_person_set_survives_a_switch_but_the_model_still_follows() {
    let w = world_with_small();
    choose(&w, json!({ "effort": "max" }));
    choose(&w, json!({ "agent": "small" }));
    assert_eq!(run_of(&w), ("fake-small".into(), Some(Effort::Max)));
    // Back to the provider's default: no longer a choice, so the next agent's effort applies.
    choose(&w, json!({ "effort": null }));
    assert!(!w.conversation().effort_chosen);
    choose(&w, json!({ "agent": "reviewer" }));
    assert_eq!(run_of(&w), ("fake-model".into(), Some(Effort::High)));
}

#[test]
fn a_patch_naming_the_model_with_the_agent_wins_and_counts_as_chosen() {
    let w = world_with_small();
    choose(&w, json!({ "agent": "small", "model": "fake-model" }));
    assert_eq!(run_of(&w), ("fake-model".into(), Some(Effort::Low)));
    assert!(w.conversation().model_chosen);
    choose(&w, json!({ "agent": "assistant" }));
    assert_eq!(run_of(&w).0, "fake-model");
}

#[test]
fn a_conversation_created_with_a_model_has_chosen_it() {
    let (w, _) = with_agents();
    let made = block_on(w.engine.create_conversation(
        Some(&w.slug),
        &patch(json!({ "agent": "reviewer", "model": "fake-small" })),
    ))
    .unwrap();
    assert!(made.model_chosen && !made.effort_chosen);
    let plain = block_on(
        w.engine
            .create_conversation(Some(&w.slug), &patch(json!({}))),
    )
    .unwrap();
    assert!(!plain.model_chosen && !plain.effort_chosen);
}

#[test]
fn another_agent_is_not_told_it_is_the_assistant() {
    let (mut w, _) = with_agents();
    start_with(&mut w, "reviewer");
    w.provider.push_text("Ok.");
    w.send("Hi");
    let system = w.provider.requests().pop().unwrap().system;
    assert!(!system.contains("Assistant of Papote"), "{system}");
    assert!(system.contains("Review the code"), "{system}");
}

#[test]
fn an_agent_asking_for_a_tier_runs_the_model_mapped_on_its_provider() {
    use crate::agent_file::Tier;
    use crate::tiers::{SavedTier, TierUse};
    let (mut w, files) = with_agents();
    files.0.lock().unwrap().push(file(
        ".papote/agents/quick.md",
        "---\nname: quick\ndescription: d\nmodel: haiku\n---\nBe quick.",
    ));
    // The fake provider's models carry no family name: nothing is mapped, so the step is
    // skipped (the launch default runs) and Settings › Agents is told.
    start_with(&mut w, "quick");
    assert_eq!(run_of(&w).0, "fake-model");
    let rows = block_on(w.engine.agent_defaults(&w.slug)).unwrap();
    let quick = rows.iter().find(|r| r.name == "quick").unwrap();
    let unmapped = TierUse {
        asked: Tier::Fast,
        provider: "fake".into(),
        used: None,
    };
    assert_eq!(quick.tier.as_ref(), Some(&unmapped));
    // Mapped in Settings › Providers & models: new conversations of it take that model, and so
    // does a switch to it.
    w.engine.provider_set().replace_saved_tiers(vec![SavedTier {
        provider: "fake".into(),
        tier: Tier::Fast,
        model: "fake-small".into(),
    }]);
    start_with(&mut w, "quick");
    assert_eq!(run_of(&w).0, "fake-small");
    start_with(&mut w, "assistant");
    choose(&w, json!({ "agent": "quick" }));
    assert_eq!(run_of(&w).0, "fake-small");
    let rows = block_on(w.engine.agent_defaults(&w.slug)).unwrap();
    let quick = rows.iter().find(|r| r.name == "quick").unwrap();
    assert_eq!(quick.resolved.model, "fake-small");
    assert_eq!(quick.tier.as_ref().and_then(|t| t.used), Some(Tier::Fast));
    assert_eq!(quick.file_tier, Some(Tier::Fast));
    // A default naming a model replaces the tier in `resolved`; the row still says the file's,
    // which a conversation moved to another provider without a model runs there.
    let exact =
        serde_json::from_value(json!({ "provider": "fake", "model": "fake-model" })).unwrap();
    let row = block_on(w.engine.set_agent_default(&w.slug, "quick", Some(exact))).unwrap();
    assert_eq!(
        (row.resolved.model.as_str(), row.tier),
        ("fake-model", None)
    );
    assert_eq!(row.file_tier, Some(Tier::Fast));
    let assistant = rows.iter().find(|r| r.name == "assistant").unwrap();
    assert_eq!(assistant.file_tier, None);
}
