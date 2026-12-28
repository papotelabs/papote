//! The three tools' schemas and what a call must hold (wiki: Core tools and cards ›
//! `papote.run_trimmed` › Input; Token savings › 2. Trimmed runs and logs). A call that does not
//! fit is the call's error, `invalid params: …`, before anything runs.

use super::output::OutputId;
use super::settings::COMMAND_TRIM_LINES_RANGE;
use crate::plugin::permissions::parse_program;
use serde::Deserialize;
use serde_json::{Value, json};

/// Dotted name of the command tool.
pub const RUN_TRIMMED: &str = "papote.run_trimmed";
/// Dotted name of the log tool.
pub const TRIM_LOG: &str = "papote.trim_log";
/// Dotted name of the saved-output reader.
pub const READ_OUTPUT: &str = "papote.read_output";

/// The longest timeout a call may ask, in seconds (a day): past it the timer is meaningless.
pub const MAX_TIMEOUT_SECONDS: u64 = 86_400;

/// `papote.run_trimmed`'s description for the model.
pub const RUN_TRIMMED_DESCRIPTION: &str = "Run a program and get its output, compacted for \
reading. `argv` is the program and its arguments, passed verbatim, never a shell line: argv[0] \
is a program name found on PATH (`cargo`), never a path. The first line of the result says \
whether it was compacted, the real exit code and the output id; papote__read_output reads the \
full output. Colour codes are removed from every result. A non-zero exit is not an error: judge \
it by the exit code. The workspace's approval level decides each program and host: it runs, the \
person is asked first, or it is refused with the reason. A host refused during a run is named in \
the result and the person is asked; retry only when told it is allowed.";

/// `papote.trim_log`'s description.
pub const TRIM_LOG_DESCRIPTION: &str = "What failed in a large log: its failure lines first (a \
Vitest log: its distinct errors), then the lines that only hold a word such as \"error\", \
identical lines joined, with their line numbers and how many were left out: give exactly one of \
`output` (an output id, out_<n>) or `path` (a file inside the working folder).";

/// `papote.read_output`'s description.
pub const READ_OUTPUT_DESCRIPTION: &str = "Lines `from` to `to` (1-based, inclusive) of a saved \
command output, by its id (out_<n>), without colour codes. A read is capped in lines and \
characters (the workspace's settings): a longer range returns what fits and says where to \
continue; a very long line is cut.";

/// The `inputSchema` of `papote.run_trimmed`.
pub fn run_trimmed_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["argv"],
        "properties": {
            "argv": { "type": "array", "minItems": 1, "items": { "type": "string" },
                "description": "The program (a name found on PATH) and its arguments, verbatim." },
            "cwd": { "type": "string",
                "description": "The folder to run in; default the working folder. Inside it." },
            "timeoutSeconds": { "type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT_SECONDS,
                "description": "Default: the workspace's setting. The process tree is killed after it." },
            "raw": { "type": "boolean",
                "description": "Skip compaction; colour codes are still removed and the size cap applies." }
        }
    })
}

/// The `inputSchema` of `papote.trim_log`.
pub fn trim_log_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "output": { "type": "string", "pattern": "^out_[0-9]+$" },
            "path": { "type": "string" },
            "maxLines": { "type": "integer", "minimum": 1, "maximum": *COMMAND_TRIM_LINES_RANGE.end(),
                "description": "Default: the workspace's setting." }
        }
    })
}

/// The `inputSchema` of `papote.read_output`.
pub fn read_output_schema() -> Value {
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["output", "from", "to"],
        "properties": {
            "output": { "type": "string", "pattern": "^out_[0-9]+$" },
            "from": { "type": "integer", "minimum": 1 },
            "to": { "type": "integer", "minimum": 1 }
        }
    })
}

/// A checked `papote.run_trimmed` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunInput {
    /// The program (a bare name) and its arguments.
    pub argv: Vec<String>,
    /// The folder asked for, as given; `None`: the working folder.
    pub cwd: Option<String>,
    /// Seconds, when given.
    pub timeout_seconds: Option<u64>,
    /// Skip `rtk`.
    pub raw: bool,
}

/// A program name as `argv[0]` must give it: a bare name (`cargo`), never a path or a version
/// constraint. It is found on `PATH` when the command runs.
pub fn check_program_name(name: &str) -> Result<(), String> {
    let parsed = parse_program(name)?;
    if parsed.constraint.is_some() || parsed.name != name {
        return Err(format!("{name:?} is not a bare program name"));
    }
    Ok(())
}

fn invalid(e: impl std::fmt::Display) -> String {
    format!("invalid params: {e}")
}

/// Reads a `papote.run_trimmed` call.
pub fn parse_run(input: &Value) -> Result<RunInput, String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields, rename_all = "camelCase")]
    struct Wire {
        argv: Vec<String>,
        #[serde(default)]
        cwd: Option<String>,
        #[serde(default)]
        timeout_seconds: Option<u64>,
        #[serde(default)]
        raw: bool,
    }
    let w: Wire = serde_json::from_value(input.clone()).map_err(invalid)?;
    let Some(program) = w.argv.first() else {
        return Err(invalid("argv is empty"));
    };
    check_program_name(program).map_err(|_| {
        invalid(format!(
            "argv[0] must be a program name (cargo), not a path or a shell line: {program:?}"
        ))
    })?;
    if w.argv.iter().any(|a| a.contains('\0')) {
        return Err(invalid("an argument holds a NUL character"));
    }
    // The gate's card shows the command line whole, hidden characters as their escapes; one it
    // would have to cut is one the person could not judge, so it is not run.
    let shown = crate::card_text::visible(&crate::engine::command_words::shell_words(&w.argv));
    if shown.chars().count() > crate::card_text::ARGUMENTS_MAX {
        return Err(invalid(format!(
            "the command line is over {} characters as the person would read it: write the \
             long text to a file and pass its path",
            crate::card_text::ARGUMENTS_MAX
        )));
    }
    if let Some(t) = w.timeout_seconds
        && !(1..=MAX_TIMEOUT_SECONDS).contains(&t)
    {
        return Err(invalid(format!(
            "timeoutSeconds must be 1 to {MAX_TIMEOUT_SECONDS}"
        )));
    }
    if let Some(cwd) = &w.cwd {
        if cwd.trim().is_empty() {
            return Err(invalid("cwd is empty"));
        }
        if cwd.contains('\0') {
            return Err(invalid("cwd holds a NUL character"));
        }
    }
    Ok(RunInput {
        argv: w.argv,
        cwd: w.cwd,
        timeout_seconds: w.timeout_seconds,
        raw: w.raw,
    })
}

