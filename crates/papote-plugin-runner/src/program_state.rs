//! `process.program-state-of`: how a program stands for the plugin, read from what the runner
//! holds (the live grant and its recorded paths) and nothing else.
//!
//! A view asks it before it shows a tool's state, a plugin before it does without an optional
//! program. It must stay quiet, which a run is not: a run of a program not granted asks the core
//! for the grant and, refused, raises the `permission-refused` card ([`super::check`]). Here
//! nobody is asked, nothing is reported and nothing starts.
//!
//! An optional (`detect`) program the last detection did not find is not in the live grant
//! (papote-core's `sandbox::programs` lists one only where its path is recorded), so it reads
//! as `not-granted` here, like a name never granted.

use std::path::PathBuf;

use papote_core::plugin::sandbox::GrantedProgram;

use crate::broker::Broker;
use crate::plugin::bindings::papote::plugin::process::ProgramState;

/// Where `granted` can be started from: its recorded path, when a file is there. The one rule
/// of "a usable path", for a run ([`super::check`]) and for [`state_of`].
pub(super) fn usable_path(granted: &GrantedProgram) -> Option<PathBuf> {
    granted.path.clone().filter(|p| p.is_file())
}

/// How `name` stands now: `ready` when it is granted and a file is at its recorded path,
/// `missing` when it is granted without one, `not-granted` for any other name. No ask, no
/// report, no start: it answers what a run would find, not whether a grant could be had.
pub fn state_of(broker: &Broker, name: &str) -> ProgramState {
    match broker.programs().iter().find(|p| p.name == name) {
        Some(granted) if usable_path(granted).is_some() => ProgramState::Ready,
        Some(_) => ProgramState::Missing,
        None => ProgramState::NotGranted,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::super::tests::{Lab, lab, request, shell};
    use super::super::{RUNS_FOLDER, run};
    use super::*;
    use crate::plugin::bindings::papote::plugin::process::RunError;

    /// A lab granted the shell, `gone` (no recorded path), `moved` (its file is gone) and
    /// `fallback` (optional, its file gone too). `curl` and `gemini` are not granted: `gemini`
    /// as an optional program never found, which the start configuration leaves out.
    fn granted() -> Lab {
        let lab = lab();
        let nowhere = lab.data.join("no-such-program");
        lab.broker.set_programs(vec![
            shell().0,
            GrantedProgram::new("gone", None),
            GrantedProgram::new("moved", Some(nowhere.clone())),
            GrantedProgram::new("fallback", Some(nowhere)).optional(),
        ]);
        lab
    }

    #[test]
    fn the_three_states_are_told_apart() {
        let lab = granted();
        let state = |name: &str| state_of(&lab.broker, name);
        assert_eq!(state(&shell().0.name), ProgramState::Ready);
        for missing in ["gone", "moved", "fallback"] {
            assert_eq!(state(missing), ProgramState::Missing, "{missing}");
        }
        for not_granted in ["curl", "gemini", ""] {
            assert_eq!(
                state(not_granted),
                ProgramState::NotGranted,
                "{not_granted}"
            );
        }
    }

    /// The query writes nothing to the core, whatever the state and even during a tool call
    /// (where a run of `curl` reports its refusal), and prepares no run. That it sends no
    /// `grant.ask` either is checked against a core that answers, in `tests/process.rs`.
    #[test]
    fn the_query_reports_nothing_and_starts_nothing() {
        let lab = granted();
        lab.broker.set_in_tool_call(true);
        lab.broker.set_serving(Some(7));
        for name in [
            &shell().0.name,
            "gone",
            "moved",
            "fallback",
            "curl",
            "gemini",
        ] {
            let _state = state_of(&lab.broker, name);
        }
        let lines = lab.captured.lines();
        assert!(lines.is_empty(), "{lines:?}");
        assert!(!lab.data.join(RUNS_FOLDER).exists(), "no run was prepared");
        assert_eq!(lab.broker.run_count.load(Ordering::Relaxed), 0);
    }

    /// The query and a run share one rule: a run of what the query calls missing ends as
    /// `program-missing`, and one of what it calls not granted is still refused and reported
    /// with `notGranted`, as before the query existed.
    #[tokio::test]
    async fn a_run_still_answers_and_reports_what_the_query_only_says() {
        let lab = granted();
        for name in ["gone", "moved", "fallback"] {
            let got = run(&lab.broker, request(name, vec![]), None).await;
            assert!(matches!(got, Err(RunError::ProgramMissing(_))), "{got:?}");
        }
        let got = run(&lab.broker, request("gemini", vec![]), None).await;
        assert!(matches!(got, Err(RunError::NotGranted(_))), "{got:?}");
        let lines = lab.captured.lines();
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines[3].contains(r#""notGranted":true"#), "{}", lines[3]);
        assert!(lines[3].contains(r#""outcome":"refused""#), "{}", lines[3]);
    }
}
