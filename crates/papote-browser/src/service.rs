//! The one engine of a server: started on first use, shared by every page (the person's and
//! each conversation's), stopped after an idle time.

use crate::BrowserError;
use crate::choose::Choice;
use crate::launch::{Engine, EngineInfo, launch};
use crate::lookup::find;
use crate::profile::{self, temp_profiles_dir};
use papote_core::background::{BackgroundBegin, BackgroundRegistry, PapotePart};
use papote_core::process_owners::{ProcessOwner, ProcessOwners};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Duration;
use tokio::time::Instant;

/// The idle time after which the engine is stopped: 10 minutes, server-wide. Not a setting
/// (wiki: Browser plugin › Settings).
pub const DEFAULT_IDLE: Duration = Duration::from_secs(10 * 60);
/// The idle time after which a conversation's page is closed: 10 minutes without a browser
/// call from that conversation, and without the person watching the page. Not a setting, as
/// [`DEFAULT_IDLE`] is not: a live headless tab is the largest cost an idle conversation keeps,
/// and the engine's own idle stop never comes while other conversations use the browser. The
/// person's page is not closed this way; it follows the engine's idle stop.
pub const PAGE_IDLE: Duration = Duration::from_secs(10 * 60);
/// The time a browser is given to open its debugging channel. A first start on a new profile
/// writes the profile, so it is generous.
pub const DEFAULT_START_TIMEOUT: Duration = Duration::from_secs(30);

/// Papote's one browser profile under the server's data folder: `<data>/browser/profile`
/// (decision 4). Shared by the person's pages and every agent's, so a sign-in made in the
/// Browser tab works for agents; never the person's everyday profile.
///
/// The engine runs on it unless another browser holds it at a start: that engine then runs on
/// a temporary profile ([`crate::temp_profiles_dir`]), and the next start tries this one
/// again.
pub fn profile_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("browser").join("profile")
}

/// Where screenshots are saved: `<data>/browser/screenshots`, one folder per page owner
/// (`person`, `c_…`). In the core's data folder, never a workspace: a screenshot keeps what
/// the page showed, signed-in data included (threat model).
pub fn screenshots_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("browser").join("screenshots")
}

/// The browser program the plugin's `browser` setting names, as the last request offered it.
///
/// The engine is one for the whole server but the setting is per workspace, so each plugin
/// request offers its workspace's value ([`ProgramChoice::offer`]) and the request that
/// *starts* the engine decides: that program is used until the idle stop. Clones share the
/// value.
#[derive(Debug, Clone, Default)]
pub struct ProgramChoice(Arc<Mutex<Option<PathBuf>>>);

impl ProgramChoice {
    /// Records the program the workspace of the current request names (`None`: no setting).
    pub fn offer(&self, program: Option<PathBuf>) {
        *lock(&self.0) = program;
    }

    fn current(&self) -> Option<PathBuf> {
        lock(&self.0).clone()
    }
}

impl PartialEq for ProgramChoice {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for ProgramChoice {}

/// How the service finds, starts and stops the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    /// The shared profile folder, normally [`profile_dir`]: what every start tries first.
    pub profile: PathBuf,
    /// Where a temporary profile is made for an engine started while another browser holds
    /// `profile`, normally [`crate::temp_profiles_dir`]. Only temporary profiles live there:
    /// those no engine uses are removed at each start.
    pub temp_profiles: PathBuf,
    /// A program that overrides the lookup, fixed for the service's life.
    pub browser: Option<PathBuf>,
    /// The Browser plugin's `browser` setting, offered by the requests; it wins over
    /// [`EngineConfig::browser`] when set at a start.
    pub choice: ProgramChoice,
    /// Stop the engine after this long without use.
    pub idle: Duration,
    /// Close a conversation's page after this long without its use, normally [`PAGE_IDLE`]
    /// (shorter in tests).
    pub page_idle: Duration,
    /// How long a start may take.
    pub start_timeout: Duration,
    /// Where screenshots are saved, normally [`screenshots_dir`].
    pub screenshots: PathBuf,
}

