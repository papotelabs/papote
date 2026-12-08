//! Starting the engine headless on Papote's profile, its debugging channel on a pipe.
//!
//! `--remote-debugging-pipe`: Chromium reads CDP commands from its descriptor 3 and writes on
//! 4, which `papote-process` hands it (on Windows through the C runtime's inherited descriptor
//! table). No port is opened, so nothing listens: the channel is reachable by the core alone
//! (the Browser plugin page's threat model). The start is confirmed by one round trip,
//! `Browser.getVersion`, before the channel is handed on.

use crate::BrowserError;
use crate::cdp::{self, CdpPipe, Pumps};
use crate::choose::Choice;
use papote_core::process_owners::Registration;
use papote_process::{ChildStderr, Flow, Io, Spec, Supervised, spawn};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::task::JoinHandle;

/// How many of the browser's last lines of error output an error message quotes.
const TAIL_LINES: usize = 6;
/// The longest line kept for an error message, in characters.
const LINE_CHARS: usize = 300;
/// The time the browser is given to end on its own on Unix before its group is killed.
const STOP_GRACE: Duration = Duration::from_secs(2);
/// The descriptor Chromium reads commands from.
const BROWSER_READS: u32 = 3;
/// The descriptor Chromium writes answers and events on.
const BROWSER_WRITES: u32 = 4;
/// The id of the start's own command. Its answer is read here, so the channel handed on
/// carries nothing yet; piece 2's ids may start anywhere.
const PROBE_ID: i64 = 0;

/// A running engine: what was started and its debugging channel. What piece 2's CDP client is
/// built on.
#[derive(Debug, Clone)]
pub struct EngineInfo {
    /// The browser started and why it was chosen.
    pub browser: Choice,
    /// The browser's own name and version, as `Browser.getVersion` gives it
    /// (`HeadlessChrome/131.0.6778.86`); empty when it gave none.
    pub product: String,
    /// The OS process id of the browser's main process, for diagnostics and for checking its
    /// tree (the tests look for listening sockets under it).
    pub pid: Option<u32>,
    /// The CDP channel. Only for the core's own client: it controls the signed-in profile, so
    /// it is never logged nor given to a plugin.
    pub cdp: CdpPipe,
}

/// The browser process and the tasks serving its pipes and draining its error output. Dropping
/// it kills the browser's whole tree (`papote-process`).
#[derive(Debug)]
pub struct Engine {
    child: Supervised,
    info: EngineInfo,
    pumps: Pumps,
    drain: JoinHandle<()>,
    /// Its row in the server's process owners, removed when the engine is dropped or stopped.
    owner: Registration,
}

impl Engine {
    /// Keeps `registration`, the browser's row in the process owners, as long as the engine.
    pub(crate) fn owned_by(&mut self, registration: Registration) {
        self.owner = registration;
    }

    /// What runs and its channel.
    pub fn info(&self) -> &EngineInfo {
        &self.info
    }

    /// The OS process id of the browser's main process, while it runs.
    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    /// Whether the browser has ended on its own (a crash, a kill from outside).
    pub fn has_exited(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }

    /// Stops the browser and every process under it, and waits for the main one to be gone.
    /// The channel ends with it.
    pub async fn stop(mut self) -> Result<(), BrowserError> {
        let stopped = self.child.stop(STOP_GRACE).await;
        self.pumps.abort();
        self.drain.abort();
        Ok(stopped?)
    }
}

/// The browser's command line: headless, the debugging channel on the pipe, Papote's profile,
/// and no first-run or default-browser prompts. No `--remote-debugging-port`: nothing listens.
pub(crate) fn args(profile: &Path) -> Vec<OsString> {
    let mut profile_arg = OsString::from("--user-data-dir=");
    profile_arg.push(profile.as_os_str());
    vec![
        "--headless=new".into(),
        "--remote-debugging-pipe".into(),
        profile_arg,
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        "about:blank".into(),
    ]
}

/// The start's probe, `Browser.getVersion`.
pub(crate) fn probe() -> String {
    serde_json::json!({ "id": PROBE_ID, "method": "Browser.getVersion" }).to_string()
}

