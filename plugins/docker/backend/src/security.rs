//! The slot `security.container`, which the Security plugin offers and this plugin fills: the
//! scanner containers Security wants run, built, polled and killed here, so Security never runs
//! `docker` itself. Enforced here whatever the caller sends: the image tag's shape, the first
//! word of the command, the one fixed set of `docker run` flags, the cache volume, the folders a
//! run does not see (`security_hide.rs`), the number of runs at once and their time limit.
//!
//! **The wall is the run's flags**, not the image: `build` takes any Dockerfile under a
//! `papote-security-scanners:<hex>` tag (its `RUN` steps have the network), and `argv` is the
//! command given to that image's own `ENTRYPOINT`, never read by `docker` as a flag. What holds
//! whatever the image is: the workspace mounted read-only at `/src`, `--cap-drop=ALL`,
//! `no-new-privileges`, the pids limit, and no network unless the call asks for it. Only the
//! Security plugin, which offers the slot, can call it (the core's `slot.call`). A scanner's output can hold secrets: it stays in memory,
//! is never logged and is forgotten once read to the end (or after ten minutes).

use std::collections::BTreeMap;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::Path;

use serde_json::{Value, json};

use crate::engine;
use crate::host::{Ended, Host, Run, WORKSPACE};
use crate::jobs::now;

/// The slot this handler fills, and the only caller it answers for.
pub const SLOT: &str = "security.container";
/// The first word of a scanner run's command (`argv[0]`): a check of what Security asks for, not a
/// wall (the image's `ENTRYPOINT`, which Security writes, decides what runs).
/// `papote-semgrep` is the image's Semgrep on a copy of the repository in the container's own disk.
pub const PROGRAMS: [&str; 9] = ["gitleaks", "trufflehog", "osv-scanner", "trivy", "semgrep", "papote-semgrep", "cargo-audit", "pnpm", "npm"];
const TAG_PREFIX: &str = "papote-security-scanners:";
const VOLUME_PREFIX: &str = "papote-security-";
const CACHE_ROOT: &str = "/home/scanner/";
const NAME_PREFIX: &str = "papote-security-";
const MAX_JOBS: usize = 4;
const MAX_DOCKERFILE: usize = 64 * 1024;
const MAX_TIMEOUT_MS: u64 = 240 * 60 * 1000;
const BUILD_TIMEOUT_MS: u32 = 60 * 60 * 1000;
/// One `poll` answer carries at most this much output (stdout and stderr together).
const CHUNK: usize = 700 * 1024;
/// How long an ended run's output is kept for Security to read.
const KEEP_SECS: u64 = 600;
/// Each probe/inspect program run must end well inside the slot call's 10 s (and is cut further
/// to the call's time left).
const QUICK_MS: u32 = 3_500;
/// `rm -f` of a run's container, in the background.
const REMOVE_MS: u32 = 30_000;
const MAX_ARGS: usize = 256;
const MAX_ARG_LEN: usize = 16 * 1024;

enum State {
    Running,
    Ended(Ended, u64),
}

struct Job {
    host_handle: u64,
    /// The container's name, for a run (to `rm -f` it).
    name: Option<String>,
    started: u64,
    limit_secs: u64,
    kill_asked: bool,
    state: State,
}

/// The runs and builds under way or ended and not yet read.
#[derive(Default)]
pub struct Security {
    jobs: BTreeMap<String, Job>,
    /// The `rm -f` runs started and not yet ended, polled at each call until they end.
    removals: Vec<u64>,
    /// The leftover labelled containers of an earlier run of the plugin were removed.
    swept: bool,
}

