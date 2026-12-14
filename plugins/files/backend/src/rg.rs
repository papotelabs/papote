//! Searching with `rg` (ripgrep), run through the runner's `papote:process` (wiki: Plugin
//! sandbox › Programs). `rg` is declared as the optional permission `program:rg`: the core finds it on
//! the `PATH` when the plugin is added (and by **Detect again**) and records its path. When it is
//! not installed it has no recorded path, so the run is refused (`not-granted` or
//! `program-missing`) and Files uses its own search ([`crate::search`]).
//! A run that passes its time ([`Budget`]), or whose output passes the runner's cap, is not
//! followed by Files' own search ([`is_final`]).

use crate::limits::Limits;
use crate::workspace::Workspace;
use serde_json::Value;
use std::path::Path;
use std::time::Instant;

pub use papote_plugin_sdk::programs::RunOutput;

/// Runs a granted program (the runner's `process.run`).
pub trait Programs {
    /// Runs `program` in `cwd`, a root's folder as the component names it (`/workspace/…`).
    /// `Err` says why it did not start (`program-missing: rg`, `not-granted: rg`…). The run is
    /// killed after `timeout_ms`; `None` is the runner's own timeout (120 s).
    fn run(&mut self, cwd: &Path, program: &str, args: &[String], timeout_ms: Option<u32>) -> Result<RunOutput, String>;

    /// When the call's work must stop, Files' own walk too: none without a [`Budget`].
    fn deadline(&self) -> Option<Instant> {
        None
    }
}

/// What an rg run that passed its time answers: Files does not then search by itself, which
/// would be slower still and pass the call's own time.
pub const TIMED_OUT: &str = "rg timed out";

/// What an rg run whose output passed the runner's cap answers: the largest searches, which
/// Files' own walk would only make slower.
pub const TOO_MUCH: &str = "rg found more than the runner passes back";

/// Whether rg's failure ends the search rather than hand it to Files' own walk.
pub fn is_final(why: &str) -> bool {
    why == TIMED_OUT || why == TOO_MUCH
}

/// Below this, a run is not started: it could find nothing in time.
const LEAST_MS: u128 = 200;

/// The programs of one call, with the time they may take between them: a handler has 15 s in
/// all and a tool call 120 s (wiki: Plugin runtime), so the runs of one call get less, leaving
/// the rest of the call its time. Each run gets what is left.
pub struct Budget<'a> {
    inner: &'a mut dyn Programs,
    until: std::time::Instant,
}

impl<'a> Budget<'a> {
    pub fn new(inner: &'a mut dyn Programs, ms: u64) -> Budget<'a> {
        Budget {
            inner,
            until: std::time::Instant::now() + std::time::Duration::from_millis(ms),
        }
    }
}

impl Programs for Budget<'_> {
    fn run(&mut self, cwd: &Path, program: &str, args: &[String], timeout_ms: Option<u32>) -> Result<RunOutput, String> {
        let left = self.until.saturating_duration_since(std::time::Instant::now()).as_millis();
        if left < LEAST_MS {
            return Err(TIMED_OUT.to_owned());
        }
        let left = u32::try_from(left).unwrap_or(u32::MAX);
        self.inner.run(cwd, program, args, Some(timeout_ms.map_or(left, |t| t.min(left))))
    }

    fn deadline(&self) -> Option<Instant> {
        Some(self.until)
    }
}

/// What is searched and how.
pub struct Query<'a> {
    pub pattern: &'a str,
    pub regex: bool,
    pub case_sensitive: bool,
}

/// The folder (`.` for the root) and an optional glob, relative to the root, which rg runs in.
pub struct Scope<'a> {
    pub root: &'a Workspace,
    pub dir: &'a str,
    pub glob: Option<&'a str>,
}

