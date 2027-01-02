//! Deleting a conversation: the server-side core refuses every later action on it, and tells
//! the sink its own topic is gone (so the server drops the cached view); a restore brings it back.

use super::world;
use crate::engine::EngineError;
use crate::fakes::block_on;
use crate::view::Topic;

#[test]
fn a_deleted_conversation_is_refused_and_its_topic_is_told_gone() {
    let w = world();
    assert!(w.sink.gone_topics().is_empty());
    block_on(w.engine.delete(&w.conv)).unwrap();

    assert_eq!(
        w.sink.gone_topics(),
        [Topic::Conversation(w.conv.clone())],
        "the delete tells the sink once"
    );
    let sent = block_on(w.engine.send(&w.conv, "Hello"));
    assert!(
        matches!(sent, Err(EngineError::NotFound { .. })),
        "{sent:?}"
    );
    let queued = block_on(w.engine.send_with(&w.conv, "Hello", &[]));
    assert!(
        matches!(queued, Err(EngineError::NotFound { .. })),
        "{queued:?}"
    );
    let snapshot = block_on(w.engine.conversation_snapshot(&w.conv));
    assert!(
        matches!(snapshot, Err(EngineError::NotFound { .. })),
        "{snapshot:?}"
    );
}

#[test]
fn a_restored_conversation_loads_and_takes_messages_again() {
    let w = world();
    block_on(w.engine.delete(&w.conv)).unwrap();
    block_on(w.engine.restore(&w.conv)).unwrap();

    let snapshot = block_on(w.engine.conversation_snapshot(&w.conv)).unwrap();
    assert_eq!(snapshot.conversation.id, w.conv);
    block_on(w.engine.send(&w.conv, "Back")).unwrap();
    assert_eq!(
        w.sink.gone_topics().len(),
        1,
        "the restore does not tell it gone"
    );
}

#[test]
fn a_refused_delete_does_not_tell_the_topic_gone() {
    let w = world();
    block_on(w.engine.send(&w.conv, "Working")).unwrap();
    assert!(block_on(w.engine.delete(&w.conv)).is_err());
    assert!(w.sink.gone_topics().is_empty());
}
