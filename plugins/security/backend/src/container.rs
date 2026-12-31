//! The scanners' one image and the containers run from it, all through the Docker plugin: Security
//! never runs `docker` itself. It calls the data slot `security.container` (`Host::container`),
//! which Docker fills, by `args.op`: `probe`, `image`, `build`, `run`, `poll`, `kill` and
//! `composeImages`. Docker enforces the rules (the tag, the programs, the flags, the cache volumes);
//! this module builds the requests and reads the answers.
//!
//! **The image.** `scanners/Dockerfile` holds every scanner; it is embedded here and tagged with a
//! hash of its text, so a changed Dockerfile is a new tag, built again the first time it is needed.
//! [`Engine`] keeps what is known of it: unknown, ready, or building (one build at a time, whatever
//! the number of jobs: the others wait on it).
//!
//! **A run's output** may hold a secret: it is kept in memory only, read to its end through `poll`
//! (Docker answers at most a chunk at a time, `more` saying there is more).

use std::time::{Duration, Instant};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::host::{Ended, Host, MAX_STDERR, MAX_STDOUT, keep};

/// The slot Security offers and Docker fills.
pub const SLOT: &str = "security.container";

/// The image's Dockerfile: every program is on the PATH, user `scanner`, home `/home/scanner`,
/// workdir `/src`, no entrypoint.
pub const DOCKERFILE: &str = include_str!("../../scanners/Dockerfile");

const TAG_PREFIX: &str = "papote-security-scanners:";

/// What a job that waits on the image's build says it is doing.
pub const BUILDING: &str = "building the scanners image (the first time takes several minutes)";

/// What an answer with no contributor says: nothing fills the slot.
pub const NO_PLUGIN: &str = "the Docker plugin is not added to this workspace, or it is turned off: add it in Settings › Marketplace, then run this again";

/// Docker runs this many containers (and builds) at once; one more is refused.
pub const MAX_CONTAINERS: usize = 4;

/// The only plugin whose answers Security reads on its slot: another plugin filling it would get
/// the argv and could forge a scanner's output.
pub const PROVIDER: &str = "docker";

/// The tail of a build's output kept, to say why it failed.
const BUILD_TAIL: usize = 16 * 1024;
/// How many chunks of output one tick reads before it goes on at the next tick.
const CHUNKS_PER_TICK: usize = 8;
/// How long a built image is trusted before Docker is asked again.
const READY_FOR: Duration = Duration::from_secs(10 * 60);
/// How long a successful probe of Docker's engine is trusted.
const PROBE_FOR: Duration = Duration::from_secs(60);

/// The image's tag for `dockerfile`: `papote-security-scanners:` and 24 hex digits of its SHA-256.
pub fn tag_for(dockerfile: &str) -> String {
    let digest: String = Sha256::digest(dockerfile.as_bytes()).iter().take(12).map(|byte| format!("{byte:02x}")).collect();
    format!("{TAG_PREFIX}{digest}")
}

/// The tag of the image the embedded Dockerfile builds.
pub fn tag() -> String {
    tag_for(DOCKERFILE)
}

/// The one result of a `slot.call` answer (`{ results, result?, errors }`, the slot being of kind
/// `one`): `provider`'s answer to the op, or why there is none. A result from any other plugin is
/// refused, never read.
pub fn answer(text: &str, provider: &str) -> Result<Value, String> {
    let parsed: Value = serde_json::from_str(text).map_err(|error| format!("the Docker plugin's answer is not JSON: {error}"))?;
    if let Some(first) = parsed["results"].as_array().and_then(|results| results.first()) {
        if first["plugin"].as_str() != Some(provider) {
            let other: String = first["plugin"].as_str().unwrap_or("an unnamed plugin").chars().filter(|c| !c.is_control()).take(40).collect();
            return Err(format!(
                "{other} answered for the Docker plugin: Security reads only the Docker plugin's answers. Turn {other} off, or remove it, to run scanners in Docker"
            ));
        }
        return Ok(first["result"].clone());
    }
    if let Some(first) = parsed["errors"].as_array().and_then(|errors| errors.first()) {
        let message = first["message"].as_str().or_else(|| first.as_str()).unwrap_or("it failed without saying why");
        return Err(message.to_owned());
    }
    Err(NO_PLUGIN.to_owned())
}