impl EngineConfig {
    /// The defaults for the data folder `data_dir`: its profile and screenshots folder, no
    /// setting, 10 idle minutes for the engine and for a conversation's page.
    pub fn new(data_dir: &Path) -> Self {
        Self {
            profile: profile_dir(data_dir),
            temp_profiles: temp_profiles_dir(data_dir),
            browser: None,
            choice: ProgramChoice::default(),
            idle: DEFAULT_IDLE,
            page_idle: PAGE_IDLE,
            start_timeout: DEFAULT_START_TIMEOUT,
            screenshots: screenshots_dir(data_dir),
        }
    }
}

/// The engine of one server. Cheap to clone; every clone is the same engine. Dropping the last
/// clone kills the browser (`papote-process` kills on drop), and on Windows the server's death
/// does too (its Job object).
///
/// Piece 2 builds on it: [`BrowserService::start`] gives the CDP channel ([`crate::CdpPipe`])
/// its client is built on, and each request calls [`BrowserService::touch`] so a page in use
/// keeps the engine up.
#[derive(Debug, Clone)]
pub struct BrowserService {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    config: EngineConfig,
    /// Where the browser's process is registered while it runs.
    owners: Arc<ProcessOwners>,
    state: tokio::sync::Mutex<State>,
    last_used: Mutex<Instant>,
    /// How many holds ([`BrowserService::hold`]) keep the engine from its idle stop.
    holds: AtomicUsize,
    /// Where a start shows while it lasts ([`BrowserService::with_background`]); unset: nowhere.
    background: OnceLock<Arc<BackgroundRegistry>>,
}

#[derive(Debug, Default)]
struct State {
    engine: Option<Engine>,
    /// Counts starts, so the idle watcher of a stopped engine never stops its successor.
    generation: u64,
}

impl BrowserService {
    /// A service with no engine running yet, its browser registered nowhere anyone reads.
    pub fn new(config: EngineConfig) -> Self {
        Self::with_owners(config, ProcessOwners::detached())
    }

    /// A service with no engine running yet, whose browser is registered in `owners` (the
    /// server's) as [`ProcessOwner::Browser`] while it runs.
    pub fn with_owners(config: EngineConfig, owners: Arc<ProcessOwners>) -> Self {
        Self {
            inner: Arc::new(Inner {
                config,
                owners,
                state: tokio::sync::Mutex::new(State::default()),
                last_used: Mutex::new(Instant::now()),
                holds: AtomicUsize::new(0),
                background: OnceLock::new(),
            }),
        }
    }

    /// Shows each start of the engine in `background` (the status bar's tray) while it lasts:
    /// a cold start takes seconds, and the person waiting on a page sees nothing else of it.
    /// Set once; a second call changes nothing.
    pub fn with_background(self, background: Arc<BackgroundRegistry>) -> Self {
        let _ = self.inner.background.set(background);
        self
    }

    /// The service's configuration.
    pub fn config(&self) -> &EngineConfig {
        &self.inner.config
    }

    /// The running engine, started first when none runs (or the last one ended on its own).
    /// Counts as a use. Concurrent callers wait for one start.
    ///
    /// A start is on the shared profile ([`EngineConfig::profile`]), or on a temporary one
    /// when another browser holds it ([`EngineInfo::temporary_profile`]): that engine's
    /// profile is removed when it stops, and the start after it tries the shared one again.
    pub async fn start(&self) -> Result<EngineInfo, BrowserError> {
        self.touch();
        let mut state = self.inner.state.lock().await;
        if let Some(engine) = state.engine.as_mut() {
            if !engine.has_exited() {
                return Ok(engine.info().clone());
            }
            // Ended on its own: dropping it kills whatever of its tree is left.
            state.engine = None;
        }
        let config = &self.inner.config;
        let shown = BackgroundBegin::papote(PapotePart::Server, "Starting the browser");
        let _shown = self.inner.background.get().map(|b| b.scope(shown));
        let choice = find(config.choice.current().or_else(|| config.browser.clone())).await?;
        let mut engine = launch_on_a_profile(config, choice).await?;
        let owners = &self.inner.owners;
        engine.owned_by(owners.register(engine.pid(), ProcessOwner::Browser));
        let info = engine.info().clone();
        state.generation += 1;
        let generation = state.generation;
        state.engine = Some(engine);
        drop(state);
        // The start's own time is not idle time.
        self.touch();
        tokio::spawn(watch_idle(Arc::downgrade(&self.inner), generation));
        Ok(info)
    }

    /// Marks the engine as in use now, pushing its idle stop back.
    pub fn touch(&self) {
        *lock(&self.inner.last_used) = Instant::now();
    }

