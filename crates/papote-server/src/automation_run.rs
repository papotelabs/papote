//! The unattended run as the automations' scheduler asks for it (wiki: Automated notes › A
//! run): [`EngineRuns`] is the scheduler's [`RunLauncher`] and the automations'
//! [`RunStopper`], over the engine.
//!
//! - **A launch** opens a hidden conversation and its turn in the engine, tells the scheduler
//!   it is open (which records the run and tells the plugin), then drives the turn to its end
//!   and returns how it ended. It writes nothing to the automations' store and sends the
//!   plugin nothing: the scheduler does.
//! - **A stop** stops the run's turn, as the person stops one, and waits for the launch to
//!   return (`Stopped`). It does not wait for the scheduler to record that end: the scheduler
//!   first sends the plugin `automation.finished`, and the plugin asking for the stop
//!   (`automation.stop`, a sync that drops a key) cannot answer a request while it waits for
//!   its own.
//! - **Forgetting runs** purges their hidden conversations, not through the trash.

use crate::automation_scheduler::Upkeep;
use async_trait::async_trait;
use papote_core::automation::schedule::LocalZone;
use papote_core::automation::unattended::run_title;
use papote_core::automation::{
    Automation, AutomationRef, AutomationRun, AutomationStore, OpenedRun, RunLauncher, RunOpened,
    RunOutcome, RunStopper,
};
use papote_core::background::{BackgroundBegin, PapotePart};
use papote_core::engine::{Engine, EngineError};
use papote_core::ids::ConversationId;
use papote_core::time::{Clock, Timestamp};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;
use tokio::sync::watch;

/// How often a stop is tried again while a short action holds the run's conversation.
const STOP_TRIES: usize = 50;
/// The wait between two tries.
const STOP_RETRY: Duration = Duration::from_millis(20);

/// One run going on: its conversation, and a channel that closes when its launch returns.
struct Going {
    conversation: ConversationId,
    ended: watch::Receiver<()>,
}

/// The engine as what runs and stops automations. Held weakly: the engine's plugin host
/// holds the automations, which hold this.
pub(crate) struct EngineRuns {
    engine: Weak<Engine>,
    /// Where an unrecorded run's conversation that could not be removed is marked.
    store: Arc<dyn AutomationStore>,
    clock: Arc<dyn Clock>,
    /// This computer's local time, for the runs' titles.
    zone: Arc<dyn LocalZone>,
    /// The runs going on, by automation: an automation has one at most.
    going: Mutex<HashMap<AutomationRef, Going>>,
}

/// Takes a run out of the going ones when its launch returns, however it does; its `ended`
/// channel closes with it, which wakes a stop that waits.
struct Leave<'a> {
    runs: &'a EngineRuns,
    at: &'a AutomationRef,
    _ended: watch::Sender<()>,
}

impl Drop for Leave<'_> {
    fn drop(&mut self) {
        self.runs.going().remove(self.at);
    }
}

/// Hands the engine a run whose launch was dropped before it returned (its task panicked),
/// so the run holds its workspace back no more and its turn is closed later
/// ([`Engine::abandon_unattended`]). Disarmed once the launch is over.
struct Abandon<'a> {
    engine: &'a Engine,
    run: &'a OpenedRun,
    armed: bool,
}

impl Drop for Abandon<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.engine.abandon_unattended(self.run);
        }
    }
}

fn failed(error: impl Into<String>) -> RunOutcome {
    RunOutcome::Failed {
        error: error.into(),
    }
}

impl EngineRuns {
    /// The runs of `engine`, titled on the clock `zone` gives, their leftovers marked in
    /// `store`.
    pub(crate) fn new(
        engine: &Arc<Engine>,
        store: Arc<dyn AutomationStore>,
        clock: Arc<dyn Clock>,
        zone: Arc<dyn LocalZone>,
    ) -> Arc<Self> {
        Arc::new(Self {
            engine: Arc::downgrade(engine),
            store,
            clock,
            zone,
            going: Mutex::default(),
        })
    }

    fn going(&self) -> MutexGuard<'_, HashMap<AutomationRef, Going>> {
        self.going.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Marks for the cleanup the hidden conversation of `run`, which no run row holds and
    /// which could not be removed at once: the cleanup tries it again until it is gone.
    async fn mark_left(&self, at: &AutomationRef, run: &OpenedRun, now: Timestamp) {
        let record = AutomationRun {
            automation: at.clone(),
            run: run.run.clone(),
            conversation: run.conversation.clone(),
            started_at: now,
            end: None,
        };
        if let Err(e) = self.store.mark_automation_cleanup(&record).await {
            let id = &run.conversation;
            eprintln!("papote-server: automations: {id} not marked for cleanup: {e}");
        }
    }
}

