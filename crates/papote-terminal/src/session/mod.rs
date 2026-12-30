//! Sessions: running shells, held by the core (wiki: Terminal plugin, Sessions and tabs).
//!
//! A session is one program on a pseudo-terminal (`papote_process::pty`), started from a
//! [`Profile`] in a folder, at a size, for an [`Owner`]. The core holds it, not the plugin, so
//! it outlives the plugin's process (its idle stop, a Reload, a crash); it ends when it is
//! closed, when its program exits, or with the server, whose children die with it.
//!
//! Every byte the program writes is read by one task and goes, in order, to:
//! - the VT [`Emulator`](crate::emulator::Emulator), for the snapshot a widget gets when it
//!   attaches and for `read { screen: true }`;
//! - the byte ring, to resume a widget whose socket dropped (`from`);
//! - the line log, stripped of escape sequences, for agents' reads with a `cursor`;
//! - the event stream ([`SessionEvent`]) that the `pty.*` wire relays.
//!
//! Around it, what the server's requests will call (steps 7 to 10), with no server here:
//! - **who may do what** (`access.rs`): the share ([`Share`]), the person's take-over
//!   ([`TakeOver`]), the checks [`Session::check`], [`Session::write_as`],
//!   [`Session::resize_as`], [`Sessions::close_as`], and `personTyped`;
//! - **the widgets** (`seats.rs`): one holder and its viewers ([`Seat`]);
//! - **the wait** after a write (`wait.rs`, [`Wait`]): quiet, a pattern, the exit or a timeout;
//! - **the busy check** (`busy.rs`, [`Session::busy`], [`Busy`]: running, idle or unknown)
//!   and **the screen** ([`Session::screen`]).
//!
//! **Replies to the program's queries.** A program may ask the terminal for its cursor
//! position or its attributes (`ESC [6n`, `ESC [c`) and wait for the answer: some shells and
//! prompts do at startup. The emulator computes the answers; the session writes them to the
//! program only while no widget answers ([`Answerer::Session`], the default). A widget that
//! holds the session runs xterm.js, which answers the same queries, so while one is attached
//! (a [`Seat`] that holds) the session drops its own, and the program never gets
//! two. The choice is made for each chunk of output as it is read, under the lock that also
//! orders the chunk against an attach, so a query the widget did not receive (it was before
//! the snapshot) is answered by the session.
//!
//! **Unix job control.** A close hangs the terminal up (`SIGHUP` to the program's process
//! group), then kills that group after a grace period. A background job the shell put in a
//! group of its own and that ignores `SIGHUP` (`nohup`, `disown`) can outlive its terminal on
//! Unix, as it does in any terminal there; decided 2026-12-04 to accept it. On Windows the
//! whole tree is in the session's Job object and nothing outlives the close.

mod access;
mod busy;
mod counts;
mod flow;
mod gather;
mod handle;
mod log;
mod ring;
mod run;
mod seats;
mod wait;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_busy;
#[cfg(test)]
mod tests_control;
#[cfg(test)]
mod tests_counts;
#[cfg(test)]
mod tests_flow;
#[cfg(test)]
mod tests_real;

pub use access::{Access, AccessError, Caller, Op, Share, TYPING_SHOWN, TakeOver, access, rule};
pub use busy::Busy;
pub use counts::SessionCounts;
pub use flow::{FLOW_PAUSE_BYTES, FLOW_PAUSE_MESSAGES, FLOW_RESUME_BYTES, FLOW_RESUME_MESSAGES};
pub use handle::{Attach, AttachStart, Session};
pub use log::LogRead;
pub use papote_core::ids::TerminalSessionId;
pub use papote_process::pty::ForegroundProcess;
pub use run::CHUNK_BYTES;
pub use seats::{Seat, SeatError, SeatId};
pub use wait::{
    HAYSTACK_CHARS, MAX_PATTERN_CHARS, QUIET_MS, QUIET_MS_DEFAULT, TIMEOUT_S, TIMEOUT_S_DEFAULT,
    WAIT_MAX_S, Wait, WaitEnd, WaitError, Waited,
};

use crate::emulator::TermSize;
use crate::profiles::Profile;
use papote_core::ids::{ConversationId, IdGen, WorkspaceSlug};
use papote_core::process_owners::{ProcessOwner, ProcessOwners};
use serde::Serialize;
use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use tokio::sync::watch;