/// What an answer to the probe says: `Some(product)` for the probe's answer (the product empty
/// when missing), `None` for any other message.
pub(crate) fn probe_answer(message: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(message).ok()?;
    if value.get("id")?.as_i64()? != PROBE_ID {
        return None;
    }
    let product = value
        .pointer("/result/product")
        .and_then(|p| p.as_str())
        .unwrap_or_default();
    Some(product.to_owned())
}

/// The last lines of the browser's error output, prefixed for an error message.
fn quote(tail: &Mutex<VecDeque<String>>) -> String {
    let tail = tail.lock().unwrap_or_else(|p| p.into_inner());
    if tail.is_empty() {
        String::new()
    } else {
        format!(": {}", Vec::from(tail.clone()).join(" | "))
    }
}

/// Reads the browser's error output to its end, so the browser never blocks on a full pipe,
/// keeping the last lines in `tail`.
fn drain(stderr: ChildStderr, tail: Arc<Mutex<VecDeque<String>>>) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut reader = BufReader::new(stderr);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            let line = String::from_utf8_lossy(&buf).trim_end().to_owned();
            let mut tail = tail.lock().unwrap_or_else(|p| p.into_inner());
            if tail.len() == TAIL_LINES {
                tail.pop_front();
            }
            tail.push_back(line.chars().take(LINE_CHARS).collect());
        }
    })
}

/// Sends the probe and waits for its answer: `Some(product)`, or `None` when the channel
/// ended first.
async fn handshake(cdp: &CdpPipe) -> Option<String> {
    cdp.send(probe()).await.ok()?;
    while let Some(message) = cdp.recv().await {
        if let Some(product) = probe_answer(&message) {
            return Some(product);
        }
    }
    None
}

/// Starts `choice` headless on the profile folder `profile` (created when missing) and waits at
/// most `timeout` for its debugging channel to answer. The browser is stopped on every error
/// after it started.
pub async fn launch(
    choice: Choice,
    profile: &Path,
    timeout: Duration,
) -> Result<Engine, BrowserError> {
    tokio::fs::create_dir_all(profile)
        .await
        .map_err(|source| BrowserError::Profile {
            path: profile.to_owned(),
            source,
        })?;
    let spec = Spec::new(&choice.program)
        .args(args(profile))
        .stderr(Io::Piped)
        .pipe(BROWSER_READS, Flow::ToChild)
        .pipe(BROWSER_WRITES, Flow::FromChild);
    let mut child = spawn(&spec)?;
    let tail = Arc::new(Mutex::new(VecDeque::new()));
    let drain = match child.take_stderr() {
        Some(stderr) => drain(stderr, Arc::clone(&tail)),
        None => tokio::spawn(async {}),
    };
    let (Some(to_browser), Some(from_browser)) = (
        child.take_pipe(BROWSER_READS),
        child.take_pipe(BROWSER_WRITES),
    ) else {
        // Not reached: the spec asked for both.
        let _ = child.kill().await;
        drain.abort();
        return Err(BrowserError::ChannelClosed);
    };
    let (cdp, pumps) = cdp::open(to_browser, from_browser);
    let product = match tokio::time::timeout(timeout, handshake(&cdp)).await {
        Ok(Some(product)) => product,
        Ok(None) => {
            // The channel ended: the browser exited, or closed the pipe without using it.
            let status = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
            let status = match status {
                Ok(Ok(s)) => s.to_string(),
                _ => "its debugging channel closed".to_owned(),
            };
            let error = BrowserError::ExitedEarly {
                browser: choice.name.clone(),
                status,
                output: quote(&tail),
            };
            return fail(child, pumps, drain, error).await;
        }
        Err(_) => {
            let error = BrowserError::StartTimeout {
                browser: choice.name.clone(),
                seconds: timeout.as_secs(),
                output: quote(&tail),
            };
            return fail(child, pumps, drain, error).await;
        }
    };
    let pid = child.id();
    Ok(Engine {
        child,
        info: EngineInfo {
            browser: choice,
            product,
            pid,
            cdp,
        },
        pumps,
        drain,
        owner: Registration::empty(),
    })
}

/// Stops a browser whose start failed, and answers `error`.
async fn fail(
    mut child: Supervised,
    pumps: Pumps,
    drain: JoinHandle<()>,
    error: BrowserError,
) -> Result<Engine, BrowserError> {
    let _ = child.kill().await;
    pumps.abort();
    drain.abort();
    Err(error)
}
