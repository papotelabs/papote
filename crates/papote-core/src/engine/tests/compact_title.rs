//! The title after a compaction: a model's title replaces the one the conversation has, saved
//! and published with the compaction; what it reads (the summary, else the newest of the
//! record); the failures that keep the title and never the compaction's; what is not asked.

use super::auto_title::Demo;
use super::outside::{Cc, cc};
use super::outside_fake::Do;
use super::{World, both, world};
use crate::agent_file::AgentModel;
use crate::choice::Effort;
use crate::conversation::{CompactedBy, Conversation};
use crate::engine::auto_title::{TITLE_BUDGET_MICROS, TITLE_INPUT_MAX};
use crate::engine::compact_title::{RECORD_INPUT_MAX, RETITLE_SYSTEM};
use crate::engine::{Engine, EngineError, Ports};
use crate::fakes::{Script, ScriptedProvider, block_on};
use crate::general::GeneralSettings;
use crate::message::Block;
use crate::outside::{NativeCompaction, SessionStart};
use crate::path;
use crate::provider::{ModelRequest, ProviderError, ProviderErrorKind, ProviderEvent, Usage};
use crate::providers::Providers;
use crate::view::{PatchOp, Topic};
use std::sync::Arc;

/// The title the first message of [`talked`] gave.
const FIRST_LINE: &str = "First question";
const TITLE: &str = "Fix the runner restart";

/// A call answering `text`, billed a thousand input tokens: a thousand micros.
fn answer(text: &str) -> Script {
    Script::Stream(vec![
        Ok(ProviderEvent::TextDelta(text.into())),
        Ok(ProviderEvent::Usage(Usage {
            input_tokens: 1_000,
            ..Usage::default()
        })),
        Ok(ProviderEvent::Finished("end_turn".into())),
    ])
}

/// A world of two turns answered, free.
fn talked() -> World {
    let w = world();
    w.provider.push_text("One.");
    w.send(FIRST_LINE);
    w.provider.push_text("Two.");
    w.send("Second question");
    assert_eq!(w.conversation().title, FIRST_LINE);
    w
}

fn with_settings(mut w: World, settings: GeneralSettings) -> World {
    w.engine = w.engine.with_general_source(Arc::new(settings));
    w
}

fn compact(w: &World) -> Result<Conversation, EngineError> {
    block_on(w.engine.compact(&w.conv, None))
}

/// The text of the one message a call was sent.
fn prompt_of(request: &ModelRequest) -> String {
    assert_eq!(request.messages.len(), 1);
    match &request.messages[0].blocks[..] {
        [Block::Text { text }] => text.clone(),
        other => panic!("one text block expected: {other:?}"),
    }
}

#[test]
fn a_compaction_retitles_from_its_summary_whatever_the_title_was() {
    let w = talked();
    // The person's own title: compacting replaces it all the same.
    block_on(w.engine.rename_conversation(&w.conv, "Mine")).unwrap();
    let before = w.conversation();
    let published = w.sink.ops().len();
    w.provider
        .push(answer("## Goals\nFix the runner's restart."));
    w.provider.push(answer(" \"Fix the runner restart.\" "));

    let conv = compact(&w).unwrap();

    assert_eq!(conv.title, TITLE);
    assert_eq!(conv.compactions.len(), 1);
    // The record's cost is the summary's; the title's counts in the conversation beside it.
    assert_eq!(conv.compactions[0].cost_micros, 1_000);
    assert_eq!(conv.cost_micros, before.cost_micros + 2_000);
    // One save, one header published: the compaction and the title together.
    assert_eq!(w.conversation(), conv);
    let key = conv.id.to_string();
    let header = PatchOp::set(path!["conversations", key.as_str()], &conv);
    assert_eq!(
        w.sink.ops()[published..],
        [
            (w.topic(), PatchOp::set(path!["conversation"], &conv)),
            (Topic::Conversations, header.clone()),
            (Topic::Workspace(w.slug.clone()), header),
        ]
    );

    // One call after the summary's: no tools, low effort, a line of output, the summary
    // between its marks and not the messages it stands for. No tier is mapped on the fake
    // provider: the conversation's own model writes it.
    let requests = w.provider.requests();
    assert_eq!(requests.len(), 4);
    let request = &requests[3];
    assert_eq!(request.model, "fake-model");
    assert_eq!(request.system, RETITLE_SYSTEM);
    assert!(request.tools.is_empty());
    assert_eq!(request.effort, Some(Effort::Low));
    assert_eq!(request.max_tokens, 256);
    let prompt = prompt_of(request);
    assert!(
        prompt.starts_with(
            "<conversation_so_far>\n## Goals\nFix the runner's restart.\n</conversation_so_far>"
        ),
        "{prompt}"
    );
    assert!(!prompt.contains(FIRST_LINE), "{prompt}");
}