/// A checked `papote.read_output` call: the output and the 1-based inclusive range.
pub fn parse_read(input: &Value) -> Result<(OutputId, usize, usize), String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Wire {
        output: String,
        from: usize,
        to: usize,
    }
    let w: Wire = serde_json::from_value(input.clone()).map_err(invalid)?;
    let id = OutputId::parse(&w.output).map_err(invalid)?;
    if w.from == 0 || w.to == 0 {
        return Err(invalid("from and to start at 1"));
    }
    Ok((id, w.from, w.to))
}

/// Where `papote.trim_log` reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogSource {
    /// A saved output.
    Output(OutputId),
    /// A file, as given (inside the working folder).
    Path(String),
}

/// A checked `papote.trim_log` call: the source and the most lines to show, at most the top of
/// [`COMMAND_TRIM_LINES_RANGE`] (a larger `maxLines` is lowered, not refused).
pub fn parse_trim(input: &Value) -> Result<(LogSource, Option<usize>), String> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields, rename_all = "camelCase")]
    struct Wire {
        #[serde(default)]
        output: Option<String>,
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        max_lines: Option<usize>,
    }
    let w: Wire = serde_json::from_value(input.clone()).map_err(invalid)?;
    if w.max_lines == Some(0) {
        return Err(invalid("maxLines must be at least 1"));
    }
    let source = match (w.output, w.path) {
        (Some(o), None) => LogSource::Output(OutputId::parse(&o).map_err(invalid)?),
        (None, Some(p)) if !p.trim().is_empty() => LogSource::Path(p),
        (Some(_), Some(_)) => return Err(invalid("give output or path, not both")),
        _ => return Err(invalid("give output or path")),
    };
    let most = *COMMAND_TRIM_LINES_RANGE.end() as usize;
    Ok((source, w.max_lines.map(|m| m.min(most))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_takes_argv_never_a_shell_line() {
        let ok =
            parse_run(&json!({ "argv": ["cargo", "test", "--", "a b"], "raw": true })).unwrap();
        assert_eq!(ok.argv[3], "a b");
        assert!(ok.raw && ok.cwd.is_none() && ok.timeout_seconds.is_none());
        for bad in [
            json!({ "argv": [] }),
            json!({ "argv": ["cargo test"] }),
            json!({ "argv": ["/usr/bin/cargo"] }),
            json!({ "argv": ["C:\\bin\\cargo.exe"] }),
            json!({ "argv": ["cargo"], "env": {} }),
            json!({ "argv": ["cargo"], "timeoutSeconds": 0 }),
            json!({ "argv": ["cargo"], "cwd": " " }),
            json!({ "argv": ["cargo", "a\u{0}b"] }),
        ] {
            assert!(
                parse_run(&bad).unwrap_err().starts_with("invalid params"),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_command_line_the_card_would_cut_is_refused() {
        use crate::card_text::ARGUMENTS_MAX;
        let fits = json!({ "argv": ["echo", "a".repeat(ARGUMENTS_MAX - 5)] });
        assert!(parse_run(&fits).is_ok());
        let long = json!({ "argv": ["echo", "a".repeat(ARGUMENTS_MAX)] });
        assert!(parse_run(&long).unwrap_err().contains("characters"));
        // Counted as shown: hidden characters are escapes of six characters or more.
        let hidden = json!({ "argv": ["echo", "\u{200B}".repeat(ARGUMENTS_MAX / 8)] });
        assert!(parse_run(&hidden).is_err());
    }

    #[test]
    fn reads_and_logs_are_checked() {
        let (id, from, to) = parse_read(&json!({ "output": "out_2", "from": 1, "to": 9 })).unwrap();
        assert_eq!((id.as_str(), from, to), ("out_2", 1, 9));
        assert!(parse_read(&json!({ "output": "x", "from": 1, "to": 2 })).is_err());
        assert!(parse_read(&json!({ "output": "out_1", "from": 0, "to": 2 })).is_err());
        let both = json!({ "output": "out_1", "path": "a.log" });
        assert_eq!(
            parse_trim(&both).unwrap_err(),
            "invalid params: give output or path, not both"
        );
        let (_, max) = parse_trim(&json!({ "output": "out_1", "maxLines": 1_000_000 })).unwrap();
        assert_eq!(max, Some(1_000));
        assert_eq!(
            parse_run(&json!({ "argv": ["cargo"], "cwd": "a\u{0}" })).unwrap_err(),
            "invalid params: cwd holds a NUL character"
        );
        let (src, max) = parse_trim(&json!({ "path": "a.log", "maxLines": 5 })).unwrap();
        assert_eq!((src, max), (LogSource::Path("a.log".into()), Some(5)));
        assert!(parse_trim(&json!({})).is_err());
    }
}
