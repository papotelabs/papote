//! What a run is, as everyone reads it: its state machine and its record (wiki: Runner
//! plugin, Runs). Pure: the tasks of `run.rs` apply these transitions.

use papote_core::ids::{ConversationId, ScriptRunId};
use papote_core::time::Timestamp;
use serde::Serialize;

/// Who started a run. The host learns it from the request (an agent's tool call, or a view
/// acting for the person), never from the plugin's words; who may stop a run follows from it
/// (wiki: Runner plugin, Agent tools).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Owner {
    /// The person, from the Runner tab.
    Person,
    /// An agent, for its conversation; the run outlives the turn.
    Agent {
        /// The conversation of the agent that started it.
        conversation: ConversationId,
    },
}

/// Where a run is in its life:
///
/// ```text
/// start → running ─ exits 0 ──────────→ succeeded
///                 ├ exits otherwise ──→ failed
///                 └ Stop ─→ stopping ─→ stopped (whatever the exit)
/// ```
///
/// The last three are final. A server restart ends every run with the server; the core keeps
/// nothing of them, and the plugin's history marks them "ended when Papote restarted".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RunState {
    /// The program runs.
    Running,
    /// A Stop (or a Restart) was asked; the tree is being ended.
    Stopping,
    /// The program exited with code 0.
    Succeeded,
    /// The program exited with another code, or was ended by a signal (Unix).
    Failed,
    /// The program was stopped by a Stop or a Restart.
    Stopped,
}

impl RunState {
    /// Running or stopping: counted against `maxRuns`, and its script cannot start again.
    pub fn is_live(self) -> bool {
        matches!(self, Self::Running | Self::Stopping)
    }

    /// The state after a Stop is asked: only a running run moves.
    pub(crate) fn on_stop(self) -> Self {
        match self {
            Self::Running => Self::Stopping,
            other => other,
        }
    }

    /// The state once the program has exited with `code` (`None`: a signal). A final state
    /// stays as it is.
    pub(crate) fn on_exit(self, code: Option<i32>) -> Self {
        match self {
            Self::Running if code == Some(0) => Self::Succeeded,
            Self::Running => Self::Failed,
            Self::Stopping => Self::Stopped,
            done => done,
        }
    }

    /// The state as one word, as the record serialises it (`failed`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Stopping => "stopping",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Stopped => "stopped",
        }
    }
}

/// Who stopped a run when it was not a Stop or a Restart of the plugin: the core, for a reason
/// the plugin can show. A run stopped by the plugin's own Stop carries none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum StoppedBy {
    /// The conversation's working folder the run's folder lay in was being ended (a worktree
    /// merged or discarded): a live process inside it would keep it from being removed.
    WorktreeEnd,
}

/// A run as the table shows it: the record the plugin lists, shows and keeps in its history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunInfo {
    /// Its id.
    pub id: ScriptRunId,
    /// The script's name, as the plugin gave it.
    pub script: String,
    /// Who started it.
    pub owner: Owner,
    /// Where it is.
    pub state: RunState,
    /// The first process's id; kept after it exits, for the record.
    pub pid: Option<u32>,
    /// When it started.
    pub started_at: Timestamp,
    /// When it reached a final state.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Timestamp>,
    /// The exit code, once ended; `None` when a signal ended it, or while it runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    /// The size of its whole log so far, in bytes: the cursor of its end.
    pub log_bytes: u64,
    /// Bytes the ring dropped before anyone could have read them all.
    pub dropped: u64,
    /// Set when the core, not the plugin, stopped the run ([`StoppedBy`]); absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped_by: Option<StoppedBy>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use RunState::*;

    #[test]
    fn the_exit_decides_a_running_run_and_a_stop_wins_over_it() {
        assert_eq!(Running.on_exit(Some(0)), Succeeded);
        assert_eq!(Running.on_exit(Some(2)), Failed);
        assert_eq!(Running.on_exit(None), Failed, "a signal");
        assert_eq!(Running.on_stop(), Stopping);
        assert_eq!(Stopping.on_exit(Some(0)), Stopped);
        assert_eq!(Stopping.on_exit(Some(1)), Stopped);
    }

    #[test]
    fn final_states_do_not_move() {
        for done in [Succeeded, Failed, Stopped] {
            assert_eq!(done.on_stop(), done);
            assert_eq!(done.on_exit(Some(3)), done);
            assert!(!done.is_live());
        }
        assert!(Running.is_live() && Stopping.is_live());
    }

    #[test]
    fn the_record_reads_as_the_wiki_writes_it() {
        let info = RunInfo {
            id: ScriptRunId::parse("x_01JD3X9A2K0000000000000000")
                .unwrap_or_else(|e| panic!("{e}")),
            script: "dev".into(),
            owner: Owner::Person,
            state: Running,
            pid: Some(18244),
            started_at: Timestamp(1_764_860_000_000),
            ended_at: None,
            exit_code: None,
            log_bytes: 48211,
            dropped: 0,
            stopped_by: None,
        };
        let json = serde_json::to_value(&info).unwrap_or_default();
        assert_eq!(
            json,
            serde_json::json!({ "id": "x_01JD3X9A2K0000000000000000", "script": "dev",
                "owner": { "kind": "person" }, "state": "running", "pid": 18244,
                "startedAt": 1_764_860_000_000_i64, "logBytes": 48211, "dropped": 0 })
        );
        let stopped = RunInfo {
            stopped_by: Some(StoppedBy::WorktreeEnd),
            ..info
        };
        let json = serde_json::to_value(&stopped).unwrap_or_default();
        assert_eq!(json["stoppedBy"], "worktree-end");
    }
}