#[async_trait]
impl RunLauncher for EngineRuns {
    async fn launch(
        &self,
        at: &AutomationRef,
        automation: &Automation,
        opened: &dyn RunOpened,
    ) -> RunOutcome {
        let Some(engine) = self.engine.upgrade() else {
            return failed("Papote is stopping");
        };
        let now = self.clock.now();
        let title = run_title(&automation.title, now, self.zone.offset_seconds(now));
        let run = match engine.open_unattended(at, automation, &title).await {
            Ok(run) => run,
            Err(e) => {
                // A conversation the engine could not take back is marked, as below.
                if let Some(left) = &e.left {
                    self.mark_left(at, left, now).await;
                }
                return failed(e.to_string());
            }
        };
        // Known before it is told as open: a stop that comes at once finds it.
        let (ended, closes) = watch::channel(());
        let going = Going {
            conversation: run.conversation.clone(),
            ended: closes,
        };
        self.going().insert(at.clone(), going);
        let _leave = Leave {
            runs: self,
            at,
            _ended: ended,
        };
        let mut abandon = Abandon {
            engine: &engine,
            run: &run,
            armed: true,
        };
        if !opened.opened(run.clone()).await {
            // Not recorded: nothing of it is kept, and no model is called. A conversation
            // that could not be removed now is marked, for the cleanup to try again.
            if let Err(e) = engine.purge_unattended(&run.conversation).await {
                let id = &run.conversation;
                eprintln!("papote-server: automations: the unopened run {id} was not removed: {e}");
                self.mark_left(at, &run, now).await;
            }
            return failed("the run could not be recorded as started");
        }
        // Its conversation is hidden from the lists: the tray is where the person sees it run.
        let shown = BackgroundBegin::papote(PapotePart::Core, "Running an automation")
            .in_workspace(Some(at.workspace.clone()))
            .with_detail(automation.title.clone());
        let shown = engine.background().scope(shown);
        let outcome = engine.run_unattended(&run).await;
        drop(shown);
        abandon.armed = false;
        outcome
    }
}

#[async_trait]
impl RunStopper for EngineRuns {
    async fn stop_run(&self, at: &AutomationRef) -> bool {
        let found = {
            let going = self.going();
            going
                .get(at)
                .map(|g| (g.conversation.clone(), g.ended.clone()))
        };
        let (Some((conversation, mut ended)), Some(engine)) = (found, self.engine.upgrade()) else {
            return false;
        };
        let mut stopped = Err(EngineError::Busy);
        for _ in 0..STOP_TRIES {
            stopped = engine.stop(&conversation).await;
            if !matches!(stopped, Err(EngineError::Busy)) {
                break;
            }
            tokio::time::sleep(STOP_RETRY).await;
        }
        match stopped {
            Ok(Some(_)) => {
                // Until the launch returns: the channel closes then.
                while ended.changed().await.is_ok() {}
                true
            }
            // Its turn had ended by itself: there was nothing left to stop.
            Ok(None) => false,
            Err(e) => {
                let (key, ws) = (&at.key, &at.workspace);
                eprintln!("papote-server: automations: the run of {key} in {ws} not stopped: {e}");
                false
            }
        }
    }

    async fn forget_runs(&self, runs: &[AutomationRun]) -> Vec<ConversationId> {
        let Some(engine) = self.engine.upgrade() else {
            return Vec::new();
        };
        let mut gone = Vec::with_capacity(runs.len());
        for run in runs {
            match engine.purge_unattended(&run.conversation).await {
                // Purged, or gone already.
                Ok(_) => gone.push(run.conversation.clone()),
                Err(e) => {
                    let id = &run.conversation;
                    eprintln!("papote-server: automations: the run {id} was not purged: {e}");
                }
            }
        }
        gone
    }
}

#[async_trait]
impl Upkeep for EngineRuns {
    async fn close_left(&self) {
        if let Some(engine) = self.engine.upgrade() {
            engine.close_unattended_left().await;
        }
    }
}

#[cfg(test)]
#[path = "automation_run_tests.rs"]
mod tests;
