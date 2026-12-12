//! The end of a workspace container's log, as `docker logs` gives it: stdout and stderr merged back
//! into the order they were written in, by the timestamps `--timestamps` adds, which are then
//! dropped.

use serde::Serialize;

use crate::engine;
use crate::host::{Host, Run, WORKSPACE};

pub const DEFAULT_LINES: u32 = 200;
/// Cut further to the call's time left.
const LOGS_TIMEOUT_MS: u32 = 10_000;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Line {
    pub stream: &'static str,
    pub text: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Logs {
    pub id: String,
    pub lines: Vec<Line>,
}

/// The `logLines` setting, else 200; kept within 10–1000.
pub fn lines_setting(settings: &serde_json::Value) -> u32 {
    settings.get("logLines").and_then(serde_json::Value::as_u64).map_or(DEFAULT_LINES, |n| n.clamp(10, 1000) as u32)
}

/// The last `lines` of container `id`, which must be one of `ids` (the workspace's).
pub fn read(host: &mut dyn Host, program: &str, ids: &[String], id: &str, lines: u32) -> Result<Logs, String> {
    if !ids.iter().any(|known| known == id) {
        return Err(format!("{id} is not one of this workspace's containers"));
    }
    engine::check(program).map_err(|error| error.message().to_owned())?;
    let run = Run {
        program: program.to_owned(),
        args: ["logs", "--timestamps", "--tail", &lines.to_string(), id].map(str::to_owned).to_vec(),
        cwd: WORKSPACE.to_owned(),
        timeout_ms: engine::time_left(host, LOGS_TIMEOUT_MS).ok_or("the call ran out of time before the log was read; press Read again")?,
    };
    let output = host.run(&run).map_err(|error| error.sentence(program, "Docker", WORKSPACE))?;
    if output.exit_code != Some(0) {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(engine::failure(&format!("`{program} logs`"), output.exit_code, stderr.trim()));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    Ok(Logs { id: id.to_owned(), lines: merge(&stdout, &stderr, lines as usize) })
}

/// Both streams in time order, the timestamps dropped, the last `keep` lines.
pub fn merge(stdout: &str, stderr: &str, keep: usize) -> Vec<Line> {
    let mut all: Vec<(String, Line)> = Vec::new();
    for (stream, text) in [("stdout", stdout), ("stderr", stderr)] {
        for line in text.lines() {
            let (stamp, rest) = match line.split_once(' ') {
                Some((stamp, rest)) if stamp.len() >= 20 && stamp.as_bytes()[4] == b'-' => (sort_key(stamp), rest),
                _ => (String::new(), line),
            };
            all.push((stamp, Line { stream, text: rest.to_owned() }));
        }
    }
    // Stable: lines of one stream with the same time keep their order.
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let skip = all.len().saturating_sub(keep);
    all.into_iter().skip(skip).map(|(_, line)| line).collect()
}

/// `2026-11-29T10:00:00.5Z` sorted as text: the fraction padded to nine digits (Docker drops its
/// trailing zeros).
fn sort_key(stamp: &str) -> String {
    let stamp = stamp.trim_end_matches('Z');
    let (seconds, fraction) = stamp.split_once('.').unwrap_or((stamp, ""));
    format!("{seconds}.{fraction:0<9}")
}
