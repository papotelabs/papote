//! `conversation.workingFolder` under load: conversations started at once each get their folder,
//! though the filler serves one call at a time (a WASM backend's runner does) and the host's
//! timeout of a call counts from when the core sent it.

use super::working_folder::{made, new_conversation, with_filler};
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::store::Store;
use futures_util::future::join3;
use std::time::Duration;

/// Three conversations started at once, each `worktree.create` taking 35 s on a plugin that
/// serves one call at a time: sent together, the second and third would wait 35 and 70 s behind
/// the first and pass the 60 s the core gives each. The core sends the next create of a filler
/// once the one before answered, so each has its 60 s once its turn comes.
#[test]
fn creates_made_at_once_wait_their_turn_rather_than_time_out() {
    let w = with_filler();
    w.plugins
        .answer_method("wt", "worktree.create", Ok(made(".papote/work/a")));
    w.plugins.one_at_a_time.start(Duration::from_secs(35));
    for _ in 0..3 {
        w.provider.push_text("done");
    }
    let convs = [
        w.conv.clone(),
        new_conversation(&w, Some(true)),
        new_conversation(&w, Some(true)),
    ];
    let runs: Vec<_> = (convs.iter())
        .map(|c| block_on(w.engine.send(c, "Go.")).unwrap())
        .collect();

    let (a, b, c) = block_on(join3(
        w.engine.drive(&runs[0]),
        w.engine.drive(&runs[1]),
        w.engine.drive(&runs[2]),
    ));
    for driven in [a, b, c] {
        driven.unwrap();
    }

    let failed: Vec<String> = (convs.iter())
        .flat_map(|conv| block_on(w.store.cards(conv)).unwrap())
        .filter(|c| c.kind() == "working-folder-failed")
        .map(|c| c.fallback)
        .collect();
    assert!(failed.is_empty(), "{failed:?}");
    for (conv, run) in convs.iter().zip(&runs) {
        assert_eq!(w.turn(run).status, TurnStatus::Completed, "{conv}");
        let saved = block_on(w.store.conversation(conv)).unwrap().unwrap();
        assert!(saved.working_folder.is_some(), "{conv}");
    }
    let timeouts = w.plugins.handler_timeouts();
    assert_eq!(timeouts.len(), 3);
    assert!(timeouts.iter().all(|(_, t)| *t == Duration::from_secs(60)));
}
