//! A provider's command-line tool as `<program> --version` run through `papote:process` shows it:
//! found or not, its version, or why it could not be read. The path is the one Papote recorded
//! when the plugin was granted the program; the component cannot read it. The program is run only
//! once `programs::state` says it is ready ([`Cli::detect`]).

use papote_plugin_sdk::programs::{ProgramState, Request, RunError, RunOutput};
use serde_json::{Value, json};

/// How long `<program> --version` may take, in milliseconds: within the handler's 15 s.
pub const VERSION_TIMEOUT_MS: u32 = 10_000;
/// The most characters of the program's own message kept in a problem.
const MAX_MESSAGE: usize = 300;
/// The most characters of a version kept.
const MAX_VERSION: usize = 64;

/// One provider's tool: what to run and how its output names the version.
pub struct Cli {
    program: &'static str,
    plugin: &'static str,
    version_of: fn(&[u8]) -> Option<String>,
}

impl Cli {
    /// The granted `program` of the plugin called `plugin` (in the words of
    /// [`RunError::sentence`]), whose output `version_of` reads the version from.
    pub const fn new(
        program: &'static str,
        plugin: &'static str,
        version_of: fn(&[u8]) -> Option<String>,
    ) -> Self {
        Cli {
            program,
            plugin,
            version_of,
        }
    }

    /// The one run the plugin makes: `<program> --version`, in `/data`.
    pub fn version_request(&self) -> Request {
        Request::new(self.program, ["--version"]).timeout_ms(VERSION_TIMEOUT_MS)
    }

    /// The tool's state as the views read it. `state` is how the program stands for the plugin
    /// (`programs::state`, which asks nobody and runs nothing), and `run` starts
    /// [`Cli::version_request`]: it is called only for a program that is ready, so a tool that
    /// is not installed, or not granted, raises no refusal for the person.
    pub fn detect(
        &self,
        state: ProgramState,
        run: impl FnOnce(&Request) -> Result<RunOutput, RunError>,
        now: u64,
    ) -> Value {
        match state {
            ProgramState::Ready => self.inspect(run(&self.version_request()), now),
            ProgramState::Missing => absent("missing", now),
            ProgramState::NotGranted => absent("notGranted", now),
        }
    }

    /// `{ found, state, version, problem, detectedAt }` from the run of `<program> --version`;
    /// `state` is `ready`, `missing` (granted, nothing at its path) or `notGranted`.
    pub fn inspect(&self, run: Result<RunOutput, RunError>, now: u64) -> Value {
        let (found, version, problem) = match run {
            Err(RunError::ProgramMissing(_)) => return absent("missing", now),
            Err(RunError::NotGranted(_)) => return absent("notGranted", now),
            Err(e) => (
                true,
                None,
                Some(e.sentence(self.program, self.plugin, "/data")),
            ),
            Ok(out) => self.read_output(&out),
        };
        json!({ "found": found, "state": "ready", "version": version, "problem": problem, "detectedAt": now })
    }

    fn read_output(&self, out: &RunOutput) -> (bool, Option<String>, Option<String>) {
        let program = self.program;
        if out.timed_out {
            let secs = VERSION_TIMEOUT_MS / 1000;
            return (
                true,
                None,
                Some(format!(
                    "{program} --version did not answer within {secs} s"
                )),
            );
        }
        if out.exit_code != Some(0) {
            let how = match out.exit_code {
                Some(code) => format!("{program} --version ended with exit code {code}"),
                None => format!("{program} --version was stopped"),
            };
            let said = first_line(&out.stderr).or_else(|| first_line(&out.stdout));
            let problem = match said {
                Some(line) => format!("{how}: {line}"),
                None => how,
            };
            return (true, None, Some(problem));
        }
        match (self.version_of)(&out.stdout) {
            Some(v) => (true, Some(v), None),
            None => (
                true,
                None,
                Some(format!("{program} --version printed no version")),
            ),
        }
    }
}

/// A tool no run would start, with no problem to tell: `state` says which remedy the views give.
fn absent(state: &str, now: u64) -> Value {
    json!({ "found": false, "state": state, "version": null, "problem": null, "detectedAt": now })
}

/// Whether `word` is a version: `0.21.0`, `0.99.0-alpha.2`. It starts with a digit, holds a dot
/// and is made only of the characters a version has.
pub fn is_version(word: &str) -> bool {
    word.len() <= MAX_VERSION
        && word.starts_with(|c: char| c.is_ascii_digit())
        && word.contains('.')
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
}

/// The first line of text that is not blank, cut and without control characters.
pub fn first_line(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let clean: String = line.chars().filter(|c| !c.is_control()).collect();
    Some(match clean.char_indices().nth(MAX_MESSAGE) {
        Some((at, _)) => format!("{}…", &clean[..at]),
        None => clean,
    })
}

#[cfg(test)]
mod tests;
