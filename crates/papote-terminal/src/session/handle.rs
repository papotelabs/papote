//! One session, as the rest of the core sees it: its facts, input, size, the log and the
//! stream.

use super::busy::{Busy, SEES_EVERY_PROGRAM};
use super::log::LogRead;
use super::run::{Allowed, Control, HANGUP_GRACE, Shared, State};
use super::{
    Close, MAX_NAME_CHARS, Owner, SessionError, SessionEvent, SessionState, TerminalSessionId,
};
use crate::emulator::{ScreenText, Snapshot, TermSize};
use crate::profiles::ProfileId;
use papote_process::pty::{PtyProbe, PtySize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio::io::AsyncWriteExt;
use tokio::sync::{broadcast, mpsc, oneshot};

/// A running shell, or one that has ended and is not closed yet. Shared as an `Arc` by the
/// registry and by whoever streams it; closing it is [`super::Sessions::close`]'s.
pub struct Session {
    id: TerminalSessionId,
    profile: ProfileId,
    owner: Owner,
    cwd: PathBuf,
    shared: Arc<Shared>,
    /// To the task that owns the PTY. When the last handle goes, the task kills the tree.
    control: mpsc::Sender<Control>,
    /// What runs in front of the program, asked without the task that owns the PTY.
    probe: PtyProbe,
}

/// What a widget gets when it attaches: how to paint what it missed, then the live stream.
#[derive(Debug)]
pub struct Attach {
    /// What to write before the live output.
    pub start: AttachStart,
    /// The offset in the session's output where the live output continues: the first
    /// [`SessionEvent::Output`] of `events` starts here.
    pub seq: u64,
    /// The state when it attached; a later end comes as [`SessionEvent::Ended`].
    pub state: SessionState,
    /// Every event after the start, nothing missed between. A receiver that falls behind by
    /// more than its capacity gets `Lagged`: attach again with `from` set to the last offset
    /// it handled.
    pub events: broadcast::Receiver<SessionEvent>,
}

/// How an attaching widget catches up.
#[derive(Debug)]
pub enum AttachStart {
    /// The emulator's snapshot: a widget that attaches fresh, or whose `from` the ring no
    /// longer holds. It begins with `ESC c` and is laid out for its own size.
    Snapshot(Snapshot),
    /// The raw output from the asked `from` up to [`Attach::seq`], from the byte ring: a
    /// widget that kept its screen across a dropped socket.
    Replay(Vec<u8>),
}

impl Session {
    pub(super) fn new(
        id: TerminalSessionId,
        profile: ProfileId,
        owner: Owner,
        cwd: PathBuf,
        shared: Arc<Shared>,
        control: mpsc::Sender<Control>,
        probe: PtyProbe,
    ) -> Self {
        Self {
            id,
            profile,
            owner,
            cwd,
            shared,
            control,
            probe,
        }
    }

    /// Its id (`t_…`).
    pub fn id(&self) -> &TerminalSessionId {
        &self.id
    }

    /// The profile it was started from.
    pub fn profile(&self) -> &ProfileId {
        &self.profile
    }

    /// Whose it is.
    pub fn owner(&self) -> &Owner {
        &self.owner
    }

    /// The folder it started in (the shell may have moved since: without shell integration
    /// the core cannot know).
    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    /// The name the person or an agent gave it, if any.
    pub fn name(&self) -> Option<String> {
        self.shared.lock().name.clone()
    }

    /// Renames it: trimmed, cut to [`MAX_NAME_CHARS`]; an empty name goes back to the
    /// automatic one (`None`).
    pub fn rename(&self, name: Option<&str>) {
        self.shared.lock().name = clean_name(name);
    }

    /// Whether the program runs, or how it ended.
    pub fn state(&self) -> SessionState {
        self.shared.lock().status
    }

    /// The terminal's size.
    pub fn size(&self) -> TermSize {
        self.shared.lock().emulator.size()
    }

    /// When the program last wrote anything; `None` before its first output.
    pub fn last_output(&self) -> Option<Instant> {
        self.shared.lock().last_output
    }

    /// [`Session::write_if`] with no rule: the tests' way to type.
    #[cfg(test)]
    pub(crate) async fn write(&self, bytes: &[u8]) -> Result<(), SessionError> {
        self.write_if(bytes, || Ok(())).await
    }

    /// Types `bytes` into the terminal (keys as the terminal sends them, `\r` for Enter), once
    /// `allowed` passes **with the input held**: a write that queued behind another (the
    /// person's paste) is judged by the rules as they are when its turn comes, not as they
    /// were when it asked. Refused once the program has ended. [`Session::write_as`] and
    /// [`super::Seat::input`] give the rules.
    pub(crate) async fn write_if(
        &self,
        bytes: &[u8],
        allowed: impl FnOnce() -> Result<(), SessionError>,
    ) -> Result<(), SessionError> {
        if self.state() != SessionState::Running {
            return Err(SessionError::Ended);
        }
        let mut writer = self.shared.writer.lock().await;
        allowed()?;
        let writer = writer.as_mut().ok_or(SessionError::Ended)?;
        writer.write_all(bytes).await?;
        writer.flush().await?;
        Ok(())
    }

    /// [`Session::resize_if`] with no rule: the tests' way to resize.
    #[cfg(test)]
    pub(crate) async fn resize(&self, size: TermSize) -> Result<(), SessionError> {
        self.resize_if(size, Box::new(|| Ok(()))).await
    }

    /// Resizes the PTY, which tells the program, then the emulator, so the next snapshot is
    /// laid out as the program now draws; then announces it ([`SessionEvent::Resized`]). Only
    /// once `allowed` passes when the PTY's owner takes the resize up: a resize queued behind
    /// other requests is judged by the rules as they are then, as [`Session::write_if`] judges
    /// a write. Refused once the program has ended. [`Session::resize_as`] and
    /// [`super::Seat::resize`] give the rules.
    pub(crate) async fn resize_if(
        &self,
        size: TermSize,
        allowed: Allowed,
    ) -> Result<(), SessionError> {
        if self.state() != SessionState::Running {
            return Err(SessionError::Ended);
        }
        let (tell, told) = oneshot::channel();
        let pty_size = PtySize {
            cols: size.cols(),
            rows: size.rows(),
        };
        self.control
            .send(Control::Resize(pty_size, allowed, tell))
            .await
            .map_err(|_| SessionError::Ended)?;
        told.await.map_err(|_| SessionError::Ended)??;
        let mut state = self.shared.lock();
        state.emulator.resize(size);
        // No receiver is no error: nobody is attached.
        let _ = self.shared.events.send(SessionEvent::Resized(size));
        Ok(())
    }

    /// Starts a stream for a widget: from `from` when the ring still holds it (a widget that
    /// kept its screen), else from the emulator's snapshot, then live. Taken under the lock
    /// the output is applied under, so nothing is missed or sent twice between the start and
    /// the live events.
    pub fn attach(&self, from: Option<u64>) -> Attach {
        let mut state = self.shared.lock();
        attach_locked(&self.shared, &mut state, from)
    }

    /// The events from now on, without a start.
    pub fn subscribe(&self) -> broadcast::Receiver<SessionEvent> {
        self.shared.events.subscribe()
    }

    /// The stripped output after position `cursor` of the line log.
    pub fn read_since(&self, cursor: u64) -> LogRead {
        self.shared.lock().log.since(cursor)
    }

    /// The last `lines` lines of the line log.
    pub fn read_tail(&self, lines: usize) -> LogRead {
        self.shared.lock().log.tail(lines)
    }

    /// The visible screen as text, with the cursor and whether a full-screen program has the
    /// alternate screen on (`read { screen: true }`). The line log leaves such a program's
    /// output out; this is how it is read.
    pub fn screen(&self) -> ScreenText {
        self.shared.lock().emulator.screen()
    }

    /// Whether a full-screen program has the alternate screen on: a stream read then says to
    /// read the screen instead.
    pub fn alternate_screen(&self) -> bool {
        self.shared.lock().emulator.alternate_screen()
    }

    /// Whether a program runs in front of the shell, for "close while busy", which asks first
    /// unless the answer is [`Busy::Idle`]. The probe ([`PtyProbe::foreground`]) answers
    /// first: on Windows every process of the session's tree but the shell, on Unix the
    /// terminal's foreground group. On Windows, when it sees none, the screen decides: a
    /// shell's own command (PowerShell's `Start-Sleep`) and a WSL session's Linux programs are
    /// no process of the tree, so only a prompt under the cursor reads as idle. A failed probe
    /// is [`Busy::Unknown`]; an ended session is idle. The rule is [`Busy`]'s.
    pub async fn busy(&self) -> Busy {
        if self.state() != SessionState::Running {
            return Busy::Idle;
        }
        let probe = self.probe.clone();
        // A few system calls, on Windows a snapshot of every process: off the workers.
        let found = match tokio::task::spawn_blocking(move || probe.foreground()).await {
            Ok(found) => found.map_err(SessionError::from),
            Err(e) => Err(SessionError::Io(std::io::Error::other(e))),
        };
        if self.state() != SessionState::Running {
            // It ended while the probe ran.
            return Busy::Idle;
        }
        // The screen is read after the probe: see `Busy::judge` for why this order.
        let before_cursor = || self.shared.lock().emulator.before_cursor();
        Busy::judge(found, before_cursor, SEES_EVERY_PROGRAM)
    }

    pub(super) fn shared(&self) -> &Arc<Shared> {
        &self.shared
    }

    /// Waits until the program has exited and its output has been read; gives its exit code.
    pub async fn ended(&self) -> Option<i32> {
        let mut ended = self.shared.ended.subscribe();
        match ended.wait_for(Option::is_some).await {
            Ok(code) => code.flatten(),
            // The sender lives in `shared`, which `self` holds: it cannot be gone.
            Err(_) => None,
        }
    }

    /// Ends the program as `how` says, then kills whatever is left of its tree (on Windows,
    /// its Job object; on Unix, its process group). Gives its exit code.
    pub(super) async fn end(&self, how: Close) -> Option<i32> {
        // A widget that stopped acking would hold the reader, and with it the program's end.
        self.stop_flow_control();
        if how == Close::HangUp && self.state() == SessionState::Running {
            // A full channel or a gone task: the kill below still ends it.
            let _ = self.control.send(Control::HangUp).await;
            let _ = tokio::time::timeout(HANGUP_GRACE, self.ended()).await;
        }
        let (done, killed) = oneshot::channel();
        if self.control.send(Control::Kill(done)).await.is_ok() {
            let _ = killed.await;
        }
        self.ended().await
    }
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("id", &self.id)
            .field("profile", &self.profile)
            .field("owner", &self.owner)
            .finish_non_exhaustive()
    }
}

/// [`Session::attach`] under the lock the caller holds (a seat's attach also counts its flow
/// there).
pub(super) fn attach_locked(shared: &Shared, state: &mut State, from: Option<u64>) -> Attach {
    let events = shared.events.subscribe();
    let replay = from.and_then(|from| state.ring.since(from));
    let start = match replay {
        Some(bytes) => AttachStart::Replay(bytes),
        None => AttachStart::Snapshot(state.emulator.snapshot()),
    };
    Attach {
        start,
        seq: state.ring.end(),
        state: state.status,
        events,
    }
}

/// A name as kept: trimmed, at most [`MAX_NAME_CHARS`], `None` when empty.
pub(super) fn clean_name(name: Option<&str>) -> Option<String> {
    let name: String = name?.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}
