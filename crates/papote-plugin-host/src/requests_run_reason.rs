//! The reason codes of the `run.*` refusals (`error.data.reason`, [`crate::requests::Refusal`]):
//! what a plugin branches on, so a change of the English message breaks no plugin.

/// The stable reason codes of the refusals answered here (`error.data.reason`).
pub(crate) mod reason {
    /// The grant lacks `run`.
    pub const NOT_GRANTED: &str = "not-granted";
    /// This Papote holds no tables of runs.
    pub const NO_RUNS: &str = "no-runs";
    /// No agent's tool call or person's view is being served (a timer's start or stop, a slot
    /// call).
    pub const NO_CALLER: &str = "no-caller";
    /// The view served is not marked `actsForPerson`, or the call names no view.
    pub const NOT_FOR_PERSON: &str = "not-for-person";
    /// The view acts for the person but the grant lacks `run.person`.
    pub const NOT_GRANTED_PERSON: &str = "not-granted-person";
    /// The approval mode holds an agent's request until the person answers.
    pub const HELD: &str = "held";
    /// An agent's request came outside its tool call, where nobody can be asked.
    pub const NO_CALL: &str = "no-call";
    /// `run.start` in a workspace with no folder: no scripts to run.
    pub const NO_FOLDER: &str = "no-folder";
    /// An agent's `run.start` while the person turned `agentsMayStart` off.
    pub const AGENTS_OFF: &str = "agents-off";
    /// The plugin was removed from the workspace while the run started.
    pub const REMOVED: &str = "removed";
}

/// The reason code of what `papote-runs` could not do: `limit`, `already-running`,
/// `starting`, `unknown-run`, `live`, else `failed`.
pub(crate) fn run_reason(e: &papote_runs::RunError) -> &'static str {
    use papote_runs::RunError;
    match e {
        RunError::Limit { .. } => "limit",
        RunError::AlreadyRunning { .. } => "already-running",
        RunError::Starting(_) => "starting",
        RunError::NotFound(_) => "unknown-run",
        RunError::Live(_) => "live",
        _ => "failed",
    }
}