/// The range of `maxSessions`, per workspace.
pub const MAX_SESSIONS: RangeInclusive<usize> = 1..=64;
/// The range of the byte ring, in bytes (`replayKiB`: 256 to 32,768 KiB).
pub const REPLAY_BYTES: RangeInclusive<usize> = 256 * 1024..=32 * 1024 * 1024;
/// The range of `scrollbackLines`, the emulator's history: about 30 MiB a session at 10,000
/// lines, so no more than 50,000.
pub const SCROLLBACK_LINES: RangeInclusive<usize> = 100..=50_000;
/// The range of `agentLogLines`, the line log.
pub const LOG_LINES: RangeInclusive<usize> = 100..=50_000;
/// The longest session name.
pub const MAX_NAME_CHARS: usize = 60;

/// The plugin's settings that size a session, read when it is created: a change applies to
/// the sessions created after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Sessions held at once in one workspace, ended ones included (`maxSessions`).
    pub max_sessions: usize,
    /// Raw output kept to resume a widget (`replayKiB`, in bytes).
    pub replay_bytes: usize,
    /// Rows of history in the emulator (`scrollbackLines`).
    pub scrollback_lines: usize,
    /// Stripped lines kept for agents (`agentLogLines`).
    pub log_lines: usize,
}

impl Default for Limits {
    /// The settings' defaults: 16 sessions, 2,048 KiB, 10,000 rows, 5,000 lines.
    fn default() -> Self {
        Self {
            max_sessions: 16,
            replay_bytes: 2048 * 1024,
            scrollback_lines: 10_000,
            log_lines: 5_000,
        }
    }
}

impl Limits {
    /// Each value brought into its range: a settings file is the person's to edit.
    pub fn clamped(self) -> Self {
        let clamp = |n: usize, range: RangeInclusive<usize>| n.clamp(*range.start(), *range.end());
        Self {
            max_sessions: clamp(self.max_sessions, MAX_SESSIONS),
            replay_bytes: clamp(self.replay_bytes, REPLAY_BYTES),
            scrollback_lines: clamp(self.scrollback_lines, SCROLLBACK_LINES),
            log_lines: clamp(self.log_lines, LOG_LINES),
        }
    }
}

/// Whose a session is: the rules of who may read, type and close follow from it (wiki:
/// Terminal plugin, The person's control). The host learns it from the request, never from
/// the plugin's words.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Owner {
    /// Opened by the person, from the Terminal tab.
    Person,
    /// Opened by an agent, for its conversation; it outlives the turn.
    Agent {
        /// The conversation of the agent that created it.
        conversation: ConversationId,
    },
}

/// Whether the program runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum SessionState {
    /// The program runs.
    Running,
    /// The program has exited; its last screen and output stay readable until the session is
    /// closed.
    Ended {
        /// Its exit code; `None` when a signal ended it (Unix).
        #[serde(rename = "exitCode")]
        exit_code: Option<i32>,
    },
}

/// What happens in a session, in order, for the `pty.*` wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// Output of the program, as read.
    Output {
        /// The offset of its first byte in the session's whole output.
        seq: u64,
        /// The bytes, escape sequences included.
        bytes: Arc<[u8]>,
    },
    /// The terminal has a new size.
    Resized(TermSize),
    /// The program has exited, after its last output.
    Ended {
        /// As [`SessionState::Ended`].
        exit_code: Option<i32>,
    },
    /// The widget holding the session changed: this seat holds now, or none does. Every
    /// other seat is a viewer.
    Holder(Option<SeatId>),
    /// The session was closed and forgotten by its registry ([`Sessions::close`],
    /// [`Sessions::close_all`]): nothing more comes, and a widget still showing it lets go.
    /// The last event of a session.
    Closed,
}

/// Who answers the program's queries to the terminal (see the module's documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Answerer {
    /// No widget holds the session: the session writes the emulator's answers.
    #[default]
    Session,
    /// A widget holds the session and its xterm.js answers; the session's are dropped.
    Widget,
}

/// How [`Sessions::close`] ends a running program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Close {
    /// Hang the terminal up, then kill the tree if it is still there after
    /// [`run::HANGUP_GRACE`] (3 s).
    HangUp,
    /// Kill the tree at once (`terminal.close { force: true }`).
    Kill,
}

