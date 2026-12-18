//! The Codex CLI's state from `codex --version` run through `papote:process`: found or not, its
//! version, or why it could not be read. The path is the one Papote recorded when the plugin was
//! granted `codex`; the component cannot read it. Nothing about the sign-in: see lib.rs.

use papote_plugin_sdk::programs::{Request, RunError, RunOutput};
use serde_json::{Value, json};

/// The program's granted name.
pub const PROGRAM: &str = "codex";
/// The plugin's name, in the words of [`RunError::sentence`].
pub const PLUGIN: &str = "Codex";
/// How long `codex --version` may take, in milliseconds: within the handler's 15 s.
pub const VERSION_TIMEOUT_MS: u32 = 10_000;
/// The most characters of the program's own message kept in a problem.
const MAX_MESSAGE: usize = 300;
/// The most characters of a version kept.
const MAX_VERSION: usize = 64;

/// The one run the plugin makes: `codex --version`, in `/data`.
pub fn version_request() -> Request {
    Request::new(PROGRAM, ["--version"]).timeout_ms(VERSION_TIMEOUT_MS)
}

/// `{ found, version, problem, detectedAt }` from the run of `codex --version`.
pub fn inspect(run: Result<RunOutput, RunError>, now: u64) -> Value {
    let (found, version, problem) = match run {
        Err(RunError::ProgramMissing(_)) => (false, None, None),
        Err(e) => (
            !e.is_missing(),
            None,
            Some(e.sentence(PROGRAM, PLUGIN, "/data")),
        ),
        Ok(out) => read_output(&out),
    };
    json!({ "found": found, "version": version, "problem": problem, "detectedAt": now })
}

fn read_output(out: &RunOutput) -> (bool, Option<String>, Option<String>) {
    if out.timed_out {
        let secs = VERSION_TIMEOUT_MS / 1000;
        return (
            true,
            None,
            Some(format!("codex --version did not answer within {secs} s")),
        );
    }
    if out.exit_code != Some(0) {
        let how = match out.exit_code {
            Some(code) => format!("codex --version ended with exit code {code}"),
            None => "codex --version was stopped".to_owned(),
        };
        let said = first_line(&out.stderr).or_else(|| first_line(&out.stdout));
        let problem = match said {
            Some(line) => format!("{how}: {line}"),
            None => how,
        };
        return (true, None, Some(problem));
    }
    match version_of(&out.stdout) {
        Some(v) => (true, Some(v), None),
        None => (
            true,
            None,
            Some("codex --version printed no version".to_owned()),
        ),
    }
}

/// `codex-cli 0.98.0` → `0.98.0`: the first word that starts with a digit and holds a dot, made
/// only of the characters a version has.
pub fn version_of(stdout: &[u8]) -> Option<String> {
    String::from_utf8_lossy(stdout)
        .split_whitespace()
        .map(|w| w.strip_prefix('v').unwrap_or(w))
        .find(|w| {
            w.len() <= MAX_VERSION
                && w.starts_with(|c: char| c.is_ascii_digit())
                && w.contains('.')
                && w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
        })
        .map(str::to_owned)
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
