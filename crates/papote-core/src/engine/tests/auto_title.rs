//! The auto title: a model's title replaces the one the first message gave, beside the turn
//! and never over a title set meanwhile; what is not asked; which model writes it.

use super::outside::cc;
use super::outside_fake::Do;
use super::{World, both, world};
use crate::agent_file::{AgentModel, Tier};
use crate::attachment::fixtures::png;
use crate::choice::{Effort, ModelOption, ProviderKind};
use crate::conversation::ConversationState;
use crate::engine::auto_title::{TITLE_BUDGET_MICROS, TITLE_INPUT_MAX, TITLE_SYSTEM};
use crate::engine::{Engine, EngineError, Ports};
use crate::fakes::{Script, ScriptedProvider, block_on};
use crate::general::GeneralSettings;
use crate::ids::RunId;
use crate::message::Block;
use crate::outside::SessionStart;
use crate::path;
use crate::provider::{
    EventStream, ModelPrice, ModelRequest, Provider, ProviderError, ProviderErrorKind,
    ProviderEvent, Usage,
};
use crate::providers::Providers;
use crate::store::{ChangeSet, Store};
use crate::tiers::SavedTier;
use crate::view::{PatchOp, Topic};
use async_trait::async_trait;
use serde_json::json;
use std::sync::Arc;

const FIRST: &str = "How do I fix the runner's restart on Windows?\nIt hangs after a stop.";
const PLACEHOLDER: &str = "How do I fix the runner's restart on Windows?";
const TITLE: &str = "Fix the runner restart";

/// A title's call answering `text`, billed a thousand input tokens: a thousand micros.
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

/// A turn's call answering `Done.`, free.
fn turn_answer() -> Vec<Result<ProviderEvent, ProviderError>> {
    vec![
        Ok(ProviderEvent::TextDelta("Done.".into())),
        Ok(ProviderEvent::Usage(Usage::default())),
        Ok(ProviderEvent::Finished("end_turn".into())),
    ]
}

/// Sends the first message: the turn is saved, not driven yet.
fn first(w: &World) -> RunId {
    let run = block_on(w.engine.send(&w.conv, FIRST)).unwrap();
    assert_eq!(w.conversation().title, PLACEHOLDER);
    run
}

fn titled(w: &World, run: &RunId) -> Result<Option<String>, EngineError> {
    block_on(w.engine.auto_title(run))
}

fn with_settings(mut w: World, settings: GeneralSettings) -> World {
    w.engine = w.engine.with_general_source(Arc::new(settings));
    w
}

/// The text of the one message a title's call was sent.
fn prompt_of(request: &ModelRequest) -> String {
    assert_eq!(request.messages.len(), 1);
    match &request.messages[0].blocks[..] {
        [Block::Text { text }] => text.clone(),
        other => panic!("one text block expected: {other:?}"),
    }
}

#[test]
fn the_models_title_replaces_the_first_lines_and_is_published_as_a_rename() {
    let w = world();
    let run = first(&w);
    w.provider
        .push(Script::Stream(answer(" \"Fix the runner restart.\" ")));
    assert_eq!(titled(&w, &run), Ok(Some(TITLE.into())));

    let conv = w.conversation();
    assert_eq!(conv.title, TITLE);
    // Its cost counts in the conversation, as a compaction's does; the turn is untouched.
    assert_eq!(conv.cost_micros, 1_000);
    assert_eq!(w.turn(&run).cost_micros, 0);
    assert_eq!(conv.state, ConversationState::Working);
    let key = conv.id.to_string();
    let ops = w.sink.ops();
    let header = PatchOp::set(path!["conversations", key.as_str()], &conv);
    assert!(ops.contains(&(Topic::Conversations, header.clone())));
    assert!(ops.contains(&(Topic::Workspace(w.slug.clone()), header)));
    assert!(ops.contains(&(w.topic(), PatchOp::set(path!["conversation"], &conv))));

    // One call: no tools, low effort, a line of output, the message between its marks. No
    // tier is mapped on the fake provider: the conversation's own model writes it.
    let request = &w.provider.requests()[0];
    assert_eq!(request.model, "fake-model");
    assert_eq!(request.system, TITLE_SYSTEM);
    assert!(request.tools.is_empty());
    assert_eq!(request.effort, Some(Effort::Low));
    assert_eq!(request.max_tokens, 256);
    let prompt = prompt_of(request);
    assert!(
        prompt.starts_with(&format!("<first_message>\n{FIRST}\n</first_message>")),
        "{prompt}"
    );

    // The turn then runs on the conversation as saved; asked again, nothing happens.
    w.provider.push_text("Done.");
    block_on(w.engine.drive(&run)).unwrap();
    assert_eq!(w.conversation().title, TITLE);
    assert_eq!(w.conversation().cost_micros, 1_000);
    assert_eq!(titled(&w, &run), Ok(None));
    assert_eq!(w.provider.requests().len(), 2);
}