#[test]
fn a_long_summary_is_cut_for_the_title() {
    let w = talked();
    w.provider.push(answer(&"é".repeat(TITLE_INPUT_MAX + 500)));
    w.provider.push(answer(TITLE));
    assert_eq!(compact(&w).unwrap().title, TITLE);
    let prompt = prompt_of(w.provider.requests().last().unwrap());
    assert_eq!(prompt.matches('é').count(), TITLE_INPUT_MAX);
}

#[test]
fn a_compactions_title_loses_its_markdown_marks() {
    let w = talked();
    w.provider.push(answer("S"));
    w.provider
        .push(answer("**Git PRs, cleanup & status report**"));
    let title = "Git PRs, cleanup & status report";
    assert_eq!(compact(&w).unwrap().title, title);
    assert_eq!(w.conversation().title, title);
}

#[test]
fn a_title_call_that_fails_keeps_the_title_and_never_fails_the_compaction() {
    let refused = ProviderError::new(ProviderErrorKind::RateLimit, "slow down");
    let cut = vec![
        Ok(ProviderEvent::TextDelta("Fix".into())),
        Err(ProviderError::new(
            ProviderErrorKind::Unavailable,
            "cut off",
        )),
    ];
    for script in [Script::Refuse(refused), Script::Stream(cut)] {
        let w = talked();
        let before = w.conversation();
        w.provider.push(answer("S"));
        w.provider.push(script);

        let conv = compact(&w).unwrap();

        assert_eq!(conv.title, FIRST_LINE);
        assert_eq!(conv.compactions[0].summary.as_deref(), Some("S"));
        assert_eq!(conv.cost_micros, before.cost_micros + 1_000);
        assert_eq!(w.conversation(), conv);
        assert_eq!(w.provider.requests().len(), 4, "the title was asked for");
    }
}

#[test]
fn an_answer_that_is_no_title_keeps_the_title_and_counts_its_cost() {
    let too_long = "x".repeat(61);
    for bad in ["", "Two\nlines", too_long.as_str(), "****"] {
        let w = talked();
        let before = w.conversation();
        w.provider.push(answer("S"));
        w.provider.push(answer(bad));

        let conv = compact(&w).unwrap();

        assert_eq!(conv.title, FIRST_LINE, "{bad:?}");
        assert_eq!(conv.compactions.len(), 1, "{bad:?}");
        // The call was made all the same: its cost counts, beside the summary's.
        assert_eq!(conv.compactions[0].cost_micros, 1_000, "{bad:?}");
        assert_eq!(conv.cost_micros, before.cost_micros + 2_000, "{bad:?}");
        assert_eq!(w.conversation(), conv, "{bad:?}");
    }
}

#[test]
fn with_the_setting_off_no_title_is_asked() {
    let off = GeneralSettings {
        auto_title: Some(false),
        ..Default::default()
    };
    let w = with_settings(talked(), off);
    w.provider.push(answer("S"));
    // Would be taken for a title, were one asked for.
    w.provider.push(answer(TITLE));

    let conv = compact(&w).unwrap();

    assert_eq!(conv.title, FIRST_LINE);
    assert_eq!(conv.cost_micros, 1_000);
    assert_eq!(w.provider.requests().len(), 3, "the summary's call alone");
}

