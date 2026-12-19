//! Every request to a model is an Activity entry under `papote`, with its tokens and cost: a
//! turn's step and a side call (the auto title), whether it went through or failed.

use super::world;
use crate::fakes::{Script, block_on};
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use crate::plugin::activity_model::ModelPurpose;
use crate::provider::{ProviderError, ProviderErrorKind, ProviderEvent, Usage};

fn answer(input: u64, output: u64) -> Vec<Result<ProviderEvent, ProviderError>> {
    vec![
        Ok(ProviderEvent::TextDelta("Done.".into())),
        Ok(ProviderEvent::Usage(Usage {
            input_tokens: input,
            output_tokens: output,
            cache_read_tokens: 7,
            cache_write_tokens: 3,
        })),
        Ok(ProviderEvent::Finished("end_turn".into())),
    ]
}

fn models(sink: &crate::fakes::RecordingSink) -> Vec<Activity> {
    let all = sink.activities();
    all.into_iter()
        .filter(|a| a.interface == ActivityInterface::Model)
        .collect()
}

#[test]
fn a_turn_and_its_title_each_write_a_model_entry_with_tokens_and_cost() {
    let mut w = world();
    w.engine = w.restarted().with_activity_sink(w.sink.clone());
    let run = block_on(w.engine.send(&w.conv, "Hello there")).unwrap();
    w.provider.push(Script::Stream(answer(500, 200)));
    block_on(w.engine.drive(&run)).unwrap();

    let after_turn = models(&w.sink);
    assert_eq!(after_turn.len(), 1, "{after_turn:?}");
    let turn = &after_turn[0];
    assert_eq!(turn.plugin.to_string(), "papote");
    assert_eq!(turn.target, "fake-model");
    assert_eq!(turn.outcome, ActivityOutcome::Allowed);
    assert_eq!(turn.purpose, Some(ModelPurpose::Turn));
    assert_eq!(turn.provider.as_deref(), Some("fake"));
    assert_eq!(turn.model.as_deref(), Some("fake-model"));
    assert_eq!(turn.input_tokens, Some(500));
    assert_eq!(turn.output_tokens, Some(200));
    assert_eq!(turn.cache_read_tokens, Some(7));
    assert_eq!(turn.cache_write_tokens, Some(3));
    assert_eq!(turn.conversation, Some(w.conv.to_string()));
    // The entry's cost is the turn's own.
    assert_eq!(turn.cost_micros, Some(w.turn(&run).cost_micros));
    assert!(turn.cost_micros > Some(0));

    // The title is a side call: its own entry, billed as the conversation is.
    w.provider.push(Script::Stream(answer(1_000, 0)));
    block_on(w.engine.auto_title(&run)).unwrap();
    let all = models(&w.sink);
    assert_eq!(all.len(), 2, "{all:?}");
    let title = &all[1];
    assert_eq!(title.purpose, Some(ModelPurpose::Title));
    assert_eq!(title.input_tokens, Some(1_000));
    let billed = w.conversation().cost_micros - w.turn(&run).cost_micros;
    assert_eq!(title.cost_micros, Some(billed));
    assert!(billed >= 1_000, "{billed}");
    assert_eq!(title.outcome, ActivityOutcome::Allowed);
}

#[test]
fn a_provider_error_is_a_failed_entry_with_the_reason_and_no_prompt() {
    let mut w = world();
    w.engine = w.restarted().with_activity_sink(w.sink.clone());
    let run = block_on(w.engine.send(&w.conv, "A secret question")).unwrap();
    let down = ProviderError::new(ProviderErrorKind::Unavailable, "overloaded");
    w.provider.push(Script::Refuse(down));
    block_on(w.engine.drive(&run)).unwrap();

    let entries = models(&w.sink);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].outcome, ActivityOutcome::Failed);
    let reason = entries[0].reason.as_deref().unwrap();
    assert!(reason.contains("overloaded"), "{reason}");
    assert_eq!(entries[0].cost_micros, Some(0));
    assert!(!format!("{:?}", entries[0]).contains("secret question"));
}
