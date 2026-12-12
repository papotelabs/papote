//! The next-message suggestion is cleared when the person sends a message.

use super::world;
use crate::fakes::block_on;
use crate::store::{ChangeSet, Store};

#[test]
fn sending_a_message_clears_the_suggested_next_message() {
    let w = world();
    let mut conv = w.conversation();
    conv.next_message = Some("Yes, go ahead".into());
    block_on(w.store.commit(ChangeSet {
        conversations: vec![conv],
        ..Default::default()
    }))
    .unwrap();
    assert_eq!(
        w.conversation().next_message.as_deref(),
        Some("Yes, go ahead")
    );

    w.send("Something else");

    assert_eq!(w.conversation().next_message, None);
}
