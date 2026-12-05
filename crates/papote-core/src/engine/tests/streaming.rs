//! The answers still streaming, kept in memory for a first `sub` arriving mid-stream (the
//! store saves them empty until they end).

use super::{both, world};
use crate::fakes::{Script, block_on};
use crate::provider::ProviderEvent;
use crate::view::PathSeg;
use serde_json::json;

#[test]
fn a_streaming_answer_is_kept_as_published_until_it_ends() {
    let w = world();
    w.provider.push(Script::Hang(vec![
        Ok(ProviderEvent::TextDelta("Half ".into())),
        Ok(ProviderEvent::TextDelta("an ans".into())),
    ]));
    let run = block_on(w.engine.send(&w.conv, "Tell me a story.")).unwrap();

    // The loop runs until the provider hangs, then the person looks, then stops it.
    let look_then_stop = async {
        let seen = w.engine.with_streaming(&w.conv, |messages| messages);
        (seen, w.engine.stop(&w.conv).await)
    };
    let (driven, (seen, stopped)) = both(w.engine.drive(&run), look_then_stop);
    driven.unwrap();
    assert_eq!(stopped.unwrap(), Some(run));

    let msgs = w.messages();
    let id = msgs[1].id.to_string();
    assert!(msgs[1].blocks.is_empty(), "the store holds it empty");
    assert_eq!(seen.len(), 1, "{seen:?}");
    let (path, value) = &seen[0];
    assert_eq!(
        path,
        &vec![PathSeg::from("messages"), PathSeg::from(id.as_str())]
    );
    assert_eq!(value["status"], "streaming");
    assert_eq!(
        value["blocks"],
        json!([{ "type": "text", "text": "Half an ans" }])
    );

    // Once stopped, nothing is kept: the message's final `set` is the truth.
    let kept = w.engine.with_streaming(&w.conv, |messages| messages.len());
    assert_eq!(kept, 0);
}

#[test]
fn a_finished_answer_is_not_kept() {
    let w = world();
    w.provider.push_text("All done.");
    w.send("Hello.");
    let kept = w.engine.with_streaming(&w.conv, |messages| messages.len());
    assert_eq!(kept, 0);
}
