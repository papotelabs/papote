//! **Compact** on an outside agent (Claude Code): its own compaction first, Papote's summary
//! as a segment when it cannot, and what each does to the session.

use super::outside::{Cc, cc};
use super::outside_fake::Do;
use crate::conversation::{CompactedBy, Conversation};
use crate::engine::EngineError;
use crate::engine::compact::{SUMMARY_BUDGET_MICROS, SUMMARY_SYSTEM, Summariser};
use crate::fakes::block_on;
use crate::outside::{NativeCompaction, SessionStart};
use crate::provider::{ProviderError, ProviderErrorKind};
use crate::store::ChangeSet;

/// A conversation on the fake agent with one turn answered, so it has a session.
fn talked() -> Cc {
    let w = cc();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("Hi."),
        Do::EndStep,
        Do::Finish,
    ]);
    w.send("Hello");
    assert!(w.conversation().outside_session.is_some());
    w
}

fn compact(w: &Cc, with: Option<Summariser>) -> Result<Conversation, EngineError> {
    block_on(w.engine.compact(&w.conv, with))
}

fn native(w: &Cc, answer: Result<Option<NativeCompaction>, ProviderError>) {
    w.agent.native.lock().unwrap().push_back(answer);
}

fn save(w: &Cc, conv: Conversation) {
    block_on(w.engine.ports.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
}

/// A summary segment: a first step's draft, then the last step's answer, a million tokens on
/// the model that ran ($1).
fn summary_segment(w: &Cc, text: &'static str) {
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("draft"),
        Do::EndStep,
        Do::Step,
        Do::Text(text),
        Do::Usage(1_000_000),
        Do::EndStep,
        Do::Finish,
    ]);
}

#[test]
fn the_agents_own_compaction_comes_first_and_keeps_the_session() {
    let w = talked();
    let before = w.conversation();
    native(
        &w,
        Ok(Some(NativeCompaction {
            tokens_before: Some(12_000),
            cost_micros: 3_000,
        })),
    );
    let conv = compact(&w, None).unwrap();

    let asked = w.agent.compacts.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].conversation, w.conv);
    assert_eq!(asked[0].session, "s-1");
    assert_eq!(asked[0].model, "default");
    assert_eq!(asked[0].working_folder, None);

    let c = &conv.compactions[0];
    assert_eq!(c.by, CompactedBy::Provider);
    assert_eq!(c.summary, None);
    assert_eq!(c.model, "claude-code/default");
    assert_eq!(c.tokens_before, Some(12_000));
    assert_eq!(c.cost_micros, 3_000);
    assert_eq!(c.up_to, w.messages().last().unwrap().id);
    assert_eq!(conv.cost_micros, before.cost_micros + 3_000);
    assert_eq!(conv.outside_session, before.outside_session, "session kept");
    assert!(
        w.agent
            .requests()
            .iter()
            .all(|r| r.system != SUMMARY_SYSTEM),
        "no summary segment"
    );
}

#[test]
fn when_it_cannot_papote_summarises_in_a_segment_and_drops_the_session() {
    let w = talked();
    let before = w.conversation();
    summary_segment(&w, " The summary. ");
    let conv = compact(&w, None).unwrap();

    assert_eq!(
        w.agent.compacts.lock().unwrap().len(),
        1,
        "its own tried first"
    );
    let req = w.agent.requests()[1].clone();
    assert_eq!(req.system, SUMMARY_SYSTEM);
    assert!(req.tools.is_empty());
    assert_eq!(req.budget_micros, Some(SUMMARY_BUDGET_MICROS));
    assert_eq!(req.session, SessionStart::New("s-1".into()));
    assert_eq!(req.working_folder, None);
    assert_eq!(req.model, "default");
    assert!(req.prompt.contains("Person: Hello"), "{}", req.prompt);

    let c = &conv.compactions[0];
    assert_eq!(c.by, CompactedBy::Papote);
    // Only the last step's answer, trimmed.
    assert_eq!(c.summary.as_deref(), Some("The summary."));
    // Priced on the model that ran: a million tokens at $1.
    assert_eq!(c.cost_micros, 1_000_000);
    assert_eq!(conv.cost_micros, before.cost_micros + 1_000_000);
    assert_eq!(conv.outside_session, None);
    assert_eq!(w.conversation().outside_session, None);
}