fn common(limits: &Limits, scope: &Scope) -> Vec<String> {
    let mut a: Vec<String> = ["--no-messages", "--hidden", "--no-require-git", "--glob", "!.git"].map(String::from).to_vec();
    if !scope.root.folder.is_empty() {
        // A root inside the workspace (a worktree): the .gitignore files above it are not its
        // own, and Files' own walk reads none above the root either.
        a.push("--no-ignore-parent".into());
    }
    for ex in &limits.exclude {
        a.push("--glob".into());
        a.push(format!("!{ex}"));
    }
    if !limits.respect_gitignore {
        a.push("--no-ignore-vcs".into());
    }
    if let Some(g) = scope.glob {
        a.push("--glob".into());
        a.push(g.to_owned());
    }
    a
}

/// The folder rg searches: the workspace for a glob, whose pattern is relative to it.
fn dir_arg(scope: &Scope) -> String {
    if scope.glob.is_some() { ".".into() } else { scope.dir.to_owned() }
}

fn query_args(a: &mut Vec<String>, q: &Query) {
    a.push(if q.case_sensitive { "-s" } else { "-i" }.into());
    if !q.regex {
        a.push("-F".into());
    }
    a.push("-e".into());
    a.push(q.pattern.to_owned());
}

/// rg's answer, or why it gave none (Files then searches itself).
fn run(programs: &mut dyn Programs, scope: &Scope, args: Vec<String>) -> Result<Vec<u8>, String> {
    let out = programs.run(&scope.root.root, "rg", &args, None)?;
    if out.timed_out {
        return Err(TIMED_OUT.into());
    }
    if out.dropped > 0 {
        return Err(TOO_MUCH.into());
    }
    match out.exit_code {
        Some(0) | Some(1) => Ok(out.stdout),
        // 2: an error; with output, some files could not be read and the rest is good.
        Some(2) if !out.stdout.is_empty() => Ok(out.stdout),
        code => Err(format!("rg failed (exit {code:?})")),
    }
}

/// A path as rg prints it, relative to the workspace with `/`.
pub fn clean_path(p: &str) -> String {
    let p = p.replace('\\', "/");
    p.strip_prefix("./").map(str::to_owned).unwrap_or(p)
}

/// Matching lines per file: `(path, count)`.
pub fn counts(programs: &mut dyn Programs, limits: &Limits, scope: &Scope, q: &Query) -> Result<Vec<(String, usize)>, String> {
    let mut a = common(limits, scope);
    a.extend(["--count", "--null"].map(String::from));
    query_args(&mut a, q);
    a.push("--".into());
    a.push(dir_arg(scope));
    let out = run(programs, scope, a)?;
    let text = String::from_utf8_lossy(&out);
    let mut files = Vec::new();
    for line in text.lines() {
        let Some((path, count)) = line.split_once('\0') else { continue };
        if let Ok(n) = count.trim().parse() {
            files.push((clean_path(path), n));
        }
    }
    files.sort();
    Ok(files)
}

/// Up to `max` matching lines of each file: `(path, line, text)`.
pub fn lines(programs: &mut dyn Programs, limits: &Limits, scope: &Scope, q: &Query, max: usize) -> Result<Vec<(String, usize, String)>, String> {
    let mut a = common(limits, scope);
    a.extend(["--json".into(), "--max-count".into(), max.to_string()]);
    query_args(&mut a, q);
    a.push("--".into());
    a.push(dir_arg(scope));
    let out = run(programs, scope, a)?;
    let mut found = Vec::new();
    for line in String::from_utf8_lossy(&out).lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        if v["type"] != "match" {
            continue;
        }
        let d = &v["data"];
        let (Some(path), Some(n)) = (d["path"]["text"].as_str(), d["line_number"].as_u64()) else {
            continue;
        };
        let text = d["lines"]["text"].as_str().unwrap_or("(not UTF-8)");
        let text = text.trim_end_matches(['\n', '\r']).to_owned();
        found.push((clean_path(path), n as usize, text));
    }
    Ok(found)
}

/// The files of the scope, skips applied.
pub fn files(programs: &mut dyn Programs, limits: &Limits, scope: &Scope) -> Result<Vec<String>, String> {
    let mut a = common(limits, scope);
    a.push("--files".into());
    a.push("--".into());
    a.push(dir_arg(scope));
    let out = run(programs, scope, a)?;
    let mut files: Vec<String> = String::from_utf8_lossy(&out).lines().map(clean_path).collect();
    files.sort();
    Ok(files)
}
