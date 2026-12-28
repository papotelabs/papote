//! Agent files: the notice line naming the model that ran when the file's model was not
//! available, and the `no-tier-mapped` card when no tier is mapped at all.

use super::World;
use super::agents::{file, start_with, with_agents};
use crate::agent_file::Tier;
use crate::card::{Card, CardAnswer, CardBody, CardStatus, TurnFailedChoice, TurnFailedReason};
use crate::choice::ChoicePatch;
use crate::conversation::{ConversationState, TurnStatus};
use crate::fakes::block_on;
use crate::tiers::SavedTier;

fn world_with(agent: &str, model: &str) -> World {
    let (mut w, files) = with_agents();
    files.0.lock().unwrap().push(file(
        &format!(".papote/agents/{agent}.md"),
        &format!("---\nname: {agent}\ndescription: d\nmodel: {model}\n---\nWork."),
    ));
    start_with(&mut w, agent);
    w
}

fn notices(w: &World) -> Vec<Card> {
    w.cards()
        .into_iter()
        .filter(|c| matches!(c.body, CardBody::Notification(_)))
        .collect()
}

fn map(w: &World, tier: Tier, model: &str) {
    w.engine.provider_set().replace_saved_tiers(vec![SavedTier {
        provider: "fake".into(),
        tier,
        model: model.into(),
    }]);
}

#[test]
fn an_unavailable_exact_model_is_skipped_and_the_notice_names_the_model_that_ran() {
    let w = world_with("ghost", "fake/not-offered");
    w.provider.push_text("Done.");
    w.provider.push_text("Again.");
    let run = w.send("Go.");

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.provider.requests()[0].model, "fake-model");
    let lines = notices(&w);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let CardBody::Notification(data) = &lines[0].body else {
        unreachable!("filtered")
    };
    // The agent by its label; the fake's model has no name of its own, so its id.
    assert_eq!(data.title, "Ghost ran on fake-model");
    let body = data.body.as_deref().unwrap();
    assert!(
        body.contains("fake/not-offered") && body.contains("fake"),
        "{body}"
    );
    assert_eq!(data.action, None);
    // A line, not a card to answer: no status, no pending card, no bell.
    assert_eq!(lines[0].status, None);
    assert_eq!(lines[0].tool_call_id, None);

    // The same words are not repeated by the next turn.
    block_on(w.engine.send(&w.conv, "Once more.")).unwrap();
    assert_eq!(notices(&w).len(), 1);
}

#[test]
fn a_stand_in_tier_is_named_in_the_notice() {
    let mut w = world_with("quick", "haiku");
    // Balanced is mapped, fast is not: it stands in. A conversation made after the mapping.
    map(&w, Tier::Balanced, "fake-small");
    start_with(&mut w, "quick");
    w.provider.push_text("Done.");
    w.send("Go.");

    assert_eq!(w.provider.requests()[0].model, "fake-small");
    let lines = notices(&w);
    assert_eq!(lines.len(), 1, "{lines:?}");
    let CardBody::Notification(data) = &lines[0].body else {
        unreachable!("filtered")
    };
    assert_eq!(data.title, "Quick ran on fake-small");
    let body = data.body.as_deref().unwrap();
    assert!(body.contains("fast") && body.contains("balanced"), "{body}");
    assert!(
        body.contains("Settings › Agents & models › Model tiers"),
        "{body}"
    );
}

#[test]
fn nothing_is_said_when_the_file_gets_what_it_asked() {
    let mut w = world_with("quick", "haiku");
    map(&w, Tier::Fast, "fake-small");
    start_with(&mut w, "quick");
    w.provider.push_text("Done.");
    w.send("Go.");
    assert!(notices(&w).is_empty());

    // An exact model that is offered, and the Assistant (no file): nothing either.
    let mut w = world_with("exact", "fake/fake-small");
    w.provider.push_text("Done.");
    w.send("Go.");
    start_with(&mut w, "assistant");
    w.provider.push_text("Done.");
    w.send("Go.");
    assert!(notices(&w).is_empty());
}

#[test]
fn a_model_the_person_chose_is_not_second_guessed() {
    let w = world_with("ghost", "fake/not-offered");
    let patch = ChoicePatch {
        model: Some("fake-small".into()),
        ..Default::default()
    };
    block_on(w.engine.choose(&w.conv, &patch)).unwrap();
    w.provider.push_text("Done.");
    w.send("Go.");
    assert!(notices(&w).is_empty());
    assert!(
        !w.cards()
            .iter()
            .any(|c| matches!(c.body, CardBody::TurnFailed(_)))
    );
}

fn failed_data(card: &Card) -> &crate::card::TurnFailedData {
    let CardBody::TurnFailed(data) = &card.body else {
        panic!("not turn-failed: {card:?}")
    };
    data
}

#[test]
fn no_tier_mapped_at_all_raises_the_card_and_the_turn_waits_on_it() {
    let w = world_with("quick", "haiku");
    let run = w.send("Go.");

    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    assert_eq!(w.conversation().state, ConversationState::NeedsYou);
    assert!(w.provider.requests().is_empty(), "no model call was made");
    let card = w.pending_card();
    let data = failed_data(&card);
    assert_eq!(data.reason, TurnFailedReason::NoTierMapped);
    assert_eq!(
        (data.provider.as_str(), data.model.as_str()),
        ("fake", "fake-model")
    );
    // The ids stay on the card's fields; the message names the agent by its label.
    assert!(
        data.message.starts_with("Quick asks for the fast tier")
            && data
                .message
                .contains("Settings › Agents & models › Model tiers"),
        "{}",
        data.message
    );
    assert_eq!(card.tool_call_id, None);
    assert!(
        card.fallback.starts_with("Turn failed: no-tier-mapped."),
        "{}",
        card.fallback
    );
    assert!(notices(&w).is_empty());
}

#[test]
fn no_tier_mapped_takes_no_retry_but_switch_model_goes_on() {
    let w = world_with("quick", "haiku");
    let run = w.send("Go.");
    let card = w.pending_card();

    let retry = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::Retry,
        provider: None,
        model: None,
    };
    let refused = block_on(w.engine.answer_card(&card.id, &retry));
    assert!(refused.is_err(), "Retry would find the same");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);

    w.provider.push_text("Done.");
    let switch = CardAnswer::TurnFailed {
        choice: TurnFailedChoice::SwitchModel,
        provider: None,
        model: Some("fake-small".into()),
    };
    let again = block_on(w.engine.answer_card(&card.id, &switch))
        .unwrap()
        .unwrap();
    block_on(w.engine.drive(&again)).unwrap();

    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(w.provider.requests()[0].model, "fake-small");
    let failed: Vec<_> = w
        .cards()
        .into_iter()
        .filter(|c| matches!(c.body, CardBody::TurnFailed(_)))
        .collect();
    assert_eq!(failed.len(), 1, "raised once");
    assert_eq!(failed[0].status, Some(CardStatus::Answered));
}

#[test]
fn stop_on_the_no_tier_mapped_card_ends_the_turn() {
    let w = world_with("quick", "haiku");
    let run = w.send("Go.");
    block_on(w.engine.stop(&w.conv)).unwrap();
    assert_eq!(w.turn(&run).status, TurnStatus::Stopped);
    assert!(w.provider.requests().is_empty());
}