/// Whether `tag` is `papote-security-scanners:` and 12 to 64 lowercase hex digits.
pub fn valid_tag(tag: &str) -> bool {
    tag.strip_prefix(TAG_PREFIX).is_some_and(|hex| (12..=64).contains(&hex.len()) && hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
}

/// Whether `volume` is `papote-security-` and 1 to 40 of `a-z`, `0-9`, `-`.
pub fn valid_volume(volume: &str) -> bool {
    volume
        .strip_prefix(VOLUME_PREFIX)
        .is_some_and(|rest| (1..=40).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
}

/// Whether `target` is a plain path under `/home/scanner/` (no `..`, no `:` or `,` that would add
/// mount options).
pub fn valid_target(target: &str) -> bool {
    target.strip_prefix(CACHE_ROOT).is_some_and(|rest| {
        !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
            && rest.split('/').all(|part| part != "..")
    })
}

fn random_hex() -> String {
    let state = RandomState::new();
    let mut out = String::new();
    for round in 0..2u8 {
        let mut hasher = state.build_hasher();
        hasher.write_u8(round);
        hasher.write_u64(now());
        out.push_str(&format!("{:016x}", hasher.finish()));
    }
    out
}

fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key).and_then(Value::as_str).ok_or_else(|| format!("{key} must be a string"))
}

fn tag_of(args: &Value) -> Result<&str, String> {
    let tag = text(args, "tag")?;
    if valid_tag(tag) { Ok(tag) } else { Err(format!("the image tag {tag:?} is not one of Security's scanner images")) }
}

/// The program `run` starts: `argv` after the checks, the fixed flags around it, and an empty
/// tmpfs over each folder of `hide` (`security_hide.rs`).
pub fn run_args(name: &str, tag: &str, network: bool, workdir: bool, cache: Option<(&str, &str)>, hide: &[String], argv: &[String]) -> Vec<String> {
    let mut args: Vec<String> = [
        "run",
        "--rm",
        "--name",
        name,
        "--label",
        crate::security_sweep::LABEL,
        "--cap-drop=ALL",
        "--security-opt=no-new-privileges",
        "--pids-limit=512",
        "-v",
        "${workspace}:/src:ro",
    ]
    .map(str::to_owned)
    .to_vec();
    if let Some((volume, target)) = cache {
        args.push("-v".to_owned());
        args.push(format!("{volume}:{target}"));
    }
    args.extend(crate::security_hide::mounts(hide));
    if !network {
        args.push("--network=none".to_owned());
    }
    if workdir {
        args.push("-w".to_owned());
        args.push("/src".to_owned());
    }
    args.push(tag.to_owned());
    args.extend(argv.iter().cloned());
    args
}

fn check_argv(args: &Value) -> Result<Vec<String>, String> {
    let list = args.get("argv").and_then(Value::as_array).ok_or("argv must be a list of strings")?;
    if list.is_empty() || list.len() > MAX_ARGS {
        return Err(format!("argv holds 1 to {MAX_ARGS} arguments"));
    }
    let mut argv = Vec::with_capacity(list.len());
    for item in list {
        let arg = item.as_str().ok_or("argv must be a list of strings")?;
        if arg.len() > MAX_ARG_LEN || arg.contains('\0') {
            return Err("an argument of argv is too long or holds a NUL".to_owned());
        }
        argv.push(arg.to_owned());
    }
    if !PROGRAMS.contains(&argv[0].as_str()) {
        return Err(format!("{:?} is not a scanner this plugin runs", argv[0]));
    }
    Ok(argv)
}

/// Where a piece of `buf` that starts at `start` ends when it is cut near `end`: on a UTF-8
/// character boundary, and past `start` whenever `start` is inside the buffer, so that a page
/// always advances (binary output has runs of bytes that never form a character; the piece is
/// then one byte, or one character when a whole one follows, at most 4 bytes).
fn cut_end(buf: &[u8], start: usize, end: usize) -> usize {
    if end >= buf.len() {
        return buf.len();
    }
    let is_tail = |b: u8| (0x80..=0xBF).contains(&b);
    let wanted = end;
    let mut end = end;
    // A character has at most 3 continuation bytes: a longer run is not text, cut as asked.
    while end > start && wanted - end < 3 && is_tail(buf[end]) {
        end -= 1;
    }
    if is_tail(buf[end]) && end > start {
        end = wanted;
    }
    if end <= start {
        end = start + 1;
        while end < buf.len() && end - start < 4 && is_tail(buf[end]) {
            end += 1;
        }
    }
    end
}