#[test]
fn the_model_set_for_titles_writes_it() {
    // An exact model, which takes no effort: none is sent.
    let exact = GeneralSettings {
        auto_title_model: Some(AgentModel::Exact {
            provider: "fake".into(),
            model: "fake-small".into(),
        }),
        ..Default::default()
    };
    let w = with_settings(talked(), exact);
    w.provider.push(answer("S"));
    w.provider.push(answer(TITLE));
    assert_eq!(compact(&w).unwrap().title, TITLE);
    let requests = w.provider.requests();
    assert_eq!(requests[2].model, "fake-model", "the summary's");
    assert_eq!(
        (requests[3].model.as_str(), requests[3].effort),
        ("fake-small", None)
    );

    // A provider that is not configured: the compaction stands, the title stays.
    let gone = GeneralSettings {
        auto_title_model: Some(AgentModel::Exact {
            provider: "elsewhere".into(),
            model: "m".into(),
        }),
        ..Default::default()
    };
    let w = with_settings(talked(), gone);
    w.provider.push(answer("S"));
    let conv = compact(&w).unwrap();
    assert_eq!(conv.compactions.len(), 1);
    assert_eq!(conv.title, FIRST_LINE);
    assert_eq!(w.provider.requests().len(), 3);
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
    demo.0.push_text("One.");
    let run = block_on(engine.send(&conv.id, FIRST_LINE)).unwrap();
    block_on(engine.drive(&run)).unwrap();
    demo.0.push_text("S");
    demo.0.push(answer(TITLE));

    let conv = block_on(engine.compact(&conv.id, None)).unwrap();

    assert_eq!(conv.compactions.len(), 1);
    assert_eq!(conv.title, FIRST_LINE);
    assert_eq!(demo.0.requests().len(), 2, "the turn's and the summary's");
}

/// A world whose first turn is answered and whose first message's title is not asked for yet.
fn first_answered() -> (World, crate::ids::RunId) {
    let w = world();
    let run = block_on(w.engine.send(&w.conv, FIRST_LINE)).unwrap();
    w.provider.push_text("One.");
    block_on(w.engine.drive(&run)).unwrap();
    (w, run)
}

#[test]
fn a_first_messages_title_asked_for_afterwards_is_dropped() {
    let (w, run) = first_answered();
    w.provider.push(answer("S"));
    w.provider.push(answer(TITLE));
    assert_eq!(compact(&w).unwrap().title, TITLE);
    let calls = w.provider.requests().len();

    // Would replace nothing, and its call is not even made.
    w.provider.push(answer("From the first message"));
    assert_eq!(block_on(w.engine.auto_title(&run)), Ok(None));
    assert_eq!(w.provider.requests().len(), calls);
    assert_eq!(w.conversation().title, TITLE);
}

#[test]
fn a_first_messages_title_still_being_written_gives_way() {
    let (w, run) = first_answered();
    // The first message's title is still being written when the person compacts.
    w.provider
        .push(Script::Paused(answer_items("From the first message")));
    w.provider.push(answer("S"));
    w.provider.push(answer(TITLE));
    let (late, compacted) = both(w.engine.auto_title(&run), w.engine.compact(&w.conv, None));
    assert_eq!(compacted.unwrap().title, TITLE);
    // It replaces only the first line, which is gone; its cost still counts.
    assert_eq!(late, Ok(None));
    let conv = w.conversation();
    assert_eq!(conv.title, TITLE);
    assert_eq!(conv.cost_micros, 3_000);
    assert_eq!(conv.compactions.len(), 1);
}

/// The items of [`answer`].
fn answer_items(text: &str) -> Vec<Result<ProviderEvent, ProviderError>> {
    match answer(text) {
        Script::Stream(items) => items,
        other => panic!("a stream expected: {other:?}"),
    }
}

