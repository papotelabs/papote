//! Programs run through the runner's `papote:process` (wiki: Plugin sandbox › Programs), as plain
//! types: the WIT ones exist in the component only, so a backend's logic takes these and its
//! tests fake the run natively. In the component, `run` calls `process.run` and `state` calls
//! `process.program-state-of`, and convert.

use std::fmt;

/// What to start: a granted program by name, as `process.request` in plugin.wit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    /// The granted name (`git`), never a path.
    pub program: String,
    /// Passed verbatim; the runner replaces `${workspace}`, `${data}` and `${cache}` in them.
    /// Other users can read arguments in a process list: never a secret.
    pub args: Vec<String>,
    /// The folder to run in, by its name in the component (`/workspace/sub`); `None`: `/data`.
    pub cwd: Option<String>,
    /// Variables added to the clean environment; a value `secret:<plugin>/<secret>` is resolved
    /// by the runner.
    pub env: Vec<(String, String)>,
    /// The time it may take, in milliseconds; `None`: the runner's 120 s.
    pub timeout_ms: Option<u32>,
}

impl Request {
    /// `program` with `args`, in `/data`, the runner's timeout, no added variable.
    pub fn new<S: Into<String>>(program: &str, args: impl IntoIterator<Item = S>) -> Request {
        Request {
            program: program.to_owned(),
            args: args.into_iter().map(Into::into).collect(),
            ..Request::default()
        }
    }

    /// Runs it in `cwd`, a folder by its name in the component.
    pub fn cwd(mut self, cwd: &str) -> Request {
        self.cwd = Some(cwd.to_owned());
        self
    }

    /// Kills it after `ms` milliseconds.
    pub fn timeout_ms(mut self, ms: u32) -> Request {
        self.timeout_ms = Some(ms);
        self
    }
}

/// What a run to completion produced, as `process.run-output`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunOutput {
    /// Its exit code; `None` when it was killed or ended by a signal.
    pub exit_code: Option<i32>,
    /// Killed at its timeout.
    pub timed_out: bool,
    /// Its standard output, at most 4 MiB.
    pub stdout: Vec<u8>,
    /// Its standard error, at most 4 MiB.
    pub stderr: Vec<u8>,
    /// Bytes past the cap, of both outputs together, read and dropped.
    pub dropped: u64,
}

/// Why a program did not start, as `process.run-error`; each text is the runner's reason. Its
/// [`Display`](fmt::Display) is the WIT case and the reason (`program-missing: …`), for a log or
/// a fallback's note; [`RunError::sentence`] says it to the person or the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// Not a program the plugin was granted.
    NotGranted(String),
    /// Granted, but no path is recorded for it or nothing is there any more.
    ProgramMissing(String),
    /// `cwd` is not a folder inside a pre-open.
    CwdRefused(String),
    /// An `env` entry is refused.
    EnvRefused(String),
    /// Too many programs of this plugin at once (8).
    Busy,
    /// It could not be started.
    Failed(String),
}