/// The part of an ended run's output at combined position `offset` (stdout then stderr), at most
/// [`CHUNK`] bytes: `(stdout, stderr, next offset)`.
fn slice(ended: &Ended, offset: usize) -> (String, String, usize) {
    let (out, err) = (&ended.stdout, &ended.stderr);
    let total = out.len() + err.len();
    let start = offset.min(total);
    let s0 = start.min(out.len());
    let s1 = cut_end(out, s0, s0 + CHUNK);
    let mut next = s1;
    let mut stderr = String::new();
    if s1 == out.len() {
        let e0 = start.saturating_sub(out.len());
        let e1 = cut_end(err, e0, e0 + (CHUNK - (s1 - s0)));
        stderr = String::from_utf8_lossy(&err[e0..e1]).into_owned();
        next = out.len() + e1;
    }
    (String::from_utf8_lossy(&out[s0..s1]).into_owned(), stderr, next)
}

fn unknown() -> Value {
    json!({ "running": false, "killed": true, "exitCode": null, "stdout": "", "stderr": "", "more": false })
}

/// The `image` op: whether the image `tag` is on the engine.
fn image_exists(host: &mut dyn Host, program: &str, args: &Value) -> Result<Value, String> {
    let tag = tag_of(args)?;
    engine::check(program).map_err(|e| e.message().to_owned())?;
    match engine::run(host, program, &["image", "inspect", "--format", "{{.Id}}", tag], None, QUICK_MS) {
        Ok(_) => Ok(json!({ "exists": true })),
        Err(error) if error.message().to_lowercase().contains("no such image") || error.message().contains("image not known") => Ok(json!({ "exists": false })),
        Err(error) => Err(error.message().to_owned()),
    }
}

/// The `composeImages` op: the images a compose file of the workspace names, without repeats.
fn compose_images(host: &mut dyn Host, program: &str, args: &Value, compose_ok: &dyn Fn(&str) -> bool) -> Result<Value, String> {
    let file = text(args, "file")?;
    if !compose_ok(file) {
        return Err(format!("{file} is not a compose file of this workspace"));
    }
    engine::check(program).map_err(|e| e.message().to_owned())?;
    let dir = match file.rsplit_once('/') {
        Some((dir, _)) => format!("{WORKSPACE}/{dir}"),
        None => WORKSPACE.to_owned(),
    };
    let path = format!("${{workspace}}/{file}");
    let out = engine::run(host, program, &["compose", "-f", &path, "config", "--images"], Some(&dir), 7_000).map_err(|e| e.message().to_owned())?;
    let mut images: Vec<String> = Vec::new();
    for line in out.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !images.iter().any(|i| i == line) {
            images.push(line.to_owned());
        }
    }
    Ok(json!({ "images": images }))
}

/// The optional cache volume of a `run`: its name and target, both checked.
fn cache_of(args: &Value) -> Result<Option<(&str, &str)>, String> {
    let cache = match args.get("cache") {
        None | Some(Value::Null) => return Ok(None),
        Some(cache) => cache,
    };
    let volume = text(cache, "volume")?;
    let target = text(cache, "target")?;
    if !valid_volume(volume) {
        return Err(format!("the cache volume {volume:?} is refused"));
    }
    if !valid_target(target) {
        return Err(format!("the cache target {target:?} must be a plain path under {CACHE_ROOT}"));
    }
    Ok(Some((volume, target)))
}

impl Security {
    /// Answers one call of the handler: `params` is what the core gives, `{ workspace, slot, args }`.
    /// `compose_ok` says whether a relative path is a compose file of the workspace.
    pub fn call(&mut self, host: &mut dyn Host, program: &str, params: &Value, compose_ok: &dyn Fn(&str) -> bool) -> Result<Value, String> {
        if params.get("slot").and_then(Value::as_str) != Some(SLOT) {
            return Err(format!("this handler fills {SLOT} only"));
        }
        let args = params.get("args").ok_or("args are missing")?;
        let op = text(args, "op")?;
        self.sweep(host, program);
        match op {
            "probe" => Ok(probe(host, program)),
            "image" => image_exists(host, program, args),
            "build" => self.build(host, program, args),
            "run" => self.run(host, program, args),
            "poll" => {
                let handle = text(args, "handle")?;
                let offset = args.get("offset").and_then(Value::as_u64).map_or(0, |o| usize::try_from(o).unwrap_or(usize::MAX));
                Ok(self.poll(host, program, handle, offset))
            }
            "kill" => {
                let handle = text(args, "handle")?;
                Ok(json!({ "killed": self.kill(host, program, handle) }))
            }
            "composeImages" => compose_images(host, program, args, compose_ok),
            other => Err(format!("unknown op {other:?}")),
        }
    }