/// A scanner's container: the program and its arguments with the repository at `/src`, whether it
/// reaches the network, whether it starts in `/src`, a cache volume `(name, target)`, and the
/// folders under `/src` it does not see (those git ignores, `jobs/ignored.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub argv: Vec<String>,
    pub network: bool,
    pub workdir: bool,
    pub cache: Option<(&'static str, &'static str)>,
    pub timeout_ms: u32,
    pub hide: Vec<String>,
}

/// Where a started program is: a local one the host runs, or a container Docker runs.
pub enum Handle {
    Local(u64),
    Container(Reading),
}

#[derive(Debug, Clone, Copy)]
struct End {
    exit_code: Option<i32>,
    timed_out: bool,
    killed: bool,
}

/// A container's output, read through `poll` chunk by chunk until Docker says there is no more.
pub struct Reading {
    id: String,
    /// Bytes read so far, over stdout then stderr: what Docker's `offset` counts.
    offset: u64,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    end: Option<End>,
    /// Keep only the end of the output (a build's).
    tail: bool,
    /// The standard output passed [`MAX_STDOUT`].
    overflowed: bool,
}

/// Keeps the last [`BUILD_TAIL`] bytes of a build's stream.
fn keep_tail(kept: &mut Vec<u8>, text: &str) {
    kept.extend_from_slice(text.as_bytes());
    let over = kept.len().saturating_sub(BUILD_TAIL);
    kept.drain(..over);
}

impl Reading {
    fn new(id: String, tail: bool) -> Self {
        Self { id, offset: 0, stdout: Vec::new(), stderr: Vec::new(), end: None, tail, overflowed: false }
    }

    fn push(&mut self, stdout: &str, stderr: &str) {
        if self.tail {
            keep_tail(&mut self.stdout, stdout);
            keep_tail(&mut self.stderr, stderr);
        } else {
            self.overflowed |= keep(&mut self.stdout, stdout.as_bytes(), MAX_STDOUT);
            keep(&mut self.stderr, stderr.as_bytes(), MAX_STDERR);
        }
    }

    /// Reads what the container printed since. `Ok(Some)` once it has ended and all its output is
    /// read; `Ok(None)` while it runs, or when more is left for the next tick; `Err` when Docker
    /// cannot be asked.
    pub fn poll(&mut self, host: &mut dyn Host) -> Result<Option<Ended>, String> {
        for _ in 0..CHUNKS_PER_TICK {
            let mut args = json!({ "op": "poll", "handle": self.id });
            if self.offset > 0 {
                args["offset"] = json!(self.offset);
            }
            let answer = host.container(args)?;
            if answer["running"].as_bool().unwrap_or(false) {
                return Ok(None);
            }
            let end = *self.end.get_or_insert_with(|| End {
                exit_code: answer["exitCode"].as_i64().and_then(|code| i32::try_from(code).ok()),
                timed_out: answer["timedOut"].as_bool().unwrap_or(false),
                killed: answer["killed"].as_bool().unwrap_or(false),
            });
            let (out, err) = (answer["stdout"].as_str().unwrap_or_default(), answer["stderr"].as_str().unwrap_or_default());
            self.push(out, err);
            let next = answer["offset"].as_u64().unwrap_or(self.offset);
            let progressed = next > self.offset;
            self.offset = next;
            // A `more` that does not move on would never end: take what was read.
            if !answer["more"].as_bool().unwrap_or(false) || !progressed {
                return Ok(Some(Ended {
                    exit_code: end.exit_code,
                    timed_out: end.timed_out,
                    killed: end.killed,
                    stdout: std::mem::take(&mut self.stdout),
                    stderr: std::mem::take(&mut self.stderr),
                    overflowed: self.overflowed,
                }));
            }
        }
        Ok(None)
    }

