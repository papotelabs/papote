//! Starting the engine headless on a profile folder, its debugging channel on a pipe. Which
//! folder (Papote's shared profile, or a temporary one while another browser holds it) is
//! [`crate::profile`]'s and the service's to say.
//!
//! `--remote-debugging-pipe`: Chromium reads CDP commands from its descriptor 3 and writes on
//! 4, which `papote-process` hands it (on Windows through the C runtime's inherited descriptor
//! table). No port is opened, so nothing listens: the channel is reachable by the core alone
//! (the Browser plugin page's threat model). The start is confirmed by one round trip,
//! `Browser.getVersion`, before the channel is handed on.

use crate::BrowserError;
use crate::cdp::{self, CdpPipe, Pumps};
use crate::choose::Choice;
use crate::profile::TempProfile;
use papote_core::process_owners::Registration;
use papote_process::{ChildStderr, Flow, Io, Spec, Supervised, spawn};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::net::SocketAddr;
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
    /// The browser's own user agent, as `Browser.getVersion` gives it (it names
    /// `HeadlessChrome`); empty when it gave none. What [`crate::disguise`] rewrites.
    pub user_agent: String,
    /// The OS process id of the browser's main process, for diagnostics and for checking its
    /// tree (the tests look for listening sockets under it).
    pub pid: Option<u32>,
    /// Whether it runs on a temporary profile because another browser held Papote's shared
    /// one when it started: no site is signed in, and the folder is removed when this engine
    /// stops. `false` on the shared profile.
    pub temporary_profile: bool,
    /// The CDP channel. Only for the core's own client: it controls the signed-in profile, so
    /// it is never logged nor given to a plugin.
    pub cdp: CdpPipe,
}

/// The browser process and the tasks serving its pipes and draining its error output. Dropping
/// it kills the browser's whole tree (`papote-process`), and removes its temporary profile in
/// the background when it runs on one.
#[derive(Debug)]
pub struct Engine {
    child: Supervised,
    info: EngineInfo,
    pumps: Pumps,
    drain: JoinHandle<()>,
    /// Its row in the server's process owners, removed when the engine is dropped or stopped.
    owner: Registration,
    /// The temporary profile it runs on, removed with it. The last field: dropped after
    /// `child`, whose drop kills the browser that uses the folder.
    temp: Option<TempProfile>,
}

impl Engine {
    /// Keeps `registration`, the browser's row in the process owners, as long as the engine.
    pub(crate) fn owned_by(&mut self, registration: Registration) {
        self.owner = registration;
    }

    /// Records that the engine was started on the temporary profile `temp`, and keeps it to
    /// remove it when the engine ends.
    pub(crate) fn on_temporary(&mut self, temp: TempProfile) {
        self.info.temporary_profile = true;
        self.temp = Some(temp);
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
    /// The channel ends with it. A temporary profile is removed before this answers (what is
    /// still in use after a few seconds is left to the next start's sweep).
    pub async fn stop(mut self) -> Result<(), BrowserError> {
        let stopped = self.child.stop(STOP_GRACE).await;
        self.pumps.end().await;
        self.drain.abort();
        if let Some(temp) = self.temp.take() {
            temp.remove().await;
        }
        Ok(stopped?)
    }
}

/// The browser's command line: headless, the debugging channel on the pipe, the profile folder
/// `profile` (Papote's shared one, or a temporary one), and no first-run or default-browser
/// prompts. No `--remote-debugging-port`: nothing listens.
///
/// WebRTC may use no UDP that does not go through a proxy (`--webrtc-ip-handling-policy=
/// disable_non_proxied_udp`): its traffic is no request the guard sees. It holds for the whole
/// engine, so the person's own pages lose direct WebRTC too where it applies (a call there goes
/// through a relay, or fails). Measured 2026-12-29 with these arguments, two peers in one page
/// and no ICE server: without it, 4 host candidates (mDNS names) and the peers connect, in
/// Chrome 159 and Edge 159. With it, Chrome 159 gathers none and does not connect in any page;
/// Edge 159 gathers none in a page that starts at `about:blank` and is then navigated (every
/// page Papote makes), but 4 and connects in `Target.createTarget` with the address and in a
/// window a page opens, whatever its first document (the site's, or `about:blank` running a
/// link's `javascript:` address). So agents' pages rely on it only where nothing else reaches:
/// [`crate::webrtc`] takes `RTCPeerConnection` out of their documents before their scripts
/// run, in every engine, but for two places. A sandboxed `srcdoc` frame, in a process of its
/// own, keeps the constructor; there this switch closes it (no candidate and no peer
/// connected, Chrome 159 and Edge 159, 2026-12-29, `tests/webrtc.rs`). A window the page opens
/// with an address runs without the script until it is closed, and one a link or a form with
/// a named target opens at a `javascript:` address is handed back to the page through
/// `opener`, the API included; there this switch holds on Chrome 159 only,
/// and WebRTC is open on Edge 159 (the known gap of [`crate::webrtc`]).
/// (The `--force-webrtc-ip-handling-policy` spelling used before closed neither browser.)
/// With `proxy` (the loopback address of a refusing proxy such as
/// `papote-proxy`), every connection, WebSockets included, goes through it, and Chromium's
/// built-in bypass of loopback names is removed (`<-loopback>`).
pub(crate) fn args(profile: &Path, proxy: Option<SocketAddr>) -> Vec<OsString> {
    let mut profile_arg = OsString::from("--user-data-dir=");
    profile_arg.push(profile.as_os_str());
    let mut args: Vec<OsString> = vec![
        "--headless=new".into(),
        "--remote-debugging-pipe".into(),
        profile_arg,
        "--no-first-run".into(),
        "--no-default-browser-check".into(),
        // `navigator.webdriver` stays false, as in a browser nobody automates.
        "--disable-blink-features=AutomationControlled".into(),
        "--webrtc-ip-handling-policy=disable_non_proxied_udp".into(),
    ];
    if let Some(address) = proxy {
        args.push(format!("--proxy-server=http://{address}").into());
        args.push("--proxy-bypass-list=<-loopback>".into());
    }
    args.push("about:blank".into());
    args
}

/// The start's probe, `Browser.getVersion`.
pub(crate) fn probe() -> String {
    serde_json::json!({ "id": PROBE_ID, "method": "Browser.getVersion" }).to_string()
}

/// What the probe's answer says of the browser: its product and its own user agent, each empty
/// when missing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Version {
    pub(crate) product: String,
    pub(crate) user_agent: String,
}