#[test]
fn a_long_first_message_is_cut_for_the_title() {
    let w = world();
    let long = "é".repeat(TITLE_INPUT_MAX + 500);
    let run = block_on(w.engine.send(&w.conv, &long)).unwrap();
    w.provider.push(Script::Stream(answer("Many accents")));
    assert_eq!(titled(&w, &run), Ok(Some("Many accents".into())));
    let prompt = prompt_of(&w.provider.requests()[0]);
    assert_eq!(prompt.matches('é').count(), TITLE_INPUT_MAX);
}

#[test]
fn titles_lose_their_markdown_marks_but_the_persons_stays_as_typed() {
    let w = world();
    let text = "**Git PRs, cleanup & status report**\nThen `git status`.";
    let run = block_on(w.engine.send(&w.conv, text)).unwrap();
    assert_eq!(w.conversation().title, "Git PRs, cleanup & status report");
    w.provider.push(Script::Stream(answer(
        "Recovering *The Message* save progress analysis",
    )));
    let title = "Recovering The Message save progress analysis";
    assert_eq!(titled(&w, &run), Ok(Some(title.into())));
    assert_eq!(w.conversation().title, title);

    w.provider.push_text("Done.");
    block_on(w.engine.drive(&run)).unwrap();
    let typed = "**Mine**, *as typed*";
    let renamed = block_on(w.engine.rename_conversation(&w.conv, typed)).unwrap();
    assert_eq!(renamed.title, typed);
    assert_eq!(w.conversation().title, typed);
}

#[test]
fn while_the_turn_runs_the_loop_is_handed_the_title_and_saves_it() {
    let w = world();
    let run = first(&w);
    // The turn's call waits once before it answers: the title's call gets in meanwhile.
    w.provider.push(Script::Paused(turn_answer()));
    w.provider.push(Script::Stream(answer(TITLE)));
    let (driven, given) = both(w.engine.drive(&run), w.engine.auto_title(&run));
    driven.unwrap();
    assert_eq!(given, Ok(Some(TITLE.into())));

    // The title alone was published at once, on the three topics a header goes to.
    let key = w.conv.to_string();
    let ops = w.sink.ops();
    let in_list = PatchOp::set(path!["conversations", key.as_str(), "title"], &TITLE);
    assert!(ops.contains(&(
        w.topic(),
        PatchOp::set(path!["conversation", "title"], &TITLE)
    )));
    assert!(ops.contains(&(Topic::Conversations, in_list.clone())));
    assert!(ops.contains(&(Topic::Workspace(w.slug.clone()), in_list)));
    // The loop's saves carried it, with its cost: none wrote the first line back.
    let conv = w.conversation();
    assert_eq!((conv.title.as_str(), conv.cost_micros), (TITLE, 1_000));
    assert_eq!(conv.state, ConversationState::YourTurn);
    assert_eq!(w.turn(&run).cost_micros, 0, "not the turn's cost");
    let last = ops.iter().rev().find(|(topic, op)| {
        topic == &w.topic() && op == &PatchOp::set(path!["conversation"], &conv)
    });
    assert!(last.is_some(), "the header as saved was published");
}

#[test]
fn a_turn_stopped_after_the_title_was_handed_over_keeps_it() {
    let w = world();
    let run = first(&w);
    w.provider
        .push(Script::Hang(vec![Ok(ProviderEvent::TextDelta(
            "Hm".into(),
        ))]));
    w.provider.push(Script::Stream(answer(TITLE)));
    let beside = async {
        let given = w.engine.auto_title(&run).await;
        (given, w.engine.stop(&w.conv).await)
    };
    let (driven, (given, stopped)) = both(w.engine.drive(&run), beside);
    driven.unwrap();
    assert_eq!(given, Ok(Some(TITLE.into())));
    assert_eq!(stopped.unwrap(), Some(run));
    let conv = w.conversation();
    assert_eq!((conv.title.as_str(), conv.cost_micros), (TITLE, 1_000));
}