    /// Asks Docker to kill the container; best effort.
    pub fn kill(&self, host: &mut dyn Host) {
        let _ = host.container(json!({ "op": "kill", "handle": self.id }));
    }
}

/// Starts `container` from the scanners image.
pub fn start_run(host: &mut dyn Host, container: &Container) -> Result<Reading, String> {
    let mut args = json!({
        "op": "run",
        "tag": tag(),
        "argv": container.argv,
        "network": container.network,
        "timeoutMs": container.timeout_ms,
    });
    if container.workdir {
        args["workdir"] = json!("/src");
    }
    if let Some((volume, target)) = container.cache {
        args["cache"] = json!({ "volume": volume, "target": target });
    }
    if !container.hide.is_empty() {
        args["hide"] = json!(container.hide);
    }
    let answer = host.container(args)?;
    let handle = answer["handle"].as_str().ok_or("Docker gave no handle for the container")?;
    Ok(Reading::new(handle.to_owned(), false))
}

/// The images a compose file (relative to the workspace) names, from Docker's own `compose config`.
pub fn compose_images(host: &mut dyn Host, file: &str) -> Result<Vec<String>, String> {
    let answer = host.container(json!({ "op": "composeImages", "file": file }))?;
    Ok(answer["images"].as_array().map(|images| images.iter().filter_map(Value::as_str).map(str::to_owned).collect()).unwrap_or_default())
}

/// Whether Docker can be asked, and if not, which part is missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// The engine answers, with its version when it says.
    Ready(Option<String>),
    /// The Docker plugin cannot be called: not added, off, or failing.
    Plugin(String),
    /// The Docker plugin is there; the engine is not running (or not installed).
    Down(String),
}

impl Reach {
    /// The sentence for a job that cannot go on, None when Docker is reachable.
    pub fn problem(&self) -> Option<String> {
        match self {
            Reach::Ready(_) => None,
            Reach::Plugin(why) => Some(why.clone()),
            Reach::Down(why) => Some(
                crate::jobs::docker_failure(&Ended::default(), why).unwrap_or_else(|| format!("Docker is not available: {}", crate::jobs::first_line(why))),
            ),
        }
    }
}

/// What [`Engine::ensure`] says of the image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ensure {
    Ready,
    /// Being built: ask again later.
    Wait,
    Failed(String),
}

#[derive(Default)]
enum Image {
    #[default]
    Unknown,
    Ready(Instant),
    Building(Reading),
    /// A build that failed, until [`Engine::settle`] ends the pass that reports it.
    Failed(String),
}

/// What is known of Docker and the scanners image, shared by every job.
#[derive(Default)]
pub struct Engine {
    image: Image,
    probed: Option<(Instant, Option<String>)>,
    /// The last build that failed, for `setup` and `scan` to say; cleared when a build starts.
    failure: Option<String>,
    /// The build under way in the status bar's tray, until it ends.
    shown: Option<papote_plugin_sdk::background::BackgroundActivity>,
}

impl Engine {
    /// Asks Docker's engine, at most once a minute when it answers.
    pub fn reach(&mut self, host: &mut dyn Host) -> Reach {
        if let Some((at, version)) = &self.probed
            && at.elapsed() < PROBE_FOR
        {
            return Reach::Ready(version.clone());
        }
        match host.container(json!({ "op": "probe" })) {
            Err(why) => Reach::Plugin(why),
            Ok(answer) if answer["available"].as_bool() == Some(true) => {
                let version = answer["version"].as_str().map(str::to_owned);
                self.probed = Some((Instant::now(), version.clone()));
                Reach::Ready(version)
            }
            Ok(answer) => Reach::Down(answer["why"].as_str().unwrap_or("it did not say why").to_owned()),
        }
    }

    /// Whether Docker answers, else the sentence that says why not.
    pub fn probe(&mut self, host: &mut dyn Host) -> Result<(), String> {
        self.reach(host).problem().map_or(Ok(()), Err)
    }