    /// The `build` op: builds the image `tag` from the Dockerfile text, as a job.
    fn build(&mut self, host: &mut dyn Host, program: &str, args: &Value) -> Result<Value, String> {
        let tag = tag_of(args)?;
        let dockerfile = text(args, "dockerfile")?;
        if dockerfile.trim().is_empty() || dockerfile.len() > MAX_DOCKERFILE {
            return Err(format!("the Dockerfile must hold text of at most {MAX_DOCKERFILE} bytes"));
        }
        engine::check(program).map_err(|e| e.message().to_owned())?;
        self.room()?;
        let run = Run {
            program: program.to_owned(),
            args: ["build", "-t", tag, "-"].map(str::to_owned).to_vec(),
            cwd: WORKSPACE.to_owned(),
            timeout_ms: BUILD_TIMEOUT_MS,
        };
        let host_handle = host.spawn_with_stdin(&run, dockerfile.as_bytes()).map_err(|e| e.sentence(program, "Docker", WORKSPACE))?;
        Ok(json!({ "handle": self.add(host_handle, None, u64::from(BUILD_TIMEOUT_MS) / 1000) }))
    }

    /// The `run` op: runs the scanner container, as a job.
    fn run(&mut self, host: &mut dyn Host, program: &str, args: &Value) -> Result<Value, String> {
        let tag = tag_of(args)?;
        let argv = check_argv(args)?;
        let network = args.get("network").and_then(Value::as_bool).ok_or("network must be true or false")?;
        let workdir = match args.get("workdir") {
            None | Some(Value::Null) => false,
            Some(Value::String(dir)) if dir == "/src" => true,
            Some(_) => return Err("workdir is /src or absent".to_owned()),
        };
        let cache = cache_of(args)?;
        let hide = crate::security_hide::hide_of(args)?;
        let timeout =
            args.get("timeoutMs").and_then(Value::as_u64).filter(|ms| *ms > 0).ok_or("timeoutMs must be a positive whole number")?.min(MAX_TIMEOUT_MS);
        engine::check(program).map_err(|e| e.message().to_owned())?;
        // Before the first container this plugin starts: nothing in memory owns an earlier one.
        if !self.swept {
            self.swept = crate::security_sweep::sweep(host, program);
        }
        self.room()?;
        let name = format!("{NAME_PREFIX}{}", &random_hex()[..16]);
        let run = Run {
            program: program.to_owned(),
            args: run_args(&name, tag, network, workdir, cache, &hide, &argv),
            cwd: WORKSPACE.to_owned(),
            timeout_ms: u32::try_from(timeout).unwrap_or(u32::MAX),
        };
        let host_handle = host.spawn(&run).map_err(|e| e.sentence(program, "Docker", WORKSPACE))?;
        Ok(json!({ "handle": self.add(host_handle, Some(name), timeout.div_ceil(1000)) }))
    }

    fn room(&self) -> Result<(), String> {
        let running = self.jobs.values().filter(|job| matches!(job.state, State::Running)).count();
        if running >= MAX_JOBS { Err(format!("at most {MAX_JOBS} scanner runs or builds at once")) } else { Ok(()) }
    }

    fn add(&mut self, host_handle: u64, name: Option<String>, limit_secs: u64) -> String {
        let handle = random_hex();
        self.jobs.insert(handle.clone(), Job { host_handle, name, started: now(), limit_secs, kill_asked: false, state: State::Running });
        handle
    }

