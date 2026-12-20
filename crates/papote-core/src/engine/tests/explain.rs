//! The Explain button of a card: a hidden model call, no tools, nothing saved but its cost.

use super::auto_title::Demo;
use super::{config, world};
use crate::engine::explain::EXPLAIN_SYSTEM;
use crate::engine::{Engine, EngineError, Ports};
use crate::fakes::{Script, ScriptedProvider, block_on};
use crate::ids::ConversationId;
use crate::message::Block;
use crate::provider::{ProviderError, ProviderErrorKind, ProviderEvent, Usage};
use crate::providers::Providers;
use crate::store::Store;
use std::sync::Arc;

/// A call answering `text`, billed a thousand input tokens: a thousand micros.
fn answer(text: &str) -> Vec<Result<ProviderEvent, ProviderError>> {
    vec![
        Ok(ProviderEvent::TextDelta(text.into())),
        Ok(ProviderEvent::Usage(Usage {
            input_tokens: 1_000,
            ..Usage::default()
        })),
        Ok(ProviderEvent::Finished("end_turn".into())),
    ]
}

#[test]
fn a_card_is_explained_by_a_call_with_no_tools_and_nothing_is_saved_but_its_cost() {
    let w = world();
    w.provider.push_text("Done.");
    w.send("Please remove the logs");
    let before = (
        w.messages(),
        block_on(w.store.conversations(&w.slug)).unwrap().len(),
        w.sink.ops().len(),
    );
    let cost = w.conversation().cost_micros;

    w.provider
        .push(Script::Stream(answer("  It asks to delete files.  ")));
    let text = block_on(w.engine.explain_card(&w.conv, "Allow `rm logs`?")).unwrap();
    assert_eq!(text, "It asks to delete files.");

    let request = w.provider.requests().pop().unwrap();
    assert_eq!(request.system, EXPLAIN_SYSTEM);
    assert!(request.tools.is_empty());
    assert_eq!(request.max_tokens, 1024);
    let Block::Text { text: prompt } = &request.messages[0].blocks[0] else {
        panic!("a text block expected");
    };
    assert!(prompt.contains("Please remove the logs"), "{prompt}");
    assert!(
        prompt.contains("<card>\nAllow `rm logs`?\n</card>"),
        "{prompt}"
    );

    // Nothing was saved or published, but the cost.
    assert_eq!(w.messages(), before.0);
    let listed = block_on(w.store.conversations(&w.slug)).unwrap().len();
    assert_eq!(listed, before.1);
    assert!(
        w.sink.ops().len() > before.2,
        "the conversation's cost was published"
    );
    assert_eq!(w.conversation().cost_micros, cost + 1_000);
}

#[test]
fn an_unknown_conversation_a_failed_call_and_an_empty_answer_are_errors() {
    let w = world();
    let other = ConversationId::parse("c_00000000000000000000000000").unwrap();
    assert!(matches!(
        block_on(w.engine.explain_card(&other, "x")),
        Err(EngineError::NotFound { .. })
    ));

    w.provider.push(Script::Refuse(ProviderError::new(
        ProviderErrorKind::RateLimit,
        "slow down",
    )));
    match block_on(w.engine.explain_card(&w.conv, "x")) {
        Err(EngineError::Provider(m)) => assert!(m.contains("slow down"), "{m}"),
        other => panic!("a provider error expected: {other:?}"),
    }
    assert_eq!(w.conversation().cost_micros, 0);

    w.provider.push(Script::Stream(answer("  ")));
    assert!(matches!(
        block_on(w.engine.explain_card(&w.conv, "x")),
        Err(EngineError::Provider(_))
    ));
}

#[test]
fn the_demo_provider_cannot_explain() {
    let w = world();
    let demo = Arc::new(Demo(ScriptedProvider::default()));
    let engine = Engine::new(
        Ports {
            store: w.store.clone(),
            providers: Providers::new(demo.clone(), "fake-model").into(),
            plugins: w.plugins.clone(),
            clock: w.clock.clone(),
            ids: w.ids.clone(),
            sink: w.sink.clone(),
        },
        config(),
    );
    let conv = block_on(engine.create_conversation(Some(&w.slug), &Default::default())).unwrap();
    match block_on(engine.explain_card(&conv.id, "x")) {
        Err(EngineError::Conflict(m)) => assert!(m.contains("demo"), "{m}"),
        other => panic!("a conflict expected: {other:?}"),
    }
    assert!(demo.0.requests().is_empty());
}
