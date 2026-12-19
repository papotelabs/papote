//! A conversation's agent, provider, model and effort: chosen at creation, changed at any
//! time, and never written back by a turn still running. What a running turn takes of a change
//! at once is [`super::hot_switch`]'s.

use super::{World, both, config, world};
use crate::choice::{ChoicePatch, Effort};
use crate::engine::{Engine, EngineError, Ports};
use crate::fakes::{Script, ScriptedProvider, block_on};
use crate::provider::ProviderEvent;
use crate::providers::Providers;
use crate::view::{PatchOp, Topic};
use serde_json::json;
use std::sync::Arc;

fn patch(v: serde_json::Value) -> ChoicePatch {
    serde_json::from_value(v).unwrap()
}

/// An engine over the world's ports with a second provider, `other`.
fn with_other(w: &World) -> (Engine, Arc<ScriptedProvider>) {
    let other = Arc::new(ScriptedProvider::named("other"));
    let engine = Engine::new(
        Ports {
            store: w.store.clone(),
            providers: Providers::new(w.provider.clone(), "fake-model")
                .with(other.clone(), "fake-small")
                .into(),
            plugins: w.plugins.clone(),
            clock: w.clock.clone(),
            ids: w.ids.clone(),
            sink: w.sink.clone(),
        },
        config(),
    );
    (engine, other)
}

#[test]
fn a_new_conversation_runs_the_assistant_on_the_default_provider() {
    let w = world();
    let c = w.conversation();
    assert_eq!(
        (
            c.agent.as_str(),
            c.provider.as_str(),
            c.model.as_str(),
            c.effort
        ),
        ("assistant", "fake", "fake-model", None)
    );
    let chosen = block_on(w.engine.create_conversation(
        Some(&w.slug),
        &patch(json!({ "model": "fake-small", "effort": "low" })),
    ))
    .unwrap();
    assert_eq!(
        (chosen.model.as_str(), chosen.effort),
        ("fake-small", Some(Effort::Low))
    );
    let refused = block_on(
        w.engine
            .create_conversation(None, &patch(json!({ "provider": "openai" }))),
    );
    assert!(matches!(refused, Err(EngineError::Invalid(m)) if m.contains("openai")));
}

#[test]
fn a_change_is_saved_published_and_used_by_the_next_turn() {
    let w = world();
    let changed = block_on(w.engine.choose(&w.conv, &patch(json!({ "effort": "max" })))).unwrap();
    assert_eq!(changed.effort, Some(Effort::Max));
    assert_eq!(w.conversation().effort, Some(Effort::Max));
    let published = w.sink.ops().into_iter().any(|(t, op)| {
        t == Topic::Conversations
            && matches!(op, PatchOp::Set { ref value, .. } if value["effort"] == "max")
    });
    assert!(published, "other views see the change");
    assert!(!w.engine.effort_ignored(&changed));

    w.provider.push_text("Hello.");
    w.send("Hi");
    assert_eq!(w.provider.requests()[0].effort, Some(Effort::Max));
    assert_eq!(w.provider.requests()[0].model, "fake-model");
}

#[test]
fn an_effort_the_model_does_not_take_is_kept_but_not_sent() {
    let w = world();
    let conv = block_on(w.engine.choose(
        &w.conv,
        &patch(json!({ "model": "fake-small", "effort": "high" })),
    ))
    .unwrap();
    assert!(w.engine.effort_ignored(&conv));
    w.provider.push_text("Hello.");
    w.send("Hi");
    let sent = &w.provider.requests()[0];
    assert_eq!((sent.model.as_str(), sent.effort), ("fake-small", None));
    assert_eq!(
        w.conversation().effort,
        Some(Effort::High),
        "kept for a model that takes it"
    );
}