    /// Keeps the engine from its idle stop until the hold is dropped: a page someone watches
    /// is in use even when nothing calls it (a static page sends no frames). Starts nothing.
    pub(crate) fn hold(&self) -> InUse {
        self.inner.holds.fetch_add(1, Ordering::SeqCst);
        InUse(Arc::downgrade(&self.inner))
    }

    /// The running engine, if any; does not start one nor count as a use.
    pub async fn running(&self) -> Option<EngineInfo> {
        let mut state = self.inner.state.lock().await;
        let engine = state.engine.as_mut()?;
        if engine.has_exited() {
            state.engine = None;
            return None;
        }
        Some(engine.info().clone())
    }

    /// Stops the engine; `false` when none ran.
    pub async fn stop(&self) -> Result<bool, BrowserError> {
        let engine = self.inner.state.lock().await.engine.take();
        match engine {
            Some(engine) => engine.stop().await.map(|()| true),
            None => Ok(false),
        }
    }
}

/// A hold on the engine's idle stop ([`BrowserService::hold`]), released when dropped.
#[derive(Debug)]
pub(crate) struct InUse(Weak<Inner>);

impl Drop for InUse {
    fn drop(&mut self) {
        if let Some(inner) = self.0.upgrade() {
            inner.holds.fetch_sub(1, Ordering::SeqCst);
            // The idle time counts from the end of the watch.
            *lock(&inner.last_used) = Instant::now();
        }
    }
}

/// Locks a plain mutex, taking the value of a poisoned one: an `Instant` cannot be left half
/// written.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

/// Starts `choice` on the shared profile, or on a temporary one when another browser holds the
/// shared one ([`crate::profile`]). The temporary profiles no engine uses any more (a server
/// killed with its engine running) are removed first.
async fn launch_on_a_profile(
    config: &EngineConfig,
    choice: Choice,
) -> Result<Engine, BrowserError> {
    profile::sweep(&config.temp_profiles).await;
    let shared = config.profile.clone();
    // Not known (the task failed): the launch's own result says.
    let held = tokio::task::spawn_blocking(move || profile::held(&shared))
        .await
        .unwrap_or(false);
    let timeout = config.start_timeout;
    let start = |folder: PathBuf| {
        let choice = choice.clone();
        async move { launch(choice, &folder, timeout).await }
    };
    let (mut engine, temp) =
        profile::launch_on(&config.profile, &config.temp_profiles, held, start).await?;
    if let Some(temp) = temp {
        engine.on_temporary(temp);
    }
    Ok(engine)
}

/// Stops the engine of `generation` once it has gone `idle` without use. Ends when that engine
/// is gone (stopped, replaced) or the service is dropped.
async fn watch_idle(inner: Weak<Inner>, generation: u64) {
    loop {
        let deadline = {
            let Some(inner) = inner.upgrade() else { return };
            *lock(&inner.last_used) + inner.config.idle
        };
        tokio::time::sleep_until(deadline).await;
        let Some(inner) = inner.upgrade() else { return };
        let mut state = inner.state.lock().await;
        if state.generation != generation || state.engine.is_none() {
            return;
        }
        if inner.holds.load(Ordering::SeqCst) > 0 {
            *lock(&inner.last_used) = Instant::now();
            continue;
        }
        if Instant::now() < *lock(&inner.last_used) + inner.config.idle {
            continue;
        }
        let engine = state.engine.take();
        drop(state);
        if let Some(engine) = engine {
            // Nobody waits on an idle stop; a failure leaves the tree to the drop's kill.
            let _ = engine.stop().await;
        }
        return;
    }
}

#[cfg(test)]
mod choice_tests {
    use super::*;

    #[tokio::test]
    async fn the_offered_program_is_what_a_start_looks_for() {
        let data = tempfile::tempdir().expect("a folder");
        let config = EngineConfig::new(data.path());
        let service = BrowserService::new(config.clone());
        config
            .choice
            .offer(Some(PathBuf::from("/nowhere/papote-no-such-browser")));
        let failed = service.start().await.map(|_| ()).map_err(|e| e.to_string());
        assert!(
            matches!(&failed, Err(why) if why.contains("papote-no-such-browser")),
            "{failed:?}"
        );
        assert!(service.running().await.is_none());
    }
}
