//! The run gate judges the program a held `run.start` would run, and the Always deny list,
//! not only a shell: a Deny refuses the call with no card, and a program the level lets through
//! runs with no card even when the call was held before the program was known.

use super::confirm_notify::result_of;
use super::run_gate::{runner_world_in, verdicts};
use super::world;
use crate::approval_levels::{LevelStore, MemoryLevels};
use crate::choice::ApprovalMode;
use crate::conversation::TurnStatus;
use crate::fakes::block_on;
use crate::permission_items::Item;
use crate::plugin::hold_desk::HoldVerdict;
use crate::plugin::run::RunAction;
use std::sync::Arc;

/// A world whose workspace's Always deny list is `items`.
pub(super) fn denying(items: &[&str]) -> super::World {
    let mut w = world();
    let store = Arc::new(MemoryLevels::default());
    let items: Vec<Item> = items.iter().map(|i| Item::parse(i).unwrap()).collect();
    block_on(store.save_always_deny(&w.scope(), &items)).unwrap();
    w.engine = w.restarted().with_levels(store);
    w
}

#[test]
fn a_start_of_a_program_on_the_always_deny_list_is_refused_with_no_card_on_never_ask() {
    let (w, seen) = runner_world_in(
        denying(&["program:pnpm"]),
        ApprovalMode::Never,
        1,
        RunAction::Start,
    );
    let run = w.send("Start dev.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(verdicts(&seen), [HoldVerdict::Held], "not run again");
    assert!(w.cards().is_empty(), "no card: {:?}", w.cards());
    let (text, is_error) = result_of(&w, "toolu_1");
    assert!(is_error && text.contains("program:pnpm"), "{text}");
}

#[test]
fn a_program_the_level_allows_starts_with_no_card_though_another_is_denied() {
    let (w, seen) = runner_world_in(
        denying(&["program:docker"]),
        ApprovalMode::Never,
        1,
        RunAction::Start,
    );
    let run = w.send("Start dev.");
    assert_eq!(w.turn(&run).status, TurnStatus::Completed);
    assert_eq!(verdicts(&seen), [HoldVerdict::Held, HoldVerdict::Go]);
    assert!(w.cards().is_empty(), "no card: {:?}", w.cards());
    assert_eq!(result_of(&w, "toolu_1"), ("run x_1".to_owned(), false));
}