#[test]
fn a_failure_of_its_own_compaction_falls_back_on_papotes() {
    let w = talked();
    native(
        &w,
        Err(ProviderError::new(ProviderErrorKind::Other, "no compact")),
    );
    summary_segment(&w, "S");
    let conv = compact(&w, None).unwrap();
    assert_eq!(conv.compactions[0].by, CompactedBy::Papote);
}

#[test]
fn without_a_session_its_own_compaction_is_not_tried() {
    let w = talked();
    let mut conv = w.conversation();
    conv.outside_session = None;
    save(&w, conv);
    summary_segment(&w, "S");
    compact(&w, None).unwrap();
    assert!(w.agent.compacts.lock().unwrap().is_empty());
}

#[test]
fn a_session_of_another_provider_is_not_compacted() {
    let w = talked();
    let mut conv = w.conversation();
    if let Some(s) = conv.outside_session.as_mut() {
        s.provider = "elsewhere".into();
    }
    save(&w, conv);
    summary_segment(&w, "S");
    compact(&w, None).unwrap();
    assert!(w.agent.compacts.lock().unwrap().is_empty());
}

#[test]
fn another_model_picked_skips_its_own_compaction() {
    let w = talked();
    native(
        &w,
        Ok(Some(NativeCompaction {
            tokens_before: None,
            cost_micros: 0,
        })),
    );
    summary_segment(&w, "S");
    let with = Summariser {
        provider: "claude-code".into(),
        model: "blind".into(),
    };
    let conv = compact(&w, Some(with)).unwrap();

    assert!(w.agent.compacts.lock().unwrap().is_empty());
    assert_eq!(w.agent.requests()[1].model, "blind");
    assert_eq!(conv.compactions[0].model, "claude-code/blind");
    assert_eq!(conv.compactions[0].by, CompactedBy::Papote);
}

#[test]
fn the_conversations_own_model_picked_still_tries_its_own_compaction() {
    let w = talked();
    native(
        &w,
        Ok(Some(NativeCompaction {
            tokens_before: None,
            cost_micros: 0,
        })),
    );
    let with = Summariser {
        provider: "claude-code".into(),
        model: "default".into(),
    };
    let conv = compact(&w, Some(with)).unwrap();
    assert_eq!(conv.compactions[0].by, CompactedBy::Provider);
}

#[test]
fn a_summary_segment_that_fails_leaves_the_conversation_as_it_was() {
    for (end, says) in [
        (Do::Budget, "cost allowance"),
        (Do::Lost, "lost its session"),
        (Do::Fail(ProviderErrorKind::Unavailable), "it broke"),
    ] {
        let w = talked();
        let before = w.conversation();
        w.agent
            .script(vec![Do::Start("claude-ran"), Do::Step, Do::Text("x"), end]);
        match compact(&w, None) {
            Err(EngineError::Provider(m)) => assert!(m.contains(says), "{m}"),
            other => panic!("provider error expected: {other:?}"),
        }
        let after = w.conversation();
        assert!(after.compactions.is_empty());
        assert_eq!(after.outside_session, before.outside_session);
        assert_eq!(after.cost_micros, before.cost_micros);
    }
}

#[test]
fn a_tool_request_while_summarising_is_refused() {
    let w = talked();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Ask("call-1"),
        Do::Text("S"),
        Do::EndStep,
        Do::Finish,
    ]);
    let conv = compact(&w, None).unwrap();
    assert_eq!(conv.compactions[0].summary.as_deref(), Some("S"));
    let replies = w.agent.replies();
    assert_eq!(
        replies,
        vec![(
            "call-1".to_owned(),
            "no tools while compacting".to_owned(),
            true
        )]
    );
}

#[test]
fn an_empty_summary_segment_is_a_failure() {
    let w = talked();
    w.agent.script(vec![
        Do::Start("claude-ran"),
        Do::Step,
        Do::Text("draft"),
        Do::EndStep,
        // The last step said nothing.
        Do::Step,
        Do::EndStep,
        Do::Finish,
    ]);
    assert!(matches!(compact(&w, None), Err(EngineError::Provider(m)) if m.contains("empty")));
    assert!(w.conversation().compactions.is_empty());
}
