//! A plugin call's held `terminal.create` or `run.start`/`run.stop`, judged once the request
//! says what it would run ([`crate::engine::Engine::held_call`]): a start by its program, a stop
//! by the capability alone. When the level lets the request through, the call runs again under a
//! ticket that lets through that request only ([`crate::plugin::hold_desk::HoldDesk::
//! begin_allowing`]): another one the plugin makes in its place is held, and judged, in turn.

use super::{CallRound, PluginCall};
use crate::engine::Engine;
use crate::engine::gate::{HeldCall, HeldProgram};
use crate::plugin::run::{RunAction, RunHold};
use crate::plugin::terminal::CreateHold;

/// Most times one call runs again for a held request the level let through once judged: a
/// plugin that asks for another program each time ends on the card.
const RELEASES_MAX: usize = 3;

/// Whether a call's requests of the gated families wait for the person: (`terminal.create`,
/// `run.start`/`run.stop`).
#[derive(Default)]
pub(super) struct Gating {
    /// Whether one of each family asks.
    pub asks: (bool, bool),
    /// The one request of each family the level let through, for the call's run again.
    pub allowed: (Option<CreateHold>, Option<RunHold>),
    /// How many times the call ran again for one.
    releases: usize,
}

impl Gating {
    /// A call whose requests of each family wait for the person or not (`asks`), nothing let
    /// through yet.
    pub fn asking(asks: (bool, bool)) -> Self {
        Gating {
            asks,
            ..Gating::default()
        }
    }
}

/// The program an `argv[0]` names as a level's `program:` item does: the file's name, without
/// its folder or a `.exe`.
fn program_name(argv0: &str) -> &str {
    let name = argv0.rsplit(['/', '\\']).next().unwrap_or(argv0);
    match name.len().checked_sub(4).and_then(|at| name.get(at..)) {
        Some(ext) if ext.eq_ignore_ascii_case(".exe") => &name[..name.len() - 4],
        _ => name,
    }
}

/// What `argv` runs, as a held call judges it: its first word, or a shell when it has none.
fn named(argv: &[String]) -> HeldProgram<'_> {
    argv.first().map_or(HeldProgram::Unknown, |p| {
        HeldProgram::Named(program_name(p))
    })
}

impl Engine {
    /// What a held `terminal.create`, `run.start` or `run.stop` of `round` does: `Go` when the
    /// level lets it through, `Card` or `Refuse` otherwise, with whether it is a terminal's.
    /// `None` for a round with no such hold.
    pub(super) async fn gated_step(
        &self,
        call: &PluginCall<'_>,
        round: &CallRound,
    ) -> Option<(bool, HeldCall)> {
        let (run, id) = (call.run, call.id);
        let step = match (&round.gated.0, &round.gated.1) {
            (Some(hold), _) => (
                true,
                self.held_call(
                    run,
                    id,
                    crate::engine::terminal_gate::is_terminal_card,
                    "capability:terminal",
                    named(&hold.argv),
                )
                .await,
            ),
            (None, Some(hold)) => (
                false,
                self.held_call(
                    run,
                    id,
                    crate::engine::run_gate::is_run_card,
                    "capability:run",
                    match hold.action {
                        RunAction::Stop => HeldProgram::Stop,
                        RunAction::Start | RunAction::Restart => named(&hold.argv),
                    },
                )
                .await,
            ),
            (None, None) => return None,
        };
        // A store that cannot be read holds the call on its card.
        Some((step.0, step.1.unwrap_or(HeldCall::Card)))
    }

    /// Lets the next run of the call through for the request a hold of `round` held, when
    /// [`Engine::gated_step`] lets it through: only that request, a few times at most.
    /// Whether it did.
    pub(super) async fn release_gated(
        &self,
        call: &PluginCall<'_>,
        round: &CallRound,
        gating: &mut Gating,
    ) -> bool {
        if gating.releases >= RELEASES_MAX {
            return false;
        }
        let Some((_, HeldCall::Go)) = self.gated_step(call, round).await else {
            return false;
        };
        match &round.gated {
            (Some(hold), _) => gating.allowed.0 = Some(hold.clone()),
            (None, Some(hold)) => gating.allowed.1 = Some(hold.clone()),
            (None, None) => return false,
        }
        gating.releases += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_named_by_its_file_without_exe() {
        assert_eq!(program_name("C:\\Tools\\pnpm.EXE"), "pnpm");
        assert_eq!(program_name("/usr/bin/bash"), "bash");
        assert_eq!(named(&[]), HeldProgram::Unknown);
        assert_eq!(named(&["git".to_owned()]), HeldProgram::Named("git"));
    }
}