impl RunError {
    /// The WIT case's name: `not-granted`, `program-missing`, `cwd-refused`, `env-refused`,
    /// `busy` or `failed`.
    pub fn code(&self) -> &'static str {
        match self {
            RunError::NotGranted(_) => "not-granted",
            RunError::ProgramMissing(_) => "program-missing",
            RunError::CwdRefused(_) => "cwd-refused",
            RunError::EnvRefused(_) => "env-refused",
            RunError::Busy => "busy",
            RunError::Failed(_) => "failed",
        }
    }

    /// The runner's reason; `None` for `busy`.
    pub fn reason(&self) -> Option<&str> {
        match self {
            RunError::NotGranted(why)
            | RunError::ProgramMissing(why)
            | RunError::CwdRefused(why)
            | RunError::EnvRefused(why)
            | RunError::Failed(why) => Some(why),
            RunError::Busy => None,
        }
    }

    /// The program is not there for the plugin (not granted, or not installed): a view shows
    /// its "missing" state and a plugin may fall back to doing without it.
    pub fn is_missing(&self) -> bool {
        matches!(self, RunError::NotGranted(_) | RunError::ProgramMissing(_))
    }

    /// What to tell the person or the model, with what cures it: `program` the granted name
    /// (`git`), `plugin` the plugin's display name (`Git`), `cwd` the folder it was to run in.
    pub fn sentence(&self, program: &str, plugin: &str, cwd: &str) -> String {
        match self {
            RunError::ProgramMissing(_) => format!(
                "{program} was not found: install it, then use Detect again on {plugin}'s Marketplace page (Settings › Marketplace › {plugin})"
            ),
            RunError::NotGranted(_) => format!(
                "{program} is not among the programs granted to the {plugin} plugin: if it was blocked, press Unblock under What it may touch in {plugin}'s settings (Settings › Plugins › {plugin}), then Grant again; if it was only removed, press Grant again there"
            ),
            RunError::CwdRefused(_) => format!(
                "the working folder {cwd} is outside the folders granted to the {plugin} plugin"
            ),
            RunError::EnvRefused(why) => {
                format!("{program} could not be started: an environment value was refused ({why})")
            }
            RunError::Busy => {
                format!("too many {program} commands run at once: try again in a moment")
            }
            RunError::Failed(why) => format!("{program} could not be started: {why}"),
        }
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.reason() {
            Some(why) => write!(f, "{}: {why}", self.code()),
            None => f.write_str(self.code()),
        }
    }
}

impl std::error::Error for RunError {}

/// How a program stands for the plugin, as `process.program-state`: what [`state`] answers
/// without running anything. A view reads it before it shows a tool's state, where a run of a
/// program not granted would raise a refusal for the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramState {
    /// Granted, and a file is at its recorded path: a run would start it.
    Ready,
    /// Granted, but no path is recorded for it or nothing is there any more: a run would end
    /// as [`RunError::ProgramMissing`]. The person installs it and detects the programs again.
    Missing,
    /// Not a program the plugin may run now: never granted, an optional one left unticked when
    /// the plugin was added, or an optional one the last detection did not find (the runner
    /// cannot tell that one from a name never granted).
    NotGranted,
}

impl ProgramState {
    /// The WIT case's name: `ready`, `missing` or `not-granted`.
    pub fn code(self) -> &'static str {
        match self {
            ProgramState::Ready => "ready",
            ProgramState::Missing => "missing",
            ProgramState::NotGranted => "not-granted",
        }
    }

    /// Whether a run would start the program.
    pub fn is_ready(self) -> bool {
        self == ProgramState::Ready
    }
}

impl fmt::Display for ProgramState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[cfg(target_arch = "wasm32")]
mod component {
    use super::{ProgramState, Request, RunError, RunOutput};
    use crate::component::process;

    impl From<process::ProgramState> for ProgramState {
        fn from(s: process::ProgramState) -> ProgramState {
            match s {
                process::ProgramState::Ready => ProgramState::Ready,
                process::ProgramState::Missing => ProgramState::Missing,
                process::ProgramState::NotGranted => ProgramState::NotGranted,
            }
        }
    }

    impl From<process::RunError> for RunError {
        fn from(e: process::RunError) -> RunError {
            match e {
                process::RunError::NotGranted(s) => RunError::NotGranted(s),
                process::RunError::ProgramMissing(s) => RunError::ProgramMissing(s),
                process::RunError::CwdRefused(s) => RunError::CwdRefused(s),
                process::RunError::EnvRefused(s) => RunError::EnvRefused(s),
                process::RunError::Busy => RunError::Busy,
                process::RunError::Failed(s) => RunError::Failed(s),
            }
        }
    }