#[test]
fn unknown_values_are_refused_and_nothing_changes() {
    let w = world();
    for bad in [
        json!({ "provider": "openai" }),
        json!({ "model": "gpt-9" }),
        json!({ "agent": "git.engineer" }),
    ] {
        let err = block_on(w.engine.choose(&w.conv, &patch(bad))).unwrap_err();
        assert!(matches!(err, EngineError::Invalid(_)), "{err}");
    }
    assert_eq!(w.conversation().model, "fake-model");
}

#[test]
fn another_provider_runs_the_next_turn() {
    let w = world();
    let (engine, other) = with_other(&w);
    let options = engine.choice_options();
    let ids: Vec<_> = options.providers.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["fake", "other"]);
    assert_eq!(options.agents[0].name, "assistant");

    let conv = block_on(engine.choose(&w.conv, &patch(json!({ "provider": "other" })))).unwrap();
    assert_eq!(
        conv.model, "fake-model",
        "kept: the new provider offers it too"
    );
    other.push_text("From the other one.");
    let run = block_on(engine.send(&w.conv, "Hi")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    assert_eq!(other.requests().len(), 1);
    assert!(w.provider.requests().is_empty());
}

#[test]
fn a_change_during_a_model_call_leaves_that_call_and_is_not_overwritten() {
    let w = world();
    w.provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "Hm".into(),
        ))]));
    let run = block_on(w.engine.send(&w.conv, "Think.")).unwrap();
    let change = async {
        let first = w
            .engine
            .choose(&w.conv, &patch(json!({ "model": "fake-small" })))
            .await;
        let second = w
            .engine
            .choose(&w.conv, &patch(json!({ "effort": "low" })))
            .await;
        let stopped = w.engine.stop(&w.conv).await;
        (first, second, stopped)
    };
    let (driven, (first, second, stopped)) = both(w.engine.drive(&run), change);
    driven.unwrap();
    first.unwrap();
    let second = second.unwrap();
    assert_eq!(stopped.unwrap(), Some(run));
    assert_eq!(
        (second.model.as_str(), second.effort),
        ("fake-small", Some(Effort::Low)),
        "the second change builds on the first"
    );
    assert_eq!(
        w.provider.requests()[0].model,
        "fake-model",
        "the call already sent kept its own"
    );
    let saved = w.conversation();
    assert_eq!(
        (saved.model.as_str(), saved.effort),
        ("fake-small", Some(Effort::Low))
    );

    w.provider.push_text("Done.");
    w.send("Again.");
    assert_eq!(w.provider.requests()[1].model, "fake-small");
}

#[test]
fn a_conversation_on_a_provider_no_longer_configured_fails_its_turn() {
    let w = world();
    let (engine, _other) = with_other(&w);
    block_on(engine.choose(&w.conv, &patch(json!({ "provider": "other" })))).unwrap();
    // `w.engine` has only `fake`, as after a restart without the other provider.
    let run = block_on(w.engine.send(&w.conv, "Hi")).unwrap();
    block_on(w.engine.drive(&run)).unwrap();
    let card = w.pending_card();
    assert!(matches!(card.body, crate::card::CardBody::TurnFailed(_)));
    assert!(
        card.fallback.contains("\"other\" is not configured"),
        "{}",
        card.fallback
    );
}

#[test]
fn a_replaced_set_reaches_the_chip_and_the_next_turn_at_once() {
    let w = world();
    let (engine, other) = with_other(&w);
    block_on(engine.choose(&w.conv, &patch(json!({ "provider": "other" })))).unwrap();
    // As Detect does when `other` is gone: the whole set is replaced, no restart.
    engine
        .provider_set()
        .replace(Providers::new(w.provider.clone(), "fake-model"));
    let ids: Vec<_> = engine
        .choice_options()
        .providers
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(ids, ["fake"]);
    let run = block_on(engine.send(&w.conv, "Hi")).unwrap();
    block_on(engine.drive(&run)).unwrap();
    assert!(other.requests().is_empty());
    let card = w.pending_card();
    assert!(card.fallback.contains("\"other\" is not configured"));
}
