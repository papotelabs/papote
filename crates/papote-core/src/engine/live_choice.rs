//! The PAME changes the person makes while the loop drives a turn (`conversation.choose`), as
//! the turn's runs read them (the "hot switch", [`crate::choice_switch`]): every gate of the
//! call tree judges by the latest approval level, and the top run takes a new model and effort
//! at its next model call. Every save of the loop carries the latest change, and the loop's last
//! act before letting go is to save one made after its last save
//! ([`super::Engine::settle_handed`]).

use super::levels::LevelHere;
use crate::choice::Choice;
use std::sync::{Arc, Mutex, MutexGuard};

/// The latest PAME change made while the loop runs, with the level its approval mode names.
/// Kept (not taken) by each save of the loop, so a later change builds on it; closed once the
/// loop is done saving.
#[derive(Debug, Default)]
pub(super) struct LiveChoice(Mutex<Slot>);

#[derive(Debug, Default)]
struct Slot {
    closed: bool,
    latest: Option<Choice>,
    /// The level [`Slot::latest`]'s approval mode names, read when it was chosen: set in the
    /// same lock as the change, so a gate never reads a level of another mode.
    level: Option<Arc<LevelHere>>,
    /// The PAME the top run uses now: the conversation's when the drive started, then each
    /// change it took. What a change is told it waits against.
    running: Option<Choice>,
}

fn lock(m: &Mutex<Slot>) -> MutexGuard<'_, Slot> {
    // The slot stays valid even if a holder panicked.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl LiveChoice {
    /// The latest change made while the loop runs, if any.
    pub fn latest(&self) -> Option<Choice> {
        lock(&self.0).latest.clone()
    }

    /// The level of the latest change of approval mode, if one was made while the loop runs:
    /// what every gate of the turn judges by from then on.
    pub fn level(&self) -> Option<Arc<LevelHere>> {
        lock(&self.0).level.clone()
    }

    /// Runs `change` on the latest change (`None`: none yet) under the slot's lock and keeps
    /// its result, with `level` when given: the level the result's approval mode names. `None`
    /// once the loop is done saving: the caller retries on its own.
    pub fn change<E>(
        &self,
        change: impl FnOnce(Option<&Choice>) -> Result<Choice, E>,
        level: Option<Arc<LevelHere>>,
    ) -> Option<Result<Choice, E>> {
        let mut slot = lock(&self.0);
        if slot.closed {
            return None;
        }
        let next = change(slot.latest.as_ref());
        if let Ok(choice) = &next {
            slot.latest = Some(choice.clone());
            if level.is_some() {
                slot.level = level;
            }
        }
        Some(next)
    }

    /// Closes the slot and returns the latest change, for the loop's last save.
    pub fn close(&self) -> Option<Choice> {
        let mut slot = lock(&self.0);
        slot.closed = true;
        slot.latest.clone()
    }

    /// The PAME the top run uses now; `None` before its run is built.
    pub fn running(&self) -> Option<Choice> {
        lock(&self.0).running.clone()
    }

    /// Records the PAME the top run uses from now on.
    pub fn set_running(&self, choice: &Choice) {
        lock(&self.0).running = Some(choice.clone());
    }
}