    impl From<process::RunOutput> for RunOutput {
        fn from(o: process::RunOutput) -> RunOutput {
            RunOutput {
                exit_code: o.exit_code,
                timed_out: o.timed_out,
                stdout: o.stdout,
                stderr: o.stderr,
                dropped: o.dropped,
            }
        }
    }

    impl From<&Request> for process::Request {
        fn from(r: &Request) -> process::Request {
            process::Request {
                program: r.program.clone(),
                args: r.args.clone(),
                cwd: r.cwd.clone(),
                env: r.env.clone(),
                timeout_ms: r.timeout_ms,
            }
        }
    }

    /// Runs `request` to its end through `process.run`, writing `stdin` to it (`None`: its
    /// input is closed at once).
    pub fn run(request: &Request, stdin: Option<&[u8]>) -> Result<RunOutput, RunError> {
        process::run(&request.into(), stdin)
            .map(RunOutput::from)
            .map_err(RunError::from)
    }

    /// How the program `name` stands, through `process.program-state-of`: nobody is asked for
    /// a grant, nothing is reported to the core and nothing starts. Ask it before a run the
    /// person did not ask for (a view showing whether a tool is there).
    pub fn state(name: &str) -> ProgramState {
        process::program_state_of(name).into()
    }
}

#[cfg(target_arch = "wasm32")]
pub use component::{run, state};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_the_case_and_reason_as_files_logged_them() {
        let missing = RunError::ProgramMissing("rg".into());
        assert_eq!(missing.to_string(), "program-missing: rg");
        assert_eq!(
            RunError::NotGranted("rg".into()).to_string(),
            "not-granted: rg"
        );
        assert_eq!(RunError::Busy.to_string(), "busy");
        assert_eq!(RunError::Failed("x".into()).to_string(), "failed: x");
        assert!(missing.is_missing() && RunError::NotGranted(String::new()).is_missing());
        assert!(!RunError::Busy.is_missing() && !RunError::CwdRefused(String::new()).is_missing());
        assert_eq!(RunError::Busy.reason(), None);
    }

    #[test]
    fn says_what_cures_it_in_gits_words() {
        let s = |e: RunError| e.sentence("git", "Git", "/workspace/sub");
        assert_eq!(
            s(RunError::ProgramMissing(String::new())),
            "git was not found: install it, then use Detect again on Git's Marketplace page (Settings › Marketplace › Git)"
        );
        assert_eq!(
            s(RunError::NotGranted(String::new())),
            "git is not among the programs granted to the Git plugin: if it was blocked, press Unblock under What it may touch in Git's settings (Settings › Plugins › Git), then Grant again; if it was only removed, press Grant again there"
        );
        assert_eq!(
            s(RunError::CwdRefused("no".into())),
            "the working folder /workspace/sub is outside the folders granted to the Git plugin"
        );
        assert_eq!(
            s(RunError::EnvRefused("PATH".into())),
            "git could not be started: an environment value was refused (PATH)"
        );
        assert_eq!(
            s(RunError::Busy),
            "too many git commands run at once: try again in a moment"
        );
        assert_eq!(
            s(RunError::Failed("os error".into())),
            "git could not be started: os error"
        );
    }

    #[test]
    fn a_state_reads_as_its_wit_case_and_only_ready_runs() {
        let states = [
            (ProgramState::Ready, "ready", true),
            (ProgramState::Missing, "missing", false),
            (ProgramState::NotGranted, "not-granted", false),
        ];
        for (state, code, ready) in states {
            assert_eq!((state.code(), state.is_ready()), (code, ready));
            assert_eq!(state.to_string(), code);
        }
    }

    #[test]
    fn builds_a_request() {
        let r = Request::new("rg", ["--json", "x"])
            .cwd("/workspace")
            .timeout_ms(500);
        assert_eq!(r.args, ["--json", "x"]);
        assert_eq!(
            (r.cwd.as_deref(), r.timeout_ms, r.env.len()),
            (Some("/workspace"), Some(500), 0)
        );
    }
}
