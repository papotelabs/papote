//! `process.program-status-of` (and the older `program-state-of`): how a program stands for the
//! plugin, read from what the runner holds (the live grant, its recorded paths and its Blocked
//! program items) and nothing else.
//!
//! A view asks it before it shows a tool's state, a plugin before it does without an optional
//! program. It must stay quiet, which a run is not: a run of a program not granted asks the core
//! for the grant and, refused, raises the `permission-refused` card ([`super::check`]). Here
//! nobody is asked, nothing is reported and nothing starts.
//!
//! An optional (`detect`) program granted but never found is in the live grant with no path
//! (papote-core's `sandbox::programs`), so it reads as `missing`; one left unticked or removed is
//! not in it and reads as `not-granted`; one the Blocked list covers reads as `blocked`.

use std::path::PathBuf;

use papote_core::plugin::sandbox::{GrantedProgram, program_blocked};

use crate::broker::Broker;
use crate::plugin::bindings::papote::plugin::process::{ProgramState, ProgramStatus};

/// Where `granted` can be started from: its recorded path, when a file is there. The one rule
/// of "a usable path", for a run ([`super::check`]) and for [`status_of`].
pub(super) fn usable_path(granted: &GrantedProgram) -> Option<PathBuf> {
    granted.path.clone().filter(|p| p.is_file())
}

/// How `name` stands now: `ready` when it is granted and a file is at its recorded path,
/// `missing` when it is granted without one, `blocked` when it is not granted and a Blocked item
/// covers it, `not-granted` for any other name. No ask, no report, no start: it answers what a
/// run would find, not whether a grant could be had.
pub fn status_of(broker: &Broker, name: &str) -> ProgramStatus {
    let live = broker.live();
    match live.programs.iter().find(|p| p.name == name) {
        Some(granted) if usable_path(granted).is_some() => ProgramStatus::Ready,
        Some(_) => ProgramStatus::Missing,
        None if program_blocked(&live.blocked_programs, name) => ProgramStatus::Blocked,
        None => ProgramStatus::NotGranted,
    }
}

/// [`status_of`] for a component built before `program-status-of`, whose enum has no
/// `blocked`: a blocked program reads as `not-granted`, which it was before.
pub fn state_of(broker: &Broker, name: &str) -> ProgramState {
    match status_of(broker, name) {
        ProgramStatus::Ready => ProgramState::Ready,
        ProgramStatus::Missing => ProgramState::Missing,
        ProgramStatus::NotGranted | ProgramStatus::Blocked => ProgramState::NotGranted,
    }
}

#[cfg(test)]
#[path = "program_state_tests.rs"]
mod tests;