/// What a new session starts.
#[derive(Debug, Clone)]
pub struct NewSession {
    /// The profile: program, arguments, environment additions.
    pub profile: Profile,
    /// The folder it starts in. A WSL profile needs no `--cd`: `wsl.exe` starts the
    /// distribution in the Linux path of the Windows folder it is started in (*verified*
    /// 2026-12-04), so `Profile` needs no kind for it.
    pub cwd: PathBuf,
    /// Its size.
    pub size: TermSize,
    /// Whose it is.
    pub owner: Owner,
    /// A name, at most [`MAX_NAME_CHARS`]; `None` lets the plugin show the automatic one.
    pub name: Option<String>,
    /// How far other conversations may see it: [`Share::starting`] gives the value the
    /// setting `shareNewSessions` asks for.
    pub share: Share,
}

/// Why a session could not be created or used.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// The workspace holds `maxSessions` already.
    #[error("this workspace already has {max} terminal sessions, the most it may hold")]
    Limit {
        /// The limit.
        max: usize,
    },
    /// No session of that id in this workspace.
    #[error("no terminal session {0}")]
    NotFound(TerminalSessionId),
    /// The program has exited: nothing can be written to it or resized.
    #[error("the terminal session has ended")]
    Ended,
    /// A profile with no program.
    #[error("the profile {0} has no program to start")]
    EmptyProfile(String),
    /// Starting, writing to or resizing the terminal failed.
    #[error(transparent)]
    Process(#[from] papote_process::ProcessError),
    /// Writing to the terminal failed.
    #[error("writing to the terminal: {0}")]
    Io(#[from] std::io::Error),
    /// The caller may not do this to the session.
    #[error(transparent)]
    Access(#[from] AccessError),
    /// A viewer asked what only the holder may do.
    #[error(transparent)]
    Seat(#[from] SeatError),
    /// The registry was closed ([`Sessions::close_all`]: the plugin left the workspace), so
    /// no session starts in it any more.
    #[error("the terminal sessions of this workspace were closed")]
    Closed,
}

/// The sessions of one workspace, in the order they were created. One registry per workspace
/// keeps the limit per workspace and lets the removal of the plugin end them all
/// ([`Sessions::close_all`]).
pub struct Sessions {
    ids: Arc<dyn IdGen>,
    /// Shared with the task of each session that recounts once its program exits.
    held: Arc<Mutex<Held>>,
    /// The counts, sent on each change ([`Sessions::watch_counts`]).
    counts: Arc<watch::Sender<SessionCounts>>,
    /// Where each session's program is registered while it runs, as its workspace's.
    owners: (Arc<ProcessOwners>, Option<WorkspaceSlug>),
}

#[derive(Default)]
struct Held {
    /// By id, which sorts by creation time.
    sessions: BTreeMap<TerminalSessionId, Arc<Session>>,
    /// Sessions being started, counted against the limit.
    starting: usize,
    /// Set by [`Sessions::close_all`]: a start still in flight then ends what it started.
    closed: bool,
}

impl Sessions {
    /// An empty registry, whose ids come from `ids`.
    pub fn new(ids: Arc<dyn IdGen>) -> Self {
        Self {
            ids,
            held: Arc::default(),
            counts: Arc::new(watch::channel(SessionCounts::default()).0),
            owners: (ProcessOwners::detached(), None),
        }
    }

    /// The same, each session's program registered in `owners` (the server's) as a
    /// [`ProcessOwner::Terminal`] of `workspace` while it runs.
    pub fn with_owners(mut self, owners: Arc<ProcessOwners>, workspace: WorkspaceSlug) -> Self {
        self.owners = (owners, Some(workspace));
        self
    }

    /// Starts a session, unless the workspace already holds `limits.max_sessions`. The
    /// environment is the server's, cleaned and completed by
    /// [`session_env`](crate::profiles::session_env). Runs on a tokio runtime: the session's
    /// tasks are spawned on it.
    pub async fn create(
        &self,
        new: NewSession,
        limits: Limits,
    ) -> Result<Arc<Session>, SessionError> {
        let limits = limits.clamped();
        {
            let mut held = self.lock();
            if held.closed {
                return Err(SessionError::Closed);
            }
            if held.sessions.len() + held.starting >= limits.max_sessions {
                return Err(SessionError::Limit {
                    max: limits.max_sessions,
                });
            }
            held.starting += 1;
        }
        // Gives the place back however this ends, a cancelled call included.
        let place = Starting(self);
        let id = TerminalSessionId::generate(self.ids.as_ref());
        let owner = ProcessOwner::Terminal {
            session: id.clone(),
            conversation: match &new.owner {
                Owner::Agent { conversation } => Some(conversation.clone()),
                Owner::Person => None,
            },
            workspace: self.owners.1.clone(),
        };
        let owned = |pid| self.owners.0.register(pid, owner);
        let started = run::start(id.clone(), new, limits, owned).await;
        let (session, closed) = {
            let mut held = self.lock();
            held.starting -= 1;
            // Given back here, under the lock of the insert, so no other start sees it free
            // in between; the guard has nothing left to do.
            std::mem::forget(place);
            let session = Arc::new(started?);
            if !held.closed {
                held.sessions.insert(id, Arc::clone(&session));
                counts::publish(&self.counts, SessionCounts::of(&held.sessions));
            }
            (session, held.closed)
        };
        if closed {
            // `close_all` ran while this one started: it must not outlive the others.
            session.end(Close::Kill).await;
            return Err(SessionError::Closed);
        }
        counts::on_exit(
            &session,
            Arc::downgrade(&self.held),
            Arc::downgrade(&self.counts),
        );
        Ok(session)
    }

    /// The session `id`.
    pub fn get(&self, id: &TerminalSessionId) -> Result<Arc<Session>, SessionError> {
        self.lock()
            .sessions
            .get(id)
            .cloned()
            .ok_or_else(|| SessionError::NotFound(id.clone()))
    }

    /// Every session, oldest first.
    pub fn list(&self) -> Vec<Arc<Session>> {
        self.lock().sessions.values().cloned().collect()
    }

    /// Ends session `id` as `how` says, kills what is left of its tree, and forgets it.
    /// Returns its exit code.
    pub async fn close(
        &self,
        id: &TerminalSessionId,
        how: Close,
    ) -> Result<Option<i32>, SessionError> {
        let session = self.take_out(id, None)?;
        let code = session.end(how).await;
        session.closed();
        Ok(code)
    }

    /// Ends session `id` for `caller`, if the rules let it ([`Op::Close`]: the person, or the
    /// conversation that opened it while the person has not taken it over). The rule is checked
    /// and the session forgotten under one hold of its lock, which a take-over also takes: a
    /// take-over is either seen by the check or comes after the session left the registry.
    pub async fn close_as(
        &self,
        caller: &Caller,
        id: &TerminalSessionId,
        how: Close,
    ) -> Result<Option<i32>, SessionError> {
        let session = self.take_out(id, Some(caller))?;
        let code = session.end(how).await;
        session.closed();
        Ok(code)
    }

    /// Removes session `id` from the registry, if `caller` (when given) may close it, and
    /// recounts. The check and the removal happen under the registry's lock and the session's,
    /// taken in that order as everywhere.
    fn take_out(
        &self,
        id: &TerminalSessionId,
        caller: Option<&Caller>,
    ) -> Result<Arc<Session>, SessionError> {
        let mut held = self.lock();
        let session = held
            .sessions
            .get(id)
            .cloned()
            .ok_or_else(|| SessionError::NotFound(id.clone()))?;
        {
            let state = session.shared().lock();
            if let Some(caller) = caller {
                session.check_in(&state, caller, Op::Close)?;
            }
            held.sessions.remove(id);
        }
        counts::publish(&self.counts, SessionCounts::of(&held.sessions));
        Ok(session)
    }

    /// Ends every session at once (the plugin was removed from the workspace). The registry
    /// stays closed: a creation in flight ends what it started, and later ones are refused.
    pub async fn close_all(&self, how: Close) {
        let all = {
            let mut held = self.lock();
            held.closed = true;
            let all = std::mem::take(&mut held.sessions);
            // One update for all of them, before they end.
            counts::publish(&self.counts, SessionCounts::default());
            all
        };
        let mut ends = tokio::task::JoinSet::new();
        for session in all.into_values() {
            ends.spawn(async move {
                session.end(how).await;
                session.closed();
            });
        }
        while ends.join_next().await.is_some() {}
    }

    /// How many sessions it holds now, running and ended.
    pub fn counts(&self) -> SessionCounts {
        *self.counts.borrow()
    }

    /// The counts as they change: after each creation and close, and when a program exits by
    /// itself. A burst (a [`Sessions::close_all`]) comes as its last value, and a recount
    /// that changes nothing is not sent. Ends when the registry is dropped.
    pub fn watch_counts(&self) -> watch::Receiver<SessionCounts> {
        self.counts.subscribe()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// A place taken by a session being started; given back if the start is abandoned.
struct Starting<'a>(&'a Sessions);

impl Drop for Starting<'_> {
    fn drop(&mut self) {
        self.0.lock().starting -= 1;
    }
}