#[test]
fn a_failed_call_or_an_answer_that_is_no_title_keeps_the_first_line() {
    let refused = ProviderError::new(ProviderErrorKind::RateLimit, "slow down");
    let cut = vec![
        Ok(ProviderEvent::TextDelta("Fix".into())),
        Err(ProviderError::new(
            ProviderErrorKind::Unavailable,
            "cut off",
        )),
    ];
    for (script, says) in [
        (Script::Refuse(refused), "slow down"),
        (Script::Stream(cut), "cut off"),
    ] {
        let w = world();
        let run = first(&w);
        let published = w.sink.ops().len();
        w.provider.push(script);
        match titled(&w, &run) {
            Err(EngineError::Provider(m)) => assert!(m.contains(says), "{m}"),
            other => panic!("a provider error expected: {other:?}"),
        }
        assert_eq!(w.conversation().title, PLACEHOLDER);
        assert_eq!(w.conversation().cost_micros, 0);
        assert_eq!(w.sink.ops().len(), published);
        // The turn is none the worse.
        w.provider.push_text("Done.");
        block_on(w.engine.drive(&run)).unwrap();
        assert_eq!(w.conversation().state, ConversationState::YourTurn);
    }

    let too_long = "x".repeat(61);
    for bad in ["", "Two\nlines", too_long.as_str()] {
        let w = world();
        let run = first(&w);
        w.provider.push(Script::Stream(answer(bad)));
        match titled(&w, &run) {
            Err(EngineError::Provider(m)) => assert!(m.contains("no title"), "{m}"),
            other => panic!("{bad:?}: a provider error expected: {other:?}"),
        }
        let conv = w.conversation();
        assert_eq!(conv.title, PLACEHOLDER, "{bad:?}");
        // The call was made all the same: its cost counts.
        assert_eq!(conv.cost_micros, 1_000, "{bad:?}");
    }
}

#[test]
fn a_title_the_person_set_meanwhile_is_not_replaced() {
    let w = world();
    let run = first(&w);
    // The title's call is still answering when the turn ends and the person renames.
    w.provider.push(Script::Paused(answer(TITLE)));
    w.provider.push(Script::Stream(turn_answer()));
    let person = async {
        w.engine.drive(&run).await.unwrap();
        w.engine.rename_conversation(&w.conv, "Mine").await
    };
    let (given, renamed) = both(w.engine.auto_title(&run), person);
    assert_eq!(renamed.unwrap().title, "Mine");
    assert_eq!(given, Ok(None));
    let conv = w.conversation();
    assert_eq!(conv.title, "Mine");
    assert_eq!(conv.cost_micros, 1_000, "the call's cost still counts");
}

#[test]
fn a_papote_rename_of_the_same_turn_wins() {
    let w = world();
    let run = first(&w);
    w.provider.push(Script::Paused(answer(TITLE)));
    w.provider
        .push_tool_call("t1", "papote__rename", json!({ "title": "Renamed" }));
    // The turn is still running when the title's answer comes.
    w.provider.push(Script::Paused(turn_answer()));
    let (given, driven) = both(w.engine.auto_title(&run), w.engine.drive(&run));
    driven.unwrap();
    assert_eq!(given, Ok(None));
    let conv = w.conversation();
    assert_eq!(conv.title, "Renamed");
    assert_eq!(conv.cost_micros, 1_000);
    let key = w.conv.to_string();
    let never = PatchOp::set(path!["conversations", key.as_str(), "title"], &TITLE);
    assert!(!w.sink.ops().contains(&(Topic::Conversations, never)));
}

#[test]
fn with_the_setting_off_no_model_is_asked() {
    let off = GeneralSettings {
        auto_title: Some(false),
        ..Default::default()
    };
    let w = with_settings(world(), off);
    let run = first(&w);
    assert_eq!(titled(&w, &run), Ok(None));
    assert!(w.provider.requests().is_empty());
    assert_eq!(w.conversation().title, PLACEHOLDER);
}