    /// Notes what has ended since the last call, and forgets what is read or too old.
    fn sweep(&mut self, host: &mut dyn Host, program: &str) {
        self.removals.retain(|handle| host.poll(*handle).is_none());
        let at = now();
        let mut stale = Vec::new();
        for (handle, job) in &mut self.jobs {
            match &job.state {
                State::Running => {
                    if let Some(ended) = host.poll(job.host_handle) {
                        finish(host, program, job, ended, &mut self.removals);
                    } else if at > job.started + job.limit_secs + KEEP_SECS {
                        host.kill(job.host_handle);
                        stale.push(handle.clone());
                    }
                }
                State::Ended(_, when) if at > when + KEEP_SECS => stale.push(handle.clone()),
                State::Ended(..) => {}
            }
        }
        for handle in stale {
            if let Some(job) = self.jobs.remove(&handle) {
                remove_container(host, program, &job, &mut self.removals);
            }
        }
    }

    fn poll(&mut self, host: &mut dyn Host, program: &str, handle: &str, offset: usize) -> Value {
        let Some(job) = self.jobs.get_mut(handle) else { return unknown() };
        if matches!(job.state, State::Running) {
            match host.poll(job.host_handle) {
                Some(ended) => finish(host, program, job, ended, &mut self.removals),
                None => return json!({ "running": true }),
            }
        }
        let State::Ended(ended, _) = &job.state else { return json!({ "running": true }) };
        let (stdout, stderr, next) = slice(ended, offset);
        let more = next < ended.stdout.len() + ended.stderr.len();
        let answer = json!({
            "running": false,
            "exitCode": ended.exit_code,
            "timedOut": ended.timed_out,
            "killed": ended.killed || job.kill_asked,
            "stdout": stdout,
            "stderr": stderr,
            "more": more,
            "offset": next,
        });
        if !more {
            self.jobs.remove(handle);
        }
        answer
    }

    fn kill(&mut self, host: &mut dyn Host, program: &str, handle: &str) -> bool {
        let Some(job) = self.jobs.get_mut(handle) else { return false };
        if !matches!(job.state, State::Running) {
            return false;
        }
        job.kill_asked = true;
        host.kill(job.host_handle);
        remove_container(host, program, job, &mut self.removals);
        if let Some(ended) = host.poll(job.host_handle) {
            finish(host, program, job, ended, &mut self.removals);
        }
        true
    }
}

/// Stores how a job ended; a run that timed out or was killed may have left its container.
fn finish(host: &mut dyn Host, program: &str, job: &mut Job, mut ended: Ended, removals: &mut Vec<u64>) {
    if job.kill_asked {
        ended.killed = true;
    }
    if ended.timed_out || ended.killed {
        remove_container(host, program, job, removals);
    }
    job.state = State::Ended(ended, now());
}

/// `rm -f` of a run's named container, best effort, started in the background so that a call
/// never waits on it (polled until it ends by the next calls' sweep).
fn remove_container(host: &mut dyn Host, program: &str, job: &Job, removals: &mut Vec<u64>) {
    let Some(name) = &job.name else { return };
    if engine::check(program).is_err() {
        return;
    }
    let run = Run { program: program.to_owned(), args: ["rm", "-f", name].map(str::to_owned).to_vec(), cwd: WORKSPACE.to_owned(), timeout_ms: REMOVE_MS };
    match host.spawn(&run) {
        Ok(handle) => removals.push(handle),
        Err(error) => eprintln!("docker: the scanner container {name} could not be removed: {error}"),
    }
}

fn probe(host: &mut dyn Host, program: &str) -> Value {
    match engine::run(host, program, &["version", "--format", "{{.Server.Version}}"], None, QUICK_MS) {
        Ok(out) => {
            let version = out.trim();
            if version.is_empty() { json!({ "available": true }) } else { json!({ "available": true, "version": version }) }
        }
        Err(error) => json!({ "available": false, "why": error.message() }),
    }
}

/// Whether `file` (relative, `/`-separated) names a compose file inside the workspace `root`.
pub fn is_compose_file(root: &Path, file: &str) -> bool {
    let plain = !file.is_empty()
        && !file.starts_with('/')
        && !file.contains(['\\', ':', '\0'])
        && file.split('/').all(|part| !part.is_empty() && part != "." && part != "..");
    let name = file.rsplit('/').next().unwrap_or_default();
    plain && crate::files::kind(name) == Some(crate::files::Kind::Compose) && root.join(file).is_file()
}