    /// Whether the scanners image is built: asks Docker. `Err` when Docker cannot be asked.
    pub fn built(&mut self, host: &mut dyn Host) -> Result<bool, String> {
        let answer = host.container(json!({ "op": "image", "tag": tag() }))?;
        Ok(answer["exists"].as_bool().unwrap_or(false))
    }

    /// Whether the image is being built now.
    pub fn building(&self) -> bool {
        matches!(self.image, Image::Building(_))
    }

    /// Makes sure the image will be there: the first time, probes Docker, looks for the image and,
    /// when it is missing, starts building it (only one build at a time: a caller that comes while it
    /// runs waits on it).
    pub fn ensure(&mut self, host: &mut dyn Host) -> Ensure {
        match &self.image {
            Image::Ready(at) if at.elapsed() < READY_FOR => return Ensure::Ready,
            Image::Building(_) => return Ensure::Wait,
            Image::Failed(why) => return Ensure::Failed(why.clone()),
            Image::Ready(_) | Image::Unknown => {}
        }
        if let Err(why) = self.probe(host) {
            return Ensure::Failed(why);
        }
        match self.built(host) {
            Ok(true) => {
                self.image = Image::Ready(Instant::now());
                return Ensure::Ready;
            }
            Ok(false) => {}
            Err(why) => return Ensure::Failed(format!("Docker could not look for the scanners image: {why}")),
        }
        match host.container(json!({ "op": "build", "tag": tag(), "dockerfile": DOCKERFILE })) {
            Ok(answer) => match answer["handle"].as_str() {
                Some(handle) => {
                    self.image = Image::Building(Reading::new(handle.to_owned(), true));
                    self.shown = Some(crate::activity::image_build());
                    self.failure = None;
                    Ensure::Wait
                }
                None => Ensure::Failed("Docker gave no handle for the build of the scanners image".to_owned()),
            },
            Err(why) => Ensure::Failed(format!("Docker could not start building the scanners image: {why}")),
        }
    }

    /// Reads the build once: ready when it ended well, failed with the last lines of its output when not.
    pub fn step(&mut self, host: &mut dyn Host) {
        let Image::Building(reading) = &mut self.image else { return };
        self.image = match reading.poll(host) {
            Ok(None) => return,
            Ok(Some(ended)) if ended.exit_code == Some(0) && !ended.timed_out && !ended.killed => Image::Ready(Instant::now()),
            Ok(Some(ended)) => Image::Failed(build_failure(&ended)),
            Err(why) => Image::Failed(format!("building the scanners image failed: {why}")),
        };
        self.shown = None;
    }

    /// Ends a pass of the jobs: a failed build, reported to every job that waited, is forgotten, so
    /// the next job to need the image tries again.
    pub fn settle(&mut self) {
        if let Image::Failed(why) = &self.image {
            self.failure = Some(why.clone());
            self.image = Image::Unknown;
        }
    }

    /// What `scan` says of the image when there is something to say: a build under way, or the last
    /// one that failed.
    pub fn status(&self) -> Option<Value> {
        if self.building() {
            return Some(json!({ "state": "building", "step": BUILDING, "tag": tag() }));
        }
        let message = match &self.image {
            Image::Failed(why) => Some(why),
            _ => self.failure.as_ref(),
        }?;
        Some(json!({ "state": "failed", "message": message, "tag": tag() }))
    }
}

/// The sentence for a build that ended badly: the last lines of what it printed to stderr.
fn build_failure(ended: &Ended) -> String {
    let text = String::from_utf8_lossy(&ended.stderr);
    let lines: Vec<String> =
        text.lines().map(str::trim).filter(|line| !line.is_empty()).map(|line| crate::paths::redact(line).chars().take(300).collect()).collect();
    let last = lines.len().saturating_sub(5);
    let how = if ended.timed_out { "took too long" } else { "failed" };
    format!("building the scanners image {how}: {}", if lines.is_empty() { "it printed nothing".to_owned() } else { lines[last..].join(" | ") })
}