/// A conversation on the fake agent with `turns` turns, each answered `said`: it has a
/// session.
fn cc_talked(turns: usize, said: &'static str) -> Cc {
    let w = cc();
    for n in 1..=turns {
        w.agent.script(vec![
            Do::Start("claude-ran"),
            Do::Step,
            Do::Text(said),
            Do::EndStep,
            Do::Finish,
        ]);
        w.send(&format!("Question {n}"));
    }
    assert!(w.conversation().outside_session.is_some());
    w
}

/// The agent's own compaction succeeds, for `cost_micros`.
fn native(w: &Cc, cost_micros: u64) {
    w.agent
        .native
        .lock()
        .unwrap()
        .push_back(Ok(Some(NativeCompaction {
            tokens_before: None,
            cost_micros,
        })));
}

/// A title's segment answering `text`, a thousand tokens on the model that ran: a thousand
/// micros.
fn title_segment(w: &Cc, text: &'static str) {
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text(text),
        Do::Usage(1_000),
        Do::EndStep,
        Do::Finish,
    ]);
}

#[test]
fn after_the_agents_own_compaction_the_title_is_written_from_the_record() {
    let w = cc_talked(1, "Hi.");
    let before = w.conversation();
    assert_eq!(before.title, "Question 1");
    native(&w, 3_000);
    title_segment(&w, TITLE);

    let conv = block_on(w.engine.compact(&w.conv, None)).unwrap();

    // Its own compaction left no summary: the record is what the title's model reads.
    let c = &conv.compactions[0];
    assert_eq!(c.by, CompactedBy::Provider);
    assert_eq!(c.summary, None);
    assert_eq!(c.cost_micros, 3_000);
    assert_eq!(conv.title, TITLE);
    assert_eq!(conv.cost_micros, before.cost_micros + 3_000 + 1_000);
    assert_eq!(w.conversation(), conv);
    // A segment of its own: the conversation's session is kept as it was.
    assert_eq!(conv.outside_session, before.outside_session);
    let request = w.agent.requests()[1].clone();
    assert_eq!(request.system, RETITLE_SYSTEM);
    assert!(request.tools.is_empty());
    assert_eq!(request.budget_micros, Some(TITLE_BUDGET_MICROS));
    assert_eq!(request.effort, Some(Effort::Low));
    assert_eq!(request.session, SessionStart::New("s-1".into()));
    assert_eq!(request.working_folder, None);
    assert!(
        request.prompt.contains("Person: Question 1") && request.prompt.contains("Assistant: Hi."),
        "{}",
        request.prompt
    );
}

#[test]
fn only_the_newest_of_a_long_record_is_read() {
    // Seven turns of some 1,530 characters each: five fit in what the title's model reads.
    let said: &'static str = "é".repeat(1_500).leak();
    let w = cc_talked(7, said);
    native(&w, 0);
    title_segment(&w, TITLE);

    let conv = block_on(w.engine.compact(&w.conv, None)).unwrap();

    assert_eq!(conv.title, TITLE);
    let prompt = w.agent.requests().last().unwrap().prompt.clone();
    assert_eq!(prompt.matches('é').count(), 5 * 1_500, "{prompt}");
    assert!(prompt.contains("Person: Question 7"), "{prompt}");
    assert!(prompt.contains("Person: Question 3"), "{prompt}");
    assert!(!prompt.contains("Question 2"), "{prompt}");
    assert!(prompt.matches('é').count() < RECORD_INPUT_MAX);
}

#[test]
fn an_agent_that_answers_no_title_keeps_the_title() {
    let w = cc_talked(1, "Hi.");
    native(&w, 3_000);
    // No segment is scripted: the title's segment ends having said nothing.
    let conv = block_on(w.engine.compact(&w.conv, None)).unwrap();
    assert_eq!(conv.compactions.len(), 1);
    assert_eq!(conv.title, "Question 1");
    assert_eq!(conv.cost_micros, 3_000);
}