#[test]
fn only_a_first_message_with_text_that_gave_the_title_is_asked_for() {
    // Images alone: the title is `Image`, and stays.
    let w = world();
    let image = block_on(w.engine.add_attachment(&w.conv, png(4, 4))).unwrap();
    let sent = block_on(w.engine.send_with(&w.conv, "", &[image.id])).unwrap();
    let run = sent.into_turn().unwrap();
    assert_eq!(titled(&w, &run), Ok(None));
    assert_eq!(w.conversation().title, "Image");

    // A conversation titled when it was made (`papote.call_agent`'s `new`, a learning run).
    let w = world();
    let mut conv = w.conversation();
    conv.title = "Review main.rs".into();
    block_on(w.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
    let run = block_on(w.engine.send(&w.conv, FIRST)).unwrap();
    assert_eq!(titled(&w, &run), Ok(None));
    assert_eq!(w.conversation().title, "Review main.rs");

    // A later turn.
    let w = world();
    w.provider.push_text("Done.");
    w.send(FIRST);
    let before = w.provider.requests().len();
    let run = block_on(w.engine.send(&w.conv, "And on Linux?")).unwrap();
    assert_eq!(titled(&w, &run), Ok(None));
    assert_eq!(w.provider.requests().len(), before);
    assert_eq!(w.conversation().title, PLACEHOLDER);
}

#[test]
fn the_model_set_writes_the_title() {
    // An exact model, which takes no effort: none is sent.
    let exact = GeneralSettings {
        auto_title_model: Some(AgentModel::Exact {
            provider: "fake".into(),
            model: "fake-small".into(),
        }),
        ..Default::default()
    };
    let w = with_settings(world(), exact);
    let run = first(&w);
    w.provider.push(Script::Stream(answer(TITLE)));
    assert_eq!(titled(&w, &run), Ok(Some(TITLE.into())));
    let request = &w.provider.requests()[0];
    assert_eq!(
        (request.model.as_str(), request.effort),
        ("fake-small", None)
    );

    // A tier: the model it is mapped to on the conversation's provider; unmapped, the
    // nearest mapped tier's.
    for (tier, mapped) in [(Tier::Fast, Tier::Fast), (Tier::Fast, Tier::Best)] {
        let w = world();
        w.engine.provider_set().replace_saved_tiers(vec![SavedTier {
            provider: "fake".into(),
            tier: mapped,
            model: "fake-small".into(),
        }]);
        let w = with_settings(
            w,
            GeneralSettings {
                auto_title_model: Some(AgentModel::Tier { tier }),
                ..Default::default()
            },
        );
        let run = first(&w);
        w.provider.push(Script::Stream(answer(TITLE)));
        assert_eq!(titled(&w, &run), Ok(Some(TITLE.into())));
        assert_eq!(w.provider.requests()[0].model, "fake-small", "{mapped:?}");
    }

    // A provider that is not configured: an error, the first line stays.
    let gone = GeneralSettings {
        auto_title_model: Some(AgentModel::Exact {
            provider: "elsewhere".into(),
            model: "m".into(),
        }),
        ..Default::default()
    };
    let w = with_settings(world(), gone);
    let run = first(&w);
    assert!(matches!(titled(&w, &run), Err(EngineError::Invalid(m)) if m.contains("elsewhere")));
    assert!(w.provider.requests().is_empty());
    assert_eq!(w.conversation().title, PLACEHOLDER);
}

#[test]
fn an_outside_agent_writes_the_title_in_a_segment_of_its_own() {
    let w = cc();
    let run = block_on(w.engine.send(&w.conv, FIRST)).unwrap();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text(TITLE),
        Do::Usage(1_000),
        Do::EndStep,
        Do::Finish,
    ]);
    assert_eq!(block_on(w.engine.auto_title(&run)), Ok(Some(TITLE.into())));
    let request = w.agent.requests()[0].clone();
    assert_eq!(request.system, TITLE_SYSTEM);
    assert_eq!(request.agent, "assistant", "the conversation's agent");
    assert!(request.tools.is_empty());
    assert_eq!(request.budget_micros, Some(TITLE_BUDGET_MICROS));
    assert_eq!(request.effort, Some(Effort::Low));
    assert_eq!(request.session, SessionStart::New("s-1".into()));
    assert_eq!(request.working_folder, None);
    assert!(request.prompt.contains(FIRST), "{}", request.prompt);
    let conv = w.conversation();
    assert_eq!(conv.title, TITLE);
    // Priced on the model that ran: a thousand tokens at $1 a million.
    assert_eq!(conv.cost_micros, 1_000);
    // Its session is its own: the conversation has none yet.
    assert_eq!(conv.outside_session, None);
}

/// The demo's kind over a scripted provider.
pub(super) struct Demo(pub(super) ScriptedProvider);

#[async_trait]
impl Provider for Demo {
    fn name(&self) -> &str {
        "demo"
    }
    fn kind(&self) -> ProviderKind {
        ProviderKind::Demo
    }
    fn price(&self, model: &str) -> ModelPrice {
        self.0.price(model)
    }
    fn models(&self) -> Vec<ModelOption> {
        self.0.models()
    }
    async fn stream(&self, request: &ModelRequest) -> Result<Box<dyn EventStream>, ProviderError> {
        self.0.stream(request).await
    }
}

#[test]
fn the_demo_provider_is_not_asked() {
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
        super::config(),
    );
    let conv = block_on(engine.create_conversation(Some(&w.slug), &Default::default())).unwrap();
    let run = block_on(engine.send(&conv.id, FIRST)).unwrap();
    assert_eq!(block_on(engine.auto_title(&run)), Ok(None));
    assert!(demo.0.requests().is_empty());
}