/// What an answer to the probe says: `Some(version)` for the probe's answer, `None` for any
/// other message.
pub(crate) fn probe_answer(message: &str) -> Option<Version> {
    let value: serde_json::Value = serde_json::from_str(message).ok()?;
    if value.get("id")?.as_i64()? != PROBE_ID {
        return None;
    }
    let text = |key: &str| {
        value
            .pointer(&format!("/result/{key}"))
            .and_then(|p| p.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    Some(Version {
        product: text("product"),
        user_agent: text("userAgent"),
    })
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

/// Sends the probe and waits for its answer: `Some(version)`, or `None` when the channel
/// ended first.
async fn handshake(cdp: &CdpPipe) -> Option<Version> {
    cdp.send(probe()).await.ok()?;
    while let Some(message) = cdp.recv().await {
        if let Some(version) = probe_answer(&message) {
            return Some(version);
        }
    }
    None
}

/// Starts `choice` headless on the profile folder `profile` (created when missing) and waits at
/// most `timeout` for its debugging channel to answer. The browser is stopped on every error
/// after it started.
///
/// One folder, one try: when another browser holds `profile`, the browser started here exits
/// at once (its command line handed to that one, when it takes it), and this answers
/// [`BrowserError::ExitedEarly`] with its exit code. Starting on a temporary profile instead
/// is [`crate::BrowserService::start`]'s.
pub async fn launch(
    choice: Choice,
    profile: &Path,
    timeout: Duration,
) -> Result<Engine, BrowserError> {
    launch_with(choice, profile, timeout, &[]).await
}

/// As [`launch`], with `switches` ([`crate::EngineConfig::switches`]) added to the command line
/// before the first page.
pub(crate) async fn launch_with(
    choice: Choice,
    profile: &Path,
    timeout: Duration,
    switches: &[OsString],
) -> Result<Engine, BrowserError> {
    tokio::fs::create_dir_all(profile)
        .await
        .map_err(|source| BrowserError::Profile {
            path: profile.to_owned(),
            source,
        })?;
    // No proxy yet: the server does not hand the engine one (see `args`).
    let mut line = args(profile, None);
    let first_page = line.len().saturating_sub(1);
    line.splice(first_page..first_page, switches.iter().cloned());
    let spec = Spec::new(&choice.program)
        .args(line)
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
    let version = match tokio::time::timeout(timeout, handshake(&cdp)).await {
        Ok(Some(version)) => version,
        Ok(None) => {
            // The channel ended: the browser exited, or closed the pipe without using it.
            let status = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
            let (status, code) = match status {
                Ok(Ok(s)) => (s.to_string(), s.code()),
                _ => ("its debugging channel closed".to_owned(), None),
            };
            let error = BrowserError::ExitedEarly {
                browser: choice.name.clone(),
                status,
                code,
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
            product: version.product,
            user_agent: version.user_agent,
            pid,
            temporary_profile: false,
            cdp,
        },
        pumps,
        drain,
        owner: Registration::empty(),
        temp: None,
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
    pumps.end().await;
    drain.abort();
    Err(error)
}
