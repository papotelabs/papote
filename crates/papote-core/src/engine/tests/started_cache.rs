//! The engine's memory of which conversations started another is emptied when a conversation is
//! purged, so it does not grow with every conversation that ever ran.

use super::world;
use crate::fakes::block_on;

#[test]
fn a_purged_conversation_is_forgotten_by_the_started_cache() {
    let w = world();
    w.engine.started.note(&w.conv, true);
    assert_eq!(w.engine.started.len(), 1);

    block_on(w.engine.delete(&w.conv)).unwrap();
    w.clock.advance(w.engine.undo_window_ms());
    assert_eq!(
        block_on(w.engine.purge_due()).unwrap(),
        std::slice::from_ref(&w.conv)
    );
    assert_eq!(w.engine.started.len(), 0);
}
