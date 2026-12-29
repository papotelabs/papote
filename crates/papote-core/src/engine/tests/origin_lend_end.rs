//! What **Allow once** lent a page lasts until the turn ends, however it ends: completed,
//! failed, stopped (while it waits on a card too), or paused at its cap.

use super::ask_input;
use super::world;
use crate::conversation::TurnStatus;
use crate::fakes::{Script, block_on};
use crate::provider::{ProviderError, ProviderErrorKind};

const HOST: &str = "docs.stripe.com";

#[test]
fn a_failed_turn_takes_back_what_allow_once_lent() {
    let w = world();
    w.engine.origins.lend(&w.conv, HOST);
    w.provider.push(Script::Refuse(ProviderError::new(
        ProviderErrorKind::Unavailable,
        "down",
    )));
    w.send("Read the docs.");
    assert!(w.engine.origins.lent(&w.conv).is_empty());
}

#[test]
fn a_stop_of_a_waiting_turn_takes_back_what_allow_once_lent() {
    let w = world();
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    let run = w.send("Choose.");
    assert_eq!(w.turn(&run).status, TurnStatus::Waiting);
    w.engine.origins.lend(&w.conv, HOST);
    block_on(w.engine.stop(&w.conv)).unwrap();
    assert!(w.engine.origins.lent(&w.conv).is_empty());
}

#[test]
fn a_completed_turn_takes_it_back_too_and_a_waiting_one_keeps_it() {
    let w = world();
    w.provider.push_tool_call("a1", "papote__ask", ask_input());
    w.engine.origins.lend(&w.conv, HOST);
    w.send("Choose.");
    assert_eq!(w.engine.origins.lent(&w.conv), vec![HOST.to_owned()]);

    let w = world();
    w.engine.origins.lend(&w.conv, HOST);
    w.provider.push_text("Done.");
    w.send("Read.");
    assert!(w.engine.origins.lent(&w.conv).is_empty());
}
